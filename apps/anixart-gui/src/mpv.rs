//! Встроенный плеер: libmpv render API рисует кадр в `GtkGLArea`.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void, CString};
use std::ptr;
use std::rc::Rc;

use gtk::prelude::*;

use crate::upscale::{self, UpscaleMode};

#[link(name = "mpv")]
extern "C" {
    fn mpv_create() -> *mut c_void;
    fn mpv_initialize(ctx: *mut c_void) -> c_int;
    fn mpv_set_option_string(ctx: *mut c_void, name: *const c_char, data: *const c_char) -> c_int;
    fn mpv_set_property_string(ctx: *mut c_void, name: *const c_char, data: *const c_char)
        -> c_int;
    fn mpv_set_property(
        ctx: *mut c_void,
        name: *const c_char,
        format: c_int,
        data: *mut c_void,
    ) -> c_int;
    fn mpv_command(ctx: *mut c_void, args: *const *const c_char) -> c_int;
    fn mpv_terminate_destroy(ctx: *mut c_void);
    fn mpv_get_property_string(ctx: *mut c_void, name: *const c_char) -> *mut c_char;
    fn mpv_free(data: *mut c_void);
    fn mpv_render_context_create(
        res: *mut *mut c_void,
        mpv: *mut c_void,
        params: *mut MpvRenderParam,
    ) -> c_int;
    fn mpv_render_context_set_update_callback(
        ctx: *mut c_void,
        callback: Option<extern "C" fn(*mut c_void)>,
        callback_ctx: *mut c_void,
    );
    fn mpv_render_context_update(ctx: *mut c_void) -> u64;
    fn mpv_render_context_render(ctx: *mut c_void, params: *mut MpvRenderParam) -> c_int;
    fn mpv_render_context_free(ctx: *mut c_void);
}

#[repr(C)]
struct MpvOpenglInitParams {
    get_proc_address: Option<extern "C" fn(*mut c_void, *const c_char) -> *mut c_void>,
    get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
struct MpvOpenglFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

#[repr(C)]
struct MpvRenderParam {
    type_: c_int,
    data: *mut c_void,
}

const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_NODE: c_int = 6;
const MPV_FORMAT_NODE_ARRAY: c_int = 7;

#[repr(C)]
union MpvNodeValue {
    string: *mut c_char,
    list: *mut MpvNodeList,
}

#[repr(C)]
struct MpvNode {
    u: MpvNodeValue,
    format: c_int,
}

#[repr(C)]
struct MpvNodeList {
    num: c_int,
    values: *mut MpvNode,
    keys: *mut *mut c_char,
}

const MPV_RENDER_PARAM_INVALID: c_int = 0;
const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;
const MPV_RENDER_UPDATE_FRAME: u64 = 1 << 0;
const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;

/// Ищет GL-функцию: сначала в загруженных библиотеках, затем через GLX/EGL.
unsafe fn resolve_gl(name: *const c_char) -> *mut c_void {
    let pointer = libc::dlsym(libc::RTLD_DEFAULT, name);
    if !pointer.is_null() {
        return pointer;
    }
    let glx = libc::dlsym(libc::RTLD_DEFAULT, c"glXGetProcAddressARB".as_ptr());
    if !glx.is_null() {
        let function: unsafe extern "C" fn(*const u8) -> *mut c_void = std::mem::transmute(glx);
        let pointer = function(name as *const u8);
        if !pointer.is_null() {
            return pointer;
        }
    }
    let egl = libc::dlsym(libc::RTLD_DEFAULT, c"eglGetProcAddress".as_ptr());
    if !egl.is_null() {
        let function: unsafe extern "C" fn(*const c_char) -> *mut c_void = std::mem::transmute(egl);
        return function(name);
    }
    std::ptr::null_mut()
}

extern "C" fn get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    unsafe { resolve_gl(name) }
}

/// Вызывает `glGetIntegerv`, символ берётся из загруженной GTK GL-библиотеки.
unsafe fn gl_get_integerv(pname: u32, out: *mut i32) -> bool {
    let symbol = c"glGetIntegerv";
    let pointer = resolve_gl(symbol.as_ptr());
    if pointer.is_null() {
        return false;
    }
    let function: unsafe extern "C" fn(u32, *mut i32) = std::mem::transmute(pointer);
    function(pname, out);
    true
}

/// Вызывает `glFlush`, чтобы команды libmpv гарантированно ушли в GPU до композитинга GTK.
unsafe fn gl_flush() {
    let pointer = resolve_gl(c"glFlush".as_ptr());
    if !pointer.is_null() {
        let function: unsafe extern "C" fn() = std::mem::transmute(pointer);
        function();
    }
}

struct UpdateContext {
    sender: async_channel::Sender<()>,
    counter: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

extern "C" fn update_callback(ctx: *mut c_void) {
    if ctx.is_null() {
        return;
    }
    // Указатель валиден, пока живёт MpvPlayer (UpdateContext хранится в нём).
    let ctx = unsafe { &*(ctx as *const UpdateContext) };
    ctx.counter
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let _ = ctx.sender.try_send(());
}

/// Параметры сетевого потока и стартовой позиции для `mpv`.
#[derive(Debug, Clone, Default)]
pub struct PlayOptions {
    pub cookie: Option<String>,
    pub referer: Option<String>,
    pub start_seconds: Option<f64>,
    pub is_local: bool,
}

struct MpvPlayer {
    mpv: *mut c_void,
    render: *mut c_void,
    update: *mut UpdateContext,
}

impl MpvPlayer {
    fn property_f64(&self, name: &str) -> Option<f64> {
        self.property(name)?.trim().parse().ok()
    }

    fn seek(&self, seconds: f64) -> Result<(), String> {
        self.command(&["seek", &format!("{seconds:.3}"), "absolute"])
    }

    fn property(&self, name: &str) -> Option<String> {
        let name = CString::new(name).ok()?;
        let value = unsafe { mpv_get_property_string(self.mpv, name.as_ptr()) };
        if value.is_null() {
            return None;
        }
        let text = unsafe { std::ffi::CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        unsafe { mpv_free(value as *mut c_void) };
        Some(text)
    }

    fn set_property(&self, name: &str, value: &str) -> Result<(), String> {
        let name_c = CString::new(name).map_err(|error| error.to_string())?;
        let value_c = CString::new(value).map_err(|error| error.to_string())?;
        let result = unsafe { mpv_set_property_string(self.mpv, name_c.as_ptr(), value_c.as_ptr()) };
        if result < 0 {
            Err(format!("mpv_set_property({name}): {result}"))
        } else {
            Ok(())
        }
    }

    fn set_string_list_property(&self, name: &str, items: &[String]) -> Result<(), String> {
        let name_c = CString::new(name).map_err(|error| error.to_string())?;
        let c_strings: Vec<CString> = items
            .iter()
            .map(|s| CString::new(s.as_str()).map_err(|error| error.to_string()))
            .collect::<Result<_, _>>()?;
        let mut nodes: Vec<MpvNode> = c_strings
            .iter()
            .map(|s| MpvNode {
                u: MpvNodeValue {
                    string: s.as_ptr() as *mut c_char,
                },
                format: MPV_FORMAT_STRING,
            })
            .collect();
        let mut list = MpvNodeList {
            num: c_int::try_from(nodes.len()).unwrap_or(0),
            values: if nodes.is_empty() {
                ptr::null_mut()
            } else {
                nodes.as_mut_ptr()
            },
            keys: ptr::null_mut(),
        };
        let mut root = MpvNode {
            u: MpvNodeValue { list: &mut list },
            format: MPV_FORMAT_NODE_ARRAY,
        };
        let result = unsafe {
            mpv_set_property(
                self.mpv,
                name_c.as_ptr(),
                MPV_FORMAT_NODE,
                &mut root as *mut MpvNode as *mut c_void,
            )
        };
        if result < 0 {
            Err(format!("mpv_set_property({name}): {result}"))
        } else {
            Ok(())
        }
    }

    fn load_media(&self, url: &str, options: &PlayOptions) -> Result<(), String> {
        let clean_header = |val: &str| -> String {
            val.chars().filter(|&c| c != '\r' && c != '\n').collect()
        };
        if options.is_local {
            let path = std::path::Path::new(url);
            if !path.is_file() {
                return Err("Локальный видеофайл не найден на диске".to_owned());
            }
        } else {
            let valid_http = url::Url::parse(url)
                .ok()
                .is_some_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some());
            if !valid_http {
                return Err("Неподдерживаемая схема видеопотока".to_owned());
            }
        }
        let referer = options
            .referer
            .as_deref()
            .map(clean_header)
            .unwrap_or_default();
        let _ = self.set_property("referrer", &referer);
        let headers: Vec<String> = options
            .cookie
            .as_deref()
            .map(clean_header)
            .filter(|value| !value.is_empty())
            .map(|cookie| vec![format!("Cookie: {cookie}")])
            .unwrap_or_default();
        let _ = self.set_string_list_property("http-header-fields", &headers);
        match options.start_seconds {
            Some(seconds) => {
                if seconds > 1.0 {
                    let _ = self.set_property("start", &format!("{seconds:.2}"));
                } else {
                    let _ = self.set_property("start", "none");
                }
            }
            None => {
                let _ = self.set_property("start", "none");
                let _ = self.set_property("pause", "no");
            }
        }
        self.command(&["loadfile", url])
    }

    fn apply_upscale(
        &self,
        mode: UpscaleMode,
        deband: bool,
    ) -> Result<upscale::ResolvedUpscale, String> {
        let resolved = upscale::resolve_upscale(mode)?;
        if mode == UpscaleMode::Off {
            let _ = self.set_property("glsl-shaders", "");
            let _ = self.set_property("scale", "bilinear");
            let _ = self.set_property("scale-antiring", "0.0");
            let _ = self.set_property("cscale", "bilinear");
            let _ = self.set_property("cscale-antiring", "0.0");
            let _ = self.set_property("dscale", "mitchell");
            let _ = self.set_property("correct-downscaling", "no");
            let _ = self.set_property("sigmoid-upscaling", "no");
        } else {
            let _ = self.set_property("scale", "ewa_lanczossharp");
            let _ = self.set_property("scale-antiring", "0.7");
            let _ = self.set_property("cscale", "ewa_lanczos");
            let _ = self.set_property("cscale-antiring", "0.7");
            let _ = self.set_property("dscale", "mitchell");
            let _ = self.set_property("correct-downscaling", "yes");
            let _ = self.set_property("sigmoid-upscaling", "yes");
            self.set_property("glsl-shaders", &resolved.mpv_glsl_shaders())?;
        }
        let _ = self.set_property("deband", if deband { "yes" } else { "no" });
        Ok(resolved)
    }

    fn command(&self, args: &[&str]) -> Result<(), String> {
        let strings: Vec<CString> = args
            .iter()
            .map(|arg| CString::new(*arg).map_err(|error| error.to_string()))
            .collect::<Result<_, _>>()?;
        let mut pointers: Vec<*const c_char> = strings.iter().map(|arg| arg.as_ptr()).collect();
        pointers.push(ptr::null());
        let result = unsafe { mpv_command(self.mpv, pointers.as_ptr()) };
        if result < 0 {
            Err(format!("mpv_command: {result}"))
        } else {
            Ok(())
        }
    }
    /// Освобождает render context и ядро mpv при валидном текущем GL-контексте (`unrealize`).
    fn shutdown(&mut self) {
        if !self.render.is_null() {
            unsafe {
                mpv_render_context_set_update_callback(self.render, None, ptr::null_mut());
                mpv_render_context_free(self.render);
            }
            self.render = ptr::null_mut();
        }
        if !self.mpv.is_null() {
            unsafe {
                mpv_terminate_destroy(self.mpv);
            }
            self.mpv = ptr::null_mut();
        }
        if !self.update.is_null() {
            unsafe {
                drop(Box::from_raw(self.update));
            }
            self.update = ptr::null_mut();
        }
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        if !self.render.is_null() {
            unsafe {
                mpv_render_context_set_update_callback(self.render, None, ptr::null_mut());
            }
            // Если Drop вызван без unrealize (нет активного GL-контекста), намеренно
            // не освобождаем UpdateContext, чтобы исключить UAF из потока libmpv.
            self.update = ptr::null_mut();
        } else if !self.update.is_null() {
            unsafe {
                drop(Box::from_raw(self.update));
            }
            self.update = ptr::null_mut();
        }
    }
}

/// Видеоповерхность с GLArea и управлением.
#[derive(Clone)]
pub struct MpvSurface {
    pub root: gtk::Box,
    area: gtk::GLArea,
    player: Rc<RefCell<Option<MpvPlayer>>>,
    pending: Rc<RefCell<Option<(String, PlayOptions)>>>,
    upscale: Rc<Cell<UpscaleMode>>,
    upscale_backend: Rc<RefCell<(&'static str, usize)>>,
    deband: Rc<Cell<bool>>,
    fbo_size: Rc<Cell<(i32, i32)>>,
    status: gtk::Label,
    renders: Rc<Cell<u64>>,
    gl_ok: Rc<Cell<bool>>,
    updates: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl MpvSurface {
    pub fn new(initial_upscale: UpscaleMode, initial_deband: bool) -> Self {
        let fbo_size = Rc::new(Cell::new((0i32, 0i32)));
        let area = gtk::GLArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_has_depth_buffer(false);
        // Отключаем auto_render: GTK сохраняет последний отрендеренный кадр в текстуре FBO,
        // поэтому движение мыши/показ контролов/таймер на паузе не дёргают libmpv и не мерцают.
        area.set_auto_render(false);
        area.set_size_request(240, 135);
        area.add_css_class("view");
        area.connect_resize({
            let fbo_size = fbo_size.clone();
            move |area, width, height| {
                fbo_size.set((width.max(1), height.max(1)));
                area.queue_render();
            }
        });
        area.connect_map(|area| {
            area.queue_render();
        });

        let status = gtk::Label::new(Some(""));
        status.set_visible(false);
        status.set_wrap(true);
        status.set_xalign(0.0);
        status.add_css_class("dim-label");

        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        root.append(&area);
        root.append(&status);

        let player: Rc<RefCell<Option<MpvPlayer>>> = Rc::new(RefCell::new(None));
        let pending: Rc<RefCell<Option<(String, PlayOptions)>>> = Rc::new(RefCell::new(None));
        let upscale = Rc::new(Cell::new(initial_upscale));
        let upscale_backend: Rc<RefCell<(&'static str, usize)>> = Rc::new(RefCell::new(("Выкл", 0)));
        let deband = Rc::new(Cell::new(initial_deband));
        let renders = Rc::new(Cell::new(0u64));
        let gl_ok = Rc::new(Cell::new(false));
        let updates = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));

        let updates_for_player = updates.clone();
        area.connect_realize({
            let player = player.clone();
            let pending = pending.clone();
            let upscale = upscale.clone();
            let upscale_backend = upscale_backend.clone();
            let deband = deband.clone();
            let status = status.clone();
            let area = area.clone();
            move |_| {
                if player.borrow().is_some() {
                    return;
                }
                area.make_current();
                if let Some(error) = area.error() {
                    status.set_text(&format!("GL-контекст недоступен: {error}"));
                    status.set_visible(true);
                    return;
                }
                let (sender, receiver) = async_channel::bounded(1);
                let area_for_render = area.clone();
                let player_for_update = player.clone();
                glib::spawn_future_local(async move {
                    while receiver.recv().await.is_ok() {
                        let should_render = player_for_update
                            .borrow()
                            .as_ref()
                            .map(|p| unsafe {
                                (mpv_render_context_update(p.render) & MPV_RENDER_UPDATE_FRAME) != 0
                            })
                            .unwrap_or(false);
                        if should_render {
                            area_for_render.queue_render();
                        }
                    }
                });
                match unsafe { create_player(sender, updates_for_player.clone()) } {
                    Ok(created) => {
                        match created.apply_upscale(upscale.get(), deband.get()) {
                            Ok(resolved) => {
                                *upscale_backend.borrow_mut() =
                                    (resolved.backend, resolved.paths.len());
                            }
                            Err(error) => {
                                eprintln!("mpv upscale init: {error}");
                            }
                        }
                        *player.borrow_mut() = Some(created);
                        status.set_text("");
                        status.set_visible(false);
                        if let Some((url, options)) = pending.borrow_mut().take() {
                            if let Some(player) = player.borrow().as_ref() {
                                if let Err(error) = player.load_media(&url, &options) {
                                    status.set_text(&error);
                                    status.set_visible(true);
                                }
                            }
                        }
                    }
                    Err(message) => {
                        status.set_text(&message);
                        status.set_visible(true);
                    }
                }
            }
        });

        area.connect_unrealize({
            let player = player.clone();
            move |area| {
                area.make_current();
                if let Some(mut p) = player.borrow_mut().take() {
                    p.shutdown();
                }
            }
        });

        area.connect_render({
            let player = player.clone();
            let renders = renders.clone();
            let gl_ok = gl_ok.clone();
            let fbo_size = fbo_size.clone();
            move |area, _context| {
                renders.set(renders.get() + 1);
                let mut fbo: i32 = 0;
                if !unsafe { gl_get_integerv(GL_FRAMEBUFFER_BINDING, &mut fbo) } {
                    eprintln!("GL: glGetIntegerv недоступен");
                    return glib::Propagation::Stop;
                }
                gl_ok.set(true);
                let (rw, rh) = fbo_size.get();
                let (width, height) = if rw > 0 && rh > 0 {
                    (rw, rh)
                } else {
                    let scale = area.scale_factor();
                    (
                        area.width().saturating_mul(scale).max(1),
                        area.height().saturating_mul(scale).max(1),
                    )
                };
                if let Some(player) = player.borrow().as_ref() {
                    let mut fbo_param = MpvOpenglFbo {
                        fbo,
                        w: width,
                        h: height,
                        internal_format: 0,
                    };
                    let mut flip_y: i32 = 1;
                    let mut block_for_target_time: c_int = 0;
                    let mut params = [
                        MpvRenderParam {
                            type_: MPV_RENDER_PARAM_OPENGL_FBO,
                            data: &mut fbo_param as *mut _ as *mut c_void,
                        },
                        MpvRenderParam {
                            type_: MPV_RENDER_PARAM_FLIP_Y,
                            data: &mut flip_y as *mut _ as *mut c_void,
                        },
                        MpvRenderParam {
                            type_: MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                            data: &mut block_for_target_time as *mut _ as *mut c_void,
                        },
                        MpvRenderParam {
                            type_: MPV_RENDER_PARAM_INVALID,
                            data: ptr::null_mut(),
                        },
                    ];
                    unsafe {
                        mpv_render_context_render(player.render, params.as_mut_ptr());
                        gl_flush();
                    }
                }
                glib::Propagation::Stop
            }
        });

        Self {
            root,
            area,
            player,
            pending,
            upscale,
            upscale_backend,
            deband,
            fbo_size,
            status,
            renders,
            gl_ok,
            updates,
        }
    }

    /// Переключает режим апскейлинга аниме в реальном времени (без перезапуска видео).
    pub fn set_upscale(&self, mode: UpscaleMode) -> Result<upscale::ResolvedUpscale, String> {
        self.upscale.set(mode);
        let resolved = if let Some(player) = self.player.borrow().as_ref() {
            let res = player.apply_upscale(mode, self.deband.get())?;
            self.area.queue_render();
            res
        } else {
            upscale::resolve_upscale(mode)?
        };
        *self.upscale_backend.borrow_mut() = (resolved.backend, resolved.paths.len());
        Ok(resolved)
    }

    /// Переключает удаление бандинга (`deband`) в реальном времени.
    pub fn set_deband(&self, enabled: bool) {
        self.deband.set(enabled);
        if let Some(player) = self.player.borrow().as_ref() {
            let _ = player.set_property("deband", if enabled { "yes" } else { "no" });
            self.area.queue_render();
        }
    }

    /// Загружает видео с сетевыми заголовками и стартовой позицией.
    pub fn play_with_options(&self, url: &str, options: PlayOptions) {
        match self.player.borrow().as_ref() {
            Some(player) => {
                if let Err(error) = player.load_media(url, &options) {
                    self.status.set_text(&error);
                    self.status.set_visible(true);
                } else {
                    self.status.set_text("");
                    self.status.set_visible(false);
                }
            }
            None => *self.pending.borrow_mut() = Some((url.to_owned(), options)),
        }
    }

    /// Текущая позиция и длительность, секунды.
    pub fn position(&self) -> Option<(f64, f64)> {
        let player = self.player.borrow();
        let player = player.as_ref()?;
        Some((
            player.property_f64("time-pos")?,
            player.property_f64("duration")?,
        ))
    }

    /// Перемотка на абсолютную позицию.
    pub fn seek(&self, seconds: f64) {
        if let Some(player) = self.player.borrow().as_ref() {
            let _ = player.seek(seconds);
        }
    }

    /// Состояние паузы.
    pub fn is_paused(&self) -> Option<bool> {
        let player = self.player.borrow();
        Some(player.as_ref()?.property("pause")? == "yes")
    }

    pub fn toggle_pause(&self) {
        if let Some(player) = self.player.borrow().as_ref() {
            let _ = player.command(&["cycle", "pause"]);
        }
    }

    /// Текущая громкость (0..130).
    pub fn volume(&self) -> Option<f64> {
        let player = self.player.borrow();
        player.as_ref()?.property_f64("volume")
    }

    /// Устанавливает громкость (0..130).
    pub fn set_volume(&self, volume: f64) {
        if let Some(player) = self.player.borrow().as_ref() {
            let clamped = volume.clamp(0.0, 130.0);
            let _ = player.set_property("volume", &format!("{clamped:.0}"));
        }
    }

    /// Выключен ли звук.
    pub fn is_muted(&self) -> Option<bool> {
        let player = self.player.borrow();
        Some(player.as_ref()?.property("mute")? == "yes")
    }

    pub fn toggle_mute(&self) {
        if let Some(player) = self.player.borrow().as_ref() {
            let _ = player.command(&["cycle", "mute"]);
        }
    }

    pub fn stop(&self) {
        *self.pending.borrow_mut() = None;
        if let Some(player) = self.player.borrow().as_ref() {
            let _ = player.command(&["stop"]);
        }
    }

    /// Сводка телеметрии GPU (AMD sysfs) и libmpv для оверлея разработчика.
    pub fn dev_stats_text(&self) -> String {
        let mut lines = Vec::with_capacity(8);

        if let Some(gpu) = read_amd_gpu_stats() {
            lines.push(gpu);
        } else {
            lines.push("GPU: телеметрия sysfs недоступна".to_owned());
        }

        let (fbo_w, fbo_h) = self.fbo_size.get();
        let upscale = self.upscale.get();
        let deband = if self.deband.get() { "on" } else { "off" };
        let gsk = std::env::var("GSK_RENDERER").unwrap_or_else(|_| "auto".to_owned());

        if let Some(player) = self.player.borrow().as_ref() {
            let src_w = player.property("video-params/w").or_else(|| player.property("width")).unwrap_or_else(|| "?".to_owned());
            let src_h = player.property("video-params/h").or_else(|| player.property("height")).unwrap_or_else(|| "?".to_owned());
            let codec = player
                .property("video-format")
                .unwrap_or_else(|| "—".to_owned());
            let hwdec = player
                .property("hwdec-current")
                .filter(|s| !s.is_empty() && s != "no")
                .unwrap_or_else(|| "sw".to_owned());
            let vf_fps = player
                .property_f64("estimated-vf-fps")
                .or_else(|| player.property_f64("container-fps"))
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "—".to_owned());
            let drop_vo = player
                .property("vo-drop-frame-count")
                .unwrap_or_else(|| "0".to_owned());
            let drop_dec = player
                .property("decoder-drop-frame-count")
                .unwrap_or_else(|| "0".to_owned());
            let avsync = player
                .property_f64("avsync")
                .map(|v| format!("{:+.1} ms", v * 1000.0))
                .unwrap_or_else(|| "—".to_owned());
            let cache = player
                .property_f64("demuxer-cache-duration")
                .map(|v| format!("{v:.1} s"))
                .unwrap_or_else(|| "—".to_owned());
            let paused = if player.property("pause").as_deref() == Some("yes") {
                " [PAUSE]"
            } else {
                ""
            };

            let (backend, shader_count) = *self.upscale_backend.borrow();
            let upscale_desc = if upscale == UpscaleMode::Off {
                upscale.label().to_owned()
            } else {
                format!("{} [{shader_count} GLSL · {backend}]", upscale.label())
            };
            lines.push(format!("Video:   {src_w}×{src_h} → FBO {fbo_w}×{fbo_h} ({codec}, {hwdec}){paused}"));
            lines.push(format!(
                "Upscale: {upscale_desc} · Deband: {deband} · GSK: {gsk}",
            ));
            lines.push(format!(
                "FPS:     {vf_fps} · Drops: vo {drop_vo} / dec {drop_dec} · A/V: {avsync}"
            ));
            lines.push(format!(
                "Buffer:  {cache} · GL renders: {}",
                self.renders.get()
            ));
        } else {
            lines.push("mpv:     не инициализирован".to_owned());
        }

        lines.join("\n")
    }

    /// Отладочная строка о текущем видео (для демо-режима).
    pub fn debug_properties(&self) -> String {
        let updates = self.updates.load(std::sync::atomic::Ordering::Relaxed);
        match self.player.borrow().as_ref() {
            Some(player) => format!(
                "video-format={:?} width={:?} height={:?} time-pos={:?} vo-configured={:?} idle-active={:?} core-idle={:?} pause={:?} renders={} updates={} gl_ok={} area={}x{} mapped={} realized={} status={}",
                player.property("video-format"),
                player.property("width"),
                player.property("height"),
                player.property("time-pos"),
                player.property("vo-configured"),
                player.property("idle-active"),
                player.property("core-idle"),
                player.property("pause"),
                self.renders.get(),
                updates,
                self.gl_ok.get(),
                self.area.width(),
                self.area.height(),
                self.area.is_mapped(),
                self.area.is_realized(),
                self.status.text(),
            ),
            None => format!("mpv не инициализирован: {}", self.status.text()),
        }
    }
}

fn read_sysfs_u64(path: &std::path::Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// Читает телеметрию AMD GPU из `/sys/class/drm/card*/device/` (без внешних утилит и root).
fn read_amd_gpu_stats() -> Option<String> {
    let drm = std::fs::read_dir("/sys/class/drm").ok()?;
    for entry in drm.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !name_str.starts_with("card") || name_str.contains('-') {
            continue;
        }
        let dev = entry.path().join("device");
        let Some(busy) = read_sysfs_u64(&dev.join("gpu_busy_percent")) else {
            continue;
        };

        let mut parts = vec![format!("GPU:     {busy}%")];

        if let (Some(used), Some(total)) = (
            read_sysfs_u64(&dev.join("mem_info_vram_used")),
            read_sysfs_u64(&dev.join("mem_info_vram_total")),
        ) {
            let used_mib = used as f64 / (1024.0 * 1024.0);
            let total_gib = total as f64 / (1024.0 * 1024.0 * 1024.0);
            if used_mib >= 1024.0 {
                parts.push(format!("VRAM {:.2}/{total_gib:.1} GB", used_mib / 1024.0));
            } else {
                parts.push(format!("VRAM {used_mib:.0} MB/{total_gib:.1} GB"));
            }
        }

        if let Ok(hwmons) = std::fs::read_dir(dev.join("hwmon")) {
            if let Some(hw) = hwmons.flatten().next() {
                let hpath = hw.path();
                if let Some(temp_milli) = read_sysfs_u64(&hpath.join("temp1_input")) {
                    parts.push(format!("{} °C", temp_milli / 1000));
                }
                if let Some(power_micro) = read_sysfs_u64(&hpath.join("power1_average")) {
                    parts.push(format!("{} W", power_micro / 1_000_000));
                }
                if let Some(freq_hz) = read_sysfs_u64(&hpath.join("freq1_input")) {
                    parts.push(format!("{} MHz", freq_hz / 1_000_000));
                }
            }
        }

        return Some(parts.join(" · "));
    }
    None
}

unsafe fn create_player(
    update_sender: async_channel::Sender<()>,
    counter: std::sync::Arc<std::sync::atomic::AtomicU64>,
) -> Result<MpvPlayer, String> {
    let mpv = mpv_create();
    if mpv.is_null() {
        return Err("не удалось создать mpv".to_owned());
    }
    for (name, value) in [
        ("vo", "libmpv"),
        ("video-timing-offset", "0"),
        // Сохраняем исходные пропорции видео без обрезки кадра и субтитров.
        ("panscan", "0.0"),
        ("idle", "yes"),
        ("keep-open", "yes"),
        // auto-copy использует аппаратный декодер VA-API без гонок EGLImage-поверхностей в GtkGLArea.
        ("hwdec", "auto-copy"),
        ("video-sync", "audio"),
        ("input-default-bindings", "no"),
        ("input-vo-keyboard", "no"),
    ] {
        let name = CString::new(name).expect("имя опции");
        let value = CString::new(value).expect("значение опции");
        if mpv_set_option_string(mpv, name.as_ptr(), value.as_ptr()) < 0 {
            mpv_terminate_destroy(mpv);
            return Err("mpv: не удалось задать опцию".to_owned());
        }
    }
    // 16-битный буфер (нативный FP16 на AMD RDNA) — предотвращает бандинг в многопроходных шейдерах.
    let _ = mpv_set_option_string(mpv, c"fbo-format".as_ptr(), c"rgba16f".as_ptr());
    let _ = mpv_set_option_string(mpv, c"dither-depth".as_ptr(), c"auto".as_ptr());
    // Оптимальные параметры deband для аниме-градиентов (включается свойством `deband`).
    let _ = mpv_set_option_string(mpv, c"deband-iterations".as_ptr(), c"2".as_ptr());
    let _ = mpv_set_option_string(mpv, c"deband-threshold".as_ptr(), c"35".as_ptr());
    let _ = mpv_set_option_string(mpv, c"deband-range".as_ptr(), c"16".as_ptr());
    let _ = mpv_set_option_string(mpv, c"deband-grain".as_ptr(), c"12".as_ptr());
    // Дисковый кеш скомпилированных GLSL-шейдеров — ускоряет переключение пресетов Anime4K.
    if let Some(cache_dir) = upscale::mpv_shader_cache_dir() {
        if let Ok(c_path) = CString::new(cache_dir.to_string_lossy().as_ref()) {
            let _ = mpv_set_option_string(mpv, c"gpu-shader-cache".as_ptr(), c"yes".as_ptr());
            let _ = mpv_set_option_string(mpv, c"gpu-shader-cache-dir".as_ptr(), c_path.as_ptr());
        }
    }
    if std::env::var("ANIXART_DEMO_VIDEO").is_ok() {
        let _ = mpv_set_option_string(mpv, c"terminal".as_ptr(), c"yes".as_ptr());
        let _ = mpv_set_option_string(mpv, c"msg-level".as_ptr(), c"all=v".as_ptr());
    }
    if mpv_initialize(mpv) < 0 {
        mpv_terminate_destroy(mpv);
        return Err("mpv: initialize failed".to_owned());
    }

    let update_ptr = Box::into_raw(Box::new(UpdateContext {
        sender: update_sender,
        counter,
    }));

    let mut init = MpvOpenglInitParams {
        get_proc_address: Some(get_proc_address),
        get_proc_address_ctx: ptr::null_mut(),
    };
    let api = CString::new("opengl").expect("api type");
    let mut params = [
        MpvRenderParam {
            type_: MPV_RENDER_PARAM_API_TYPE,
            data: api.as_ptr() as *mut c_void,
        },
        MpvRenderParam {
            type_: MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
            data: &mut init as *mut _ as *mut c_void,
        },
        MpvRenderParam {
            type_: MPV_RENDER_PARAM_INVALID,
            data: ptr::null_mut(),
        },
    ];
    let mut render: *mut c_void = ptr::null_mut();
    if mpv_render_context_create(&mut render, mpv, params.as_mut_ptr()) < 0 {
        drop(Box::from_raw(update_ptr));
        mpv_terminate_destroy(mpv);
        return Err("mpv: не удалось создать render context".to_owned());
    }

    let created = MpvPlayer {
        mpv,
        render,
        update: update_ptr,
    };
    mpv_render_context_set_update_callback(
        render,
        Some(update_callback),
        update_ptr as *mut c_void,
    );
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpv_core_is_available() {
        unsafe {
            libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
            let handle = mpv_create();
            assert!(!handle.is_null(), "mpv_create вернул null");
            let result = mpv_initialize(handle);
            assert_eq!(result, 0, "mpv_initialize: {result}");
            mpv_terminate_destroy(handle);
        }
    }
}
