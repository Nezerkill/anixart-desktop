//! Встроенный плеер: libmpv render API рисует кадр в `GtkGLArea`.

use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CString};
use std::ptr;
use std::rc::Rc;

use gtk::prelude::*;

#[link(name = "mpv")]
extern "C" {
    fn mpv_create() -> *mut c_void;
    fn mpv_initialize(ctx: *mut c_void) -> c_int;
    fn mpv_set_option_string(ctx: *mut c_void, name: *const c_char, data: *const c_char) -> c_int;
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
    fn mpv_render_context_render(ctx: *mut c_void, params: *mut MpvRenderParam) -> c_int;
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

const MPV_RENDER_PARAM_INVALID: c_int = 0;
const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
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

struct MpvPlayer {
    mpv: *mut c_void,
    render: *mut c_void,
    _update: Box<UpdateContext>,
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
}

// Намеренно не освобождаем ресурсы в Drop: GL-контекст к моменту выхода может быть
// уже уничтожен, а mpv_render_context_free требует текущего контекста. Плеер один
// на процесс, поэтому утечка ограничена и безопасна.
impl Drop for MpvPlayer {
    fn drop(&mut self) {}
}

/// Видеоповерхность с GLArea и управлением.
#[derive(Clone)]
pub struct MpvSurface {
    pub root: gtk::Box,
    area: gtk::GLArea,
    player: Rc<RefCell<Option<MpvPlayer>>>,
    pending: Rc<RefCell<Option<String>>>,
    status: gtk::Label,
    renders: Rc<std::cell::Cell<u64>>,
    gl_ok: Rc<std::cell::Cell<bool>>,
    updates: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl MpvSurface {
    pub fn new() -> Self {
        let area = gtk::GLArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_has_depth_buffer(false);
        area.set_size_request(-1, 360);
        area.add_css_class("view");

        let status = gtk::Label::new(Some(""));
        status.set_visible(false);
        status.set_wrap(true);
        status.set_xalign(0.0);
        status.add_css_class("dim-label");

        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        root.append(&area);
        root.append(&status);

        let player: Rc<RefCell<Option<MpvPlayer>>> = Rc::new(RefCell::new(None));
        let pending: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let renders = Rc::new(std::cell::Cell::new(0u64));
        let gl_ok = Rc::new(std::cell::Cell::new(false));
        let updates = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));

        let updates_for_player = updates.clone();
        area.connect_realize({
            let player = player.clone();
            let pending = pending.clone();
            let status = status.clone();
            let area = area.clone();
            move |_| {
                area.make_current();
                if let Some(error) = area.error() {
                    status.set_text(&format!("GL-контекст недоступен: {error}"));
                    status.set_visible(true);
                    return;
                }
                let (sender, receiver) = async_channel::bounded(1);
                let area_for_render = area.clone();
                glib::spawn_future_local(async move {
                    while receiver.recv().await.is_ok() {
                        area_for_render.queue_render();
                    }
                });
                match unsafe { create_player(sender, updates_for_player.clone()) } {
                    Ok(created) => {
                        *player.borrow_mut() = Some(created);
                        status.set_text("");
                        if let Some(url) = pending.borrow_mut().take() {
                            if let Some(player) = player.borrow().as_ref() {
                                let _ = player.command(&["loadfile", &url]);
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

        area.connect_render({
            let player = player.clone();
            let renders = renders.clone();
            let gl_ok = gl_ok.clone();
            move |area, _context| {
                renders.set(renders.get() + 1);
                let mut fbo: i32 = 0;
                if !unsafe { gl_get_integerv(GL_FRAMEBUFFER_BINDING, &mut fbo) } {
                    eprintln!("GL: glGetIntegerv недоступен");
                    return glib::Propagation::Stop;
                }
                gl_ok.set(true);
                let scale = area.scale_factor();
                let width = area.width().saturating_mul(scale).max(1);
                let height = area.height().saturating_mul(scale).max(1);
                if let Some(player) = player.borrow().as_ref() {
                    let mut fbo_param = MpvOpenglFbo {
                        fbo,
                        w: width,
                        h: height,
                        internal_format: 0,
                    };
                    let mut flip_y: i32 = 1;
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
                            type_: MPV_RENDER_PARAM_INVALID,
                            data: ptr::null_mut(),
                        },
                    ];
                    unsafe {
                        mpv_render_context_render(player.render, params.as_mut_ptr());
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
            status,
            renders,
            gl_ok,
            updates,
        }
    }

    /// Загружает видео (если контекст ещё не готов, запомнит ссылку).
    pub fn play(&self, url: &str) {
        match self.player.borrow().as_ref() {
            Some(player) => {
                if let Err(error) = player.command(&["loadfile", url]) {
                    self.status.set_text(&error);
                } else {
                    self.status.set_text("");
                }
            }
            None => *self.pending.borrow_mut() = Some(url.to_owned()),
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

    pub fn stop(&self) {
        if let Some(player) = self.player.borrow().as_ref() {
            let _ = player.command(&["stop"]);
        }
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

unsafe fn create_player(
    update_sender: async_channel::Sender<()>,
    counter: std::sync::Arc<std::sync::atomic::AtomicU64>,
) -> Result<MpvPlayer, String> {
    // GTK выставляет локаль из окружения, а libmpv работает только с LC_NUMERIC=C.
    libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
    let mpv = mpv_create();
    if mpv.is_null() {
        return Err("не удалось создать mpv".to_owned());
    }
    for (name, value) in [
        ("vo", "libmpv"),
        // Заполнять кадр целиком (обрезая поля), чтобы не было чёрных полос.
        ("panscan", "1.0"),
        ("idle", "yes"),
        ("keep-open", "yes"),
        ("hwdec", "auto-safe"),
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
    if std::env::var("ANIXART_DEMO_VIDEO").is_ok() {
        let _ = mpv_set_option_string(mpv, c"terminal".as_ptr(), c"yes".as_ptr());
        let _ = mpv_set_option_string(mpv, c"msg-level".as_ptr(), c"all=v".as_ptr());
    }
    if mpv_initialize(mpv) < 0 {
        mpv_terminate_destroy(mpv);
        return Err("mpv: initialize failed".to_owned());
    }

    let update = Box::new(UpdateContext {
        sender: update_sender,
        counter,
    });
    let update_ptr: *mut UpdateContext = &*update as *const _ as *mut _;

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
        mpv_terminate_destroy(mpv);
        return Err("mpv: не удалось создать render context".to_owned());
    }

    let created = MpvPlayer {
        mpv,
        render,
        _update: update,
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
            let handle = mpv_create();
            assert!(!handle.is_null(), "mpv_create вернул null");
            let result = mpv_initialize(handle);
            assert_eq!(result, 0, "mpv_initialize: {result}");
            mpv_terminate_destroy(handle);
        }
    }
}
