use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use anixart_api::endpoints::{EpisodeApi, HistoryApi};
use anixart_api::models::Episode;
use anixart_parsers::{ParsedVideo, Stream};
use libadwaita as adw;

use crate::config;
use crate::mpv::{MpvSurface, PlayOptions};
use crate::runtime;
use crate::state::AppState;
use crate::ui::episodes::{resolve, EpisodeRef, Resolved};
use crate::upscale::UpscaleMode;

type HttpHeaders = (Option<String>, Option<String>);
type CloseSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
type PipDone = Option<Box<dyn FnOnce()>>;
type PipFn = Rc<dyn Fn(bool, PipDone)>;

const PIP_WIDTH: i32 = 480;
const PIP_HEIGHT: i32 = 270;
const PIP_MARGIN: i32 = 20;

#[derive(Clone, Debug)]
struct HyprPipInfo {
    address: String,
    was_floating: bool,
    was_pinned: bool,
    prev_size: Option<(i32, i32)>,
    prev_at: Option<(i32, i32)>,
}

#[derive(Clone, Debug, Default)]
struct PipRestore {
    prev_default_size: (i32, i32),
    hypr: Option<HyprPipInfo>,
}

fn is_hyprland() -> bool {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
}

fn hyprctl_json(args: &[&str]) -> Option<serde_json::Value> {
    let out = std::process::Command::new("hyprctl")
        .arg("-j")
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

fn hyprctl_eval_lua(lua: &str) -> bool {
    let Ok(out) = std::process::Command::new("hyprctl")
        .args(["eval", lua])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lower = stdout.to_ascii_lowercase();
    !lower.contains("error:") && !lower.contains("unknown request")
}

/// Находит окно AnixArt в Hyprland, переводит его в плавающий закреплённый PiP в правом нижнем углу.
/// Поддерживает как Hyprland 0.57+ (Lua `hl.dsp.window.*`), так и классический `hyprctl dispatch`.
fn hypr_enter_pip() -> Option<HyprPipInfo> {
    if !is_hyprland() {
        return None;
    }
    let clients = hyprctl_json(&["clients"])?;
    let client = clients
        .as_array()?
        .iter()
        .find(|c| {
            c.get("class")
                .and_then(|v| v.as_str())
                .is_some_and(|cls| cls.eq_ignore_ascii_case("com.swiftsoft.anixartd.desktop"))
        })
        .cloned()
        .or_else(|| hyprctl_json(&["activewindow"]))?;

    let address = client.get("address")?.as_str()?.to_owned();
    let was_floating = client
        .get("floating")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let was_pinned = client
        .get("pinned")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let prev_size = client.get("size").and_then(|v| v.as_array()).and_then(|a| {
        Some((a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32))
    });
    let prev_at = client.get("at").and_then(|v| v.as_array()).and_then(|a| {
        Some((a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32))
    });

    // Вычисляем рабочую область активного монитора с учётом scale, transform и reserved-панелей.
    let (mon_x, mon_y, mon_w, mon_h, res_l, res_t, res_r, res_b) = hyprctl_json(&["monitors"])
        .and_then(|m| {
            let arr = m.as_array()?;
            let mon = arr
                .iter()
                .find(|x| x.get("focused").and_then(|f| f.as_bool()).unwrap_or(false))
                .or_else(|| arr.first())?;
            let x = mon.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let y = mon.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let raw_w = mon.get("width").and_then(|v| v.as_f64()).unwrap_or(1920.0);
            let raw_h = mon.get("height").and_then(|v| v.as_f64()).unwrap_or(1080.0);
            let transform = mon.get("transform").and_then(|v| v.as_i64()).unwrap_or(0);
            let (w, h) = if transform % 2 != 0 {
                (raw_h, raw_w)
            } else {
                (raw_w, raw_h)
            };
            let scale = mon
                .get("scale")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0)
                .max(0.5);
            let reserved = mon.get("reserved").and_then(|v| v.as_array());
            let r_get = |i: usize| {
                reserved
                    .and_then(|a| a.get(i))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32
            };
            Some((
                x,
                y,
                (w / scale).round() as i32,
                (h / scale).round() as i32,
                r_get(0),
                r_get(1),
                r_get(2),
                r_get(3),
            ))
        })
        .unwrap_or((0, 0, 1920, 1080, 0, 0, 0, 0));

    let target_x = mon_x + (mon_w - res_r - PIP_WIDTH - PIP_MARGIN).max(res_l);
    let target_y = mon_y + (mon_h - res_b - PIP_HEIGHT - PIP_MARGIN).max(res_t);

    let lua = format!(
        "local w = nil; \
         for _, c in ipairs(hl.get_windows()) do if c.address == \"{address}\" then w = c break end end; \
         if w then \
           if not w.floating then hl.dispatch(hl.dsp.window.float({{ action = \"toggle\", window = w }})) end; \
           hl.dispatch(hl.dsp.window.resize({{ x = {PIP_WIDTH}, y = {PIP_HEIGHT}, relative = false, window = w }})); \
           hl.dispatch(hl.dsp.window.move({{ x = {target_x}, y = {target_y}, relative = false, window = w }})); \
           if not w.pinned then hl.dispatch(hl.dsp.window.pin({{ window = w }})) end; \
         end"
    );

    if !hyprctl_eval_lua(&lua) {
        let mut cmds = Vec::new();
        if !was_floating {
            cmds.push(format!("dispatch setfloating address:{address}"));
        }
        cmds.push(format!(
            "dispatch resizewindowpixel exact {PIP_WIDTH} {PIP_HEIGHT},address:{address}"
        ));
        cmds.push(format!(
            "dispatch movewindowpixel exact {target_x} {target_y},address:{address}"
        ));
        if !was_pinned {
            cmds.push(format!("dispatch pin address:{address}"));
        }
        let _ = std::process::Command::new("hyprctl")
            .args(["--batch", &cmds.join(" ; ")])
            .output();
    }

    Some(HyprPipInfo {
        address,
        was_floating,
        was_pinned,
        prev_size,
        prev_at,
    })
}

/// Возвращает окно Hyprland из режима PiP в исходное состояние (открепляет и возвращает тайлинг/размер).
fn hypr_exit_pip(info: HyprPipInfo) {
    if !is_hyprland() {
        return;
    }
    let addr = info.address;
    let was_pinned_lua = if info.was_pinned { "true" } else { "false" };
    let was_floating_lua = if info.was_floating { "true" } else { "false" };
    let restore_geom_lua = match (info.prev_size, info.prev_at) {
        (Some((w, h)), Some((x, y))) => format!(
            "hl.dispatch(hl.dsp.window.resize({{ x = {w}, y = {h}, relative = false, window = w }})); \
             hl.dispatch(hl.dsp.window.move({{ x = {x}, y = {y}, relative = false, window = w }}));"
        ),
        (Some((w, h)), None) => format!(
            "hl.dispatch(hl.dsp.window.resize({{ x = {w}, y = {h}, relative = false, window = w }}));"
        ),
        _ => String::new(),
    };

    let lua = format!(
        "local w = nil; \
         for _, c in ipairs(hl.get_windows()) do if c.address == \"{addr}\" then w = c break end end; \
         if w then \
           if w.pinned and not {was_pinned_lua} then hl.dispatch(hl.dsp.window.pin({{ window = w }})) end; \
           if w.floating and not {was_floating_lua} then \
             hl.dispatch(hl.dsp.window.float({{ action = \"toggle\", window = w }})) \
           elseif w.floating then \
             {restore_geom_lua} \
           end; \
         end"
    );

    if hyprctl_eval_lua(&lua) {
        return;
    }

    // Fallback для классического Hyprland (< 0.57): проверяем фактическое состояние перед toggle.
    let (cur_pinned, cur_floating) = hyprctl_json(&["clients"])
        .and_then(|clients| {
            clients.as_array()?.iter().find_map(|c| {
                if c.get("address")?.as_str()? == addr {
                    Some((
                        c.get("pinned").and_then(|v| v.as_bool()).unwrap_or(true),
                        c.get("floating").and_then(|v| v.as_bool()).unwrap_or(true),
                    ))
                } else {
                    None
                }
            })
        })
        .unwrap_or((true, true));

    let mut cmds = Vec::new();
    if cur_pinned && !info.was_pinned {
        cmds.push(format!("dispatch pin address:{addr}"));
    }
    if cur_floating && !info.was_floating {
        cmds.push(format!("dispatch settiled address:{addr}"));
    } else if cur_floating {
        if let Some((w, h)) = info.prev_size {
            cmds.push(format!(
                "dispatch resizewindowpixel exact {w} {h},address:{addr}"
            ));
        }
        if let Some((x, y)) = info.prev_at {
            cmds.push(format!(
                "dispatch movewindowpixel exact {x} {y},address:{addr}"
            ));
        }
    }
    if !cmds.is_empty() {
        let _ = std::process::Command::new("hyprctl")
            .args(["--batch", &cmds.join(" ; ")])
            .output();
    }
}

fn format_time(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    format!(
        "{:02}:{:02}:{:02}",
        total / 3600,
        (total % 3600) / 60,
        total % 60
    )
}

/// Прозрачный курсор — чтобы спрятать указатель вместе с контролами.
fn blank_cursor() -> Option<gtk::gdk::Cursor> {
    gtk::gdk::Cursor::from_name("none", None).or_else(|| {
        let bytes = glib::Bytes::from_static(&[0, 0, 0, 0]);
        let texture =
            gtk::gdk::MemoryTexture::new(1, 1, gtk::gdk::MemoryFormat::R8g8b8a8, &bytes, 4);
        Some(gtk::gdk::Cursor::from_texture(&texture, 0, 0, None))
    })
}

/// Проверяет, открыт ли сейчас какой-либо выпадающий список внутри панели управления.
fn has_open_popover(widget: &impl IsA<gtk::Widget>) -> bool {
    let mut child = widget.first_child();
    while let Some(c) = child {
        if let Some(popover) = c.downcast_ref::<gtk::Popover>() {
            if popover.is_mapped() {
                return true;
            }
        }
        if has_open_popover(&c) {
            return true;
        }
        child = c.next_sibling();
    }
    false
}

/// Показ/скрытие верхней и нижней панелей без unmap: popup выпадающих списков не должен уничтожаться.
fn show_controls(top: &gtk::Box, bottom: &gtk::Box, visible: bool) {
    let opacity = if visible { 1.0 } else { 0.0 };
    top.set_opacity(opacity);
    top.set_can_target(visible);
    bottom.set_opacity(opacity);
    bottom.set_can_target(visible);
}

fn quality_rank(quality: &str) -> u32 {
    quality
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}

fn sync_nav_buttons(episodes: &[Episode], selected: u32, prev: &gtk::Button, next: &gtk::Button) {
    let index = selected as usize;
    let valid = !episodes.is_empty() && index < episodes.len();
    prev.set_sensitive(valid && index > 0);
    next.set_sensitive(valid && index + 1 < episodes.len());
}

fn sync_pause_icon(surface: &MpvSurface, pause: &gtk::Button) {
    let paused = surface.is_paused().unwrap_or(false);
    pause.set_icon_name(if paused {
        "media-playback-start-symbolic"
    } else {
        "media-playback-pause-symbolic"
    });
}

fn sync_mute_icon(surface: &MpvSurface, mute: &gtk::Button) {
    let muted = surface.is_muted().unwrap_or(false);
    mute.set_icon_name(if muted {
        "audio-volume-muted-symbolic"
    } else {
        "audio-volume-high-symbolic"
    });
}

fn toggle_fullscreen_window(overlay: &gtk::Overlay, fullscreen: &gtk::Button) {
    if let Some(window) = overlay.root().and_downcast::<gtk::Window>() {
        if window.is_fullscreen() {
            window.unfullscreen();
            fullscreen.set_icon_name("view-fullscreen-symbolic");
        } else {
            window.fullscreen();
            fullscreen.set_icon_name("view-restore-symbolic");
        }
    }
}

/// Показывает потоки в плеере и в выборе качества.
#[allow(clippy::too_many_arguments)]
fn apply_streams(
    parsed: ParsedVideo,
    title_text: &str,
    quality: &gtk::DropDown,
    updating_quality: &Rc<Cell<bool>>,
    streams_store: &Rc<RefCell<Vec<Stream>>>,
    http_headers: &Rc<RefCell<HttpHeaders>>,
    surface: &MpvSurface,
    title: &gtk::Label,
    pause: &gtk::Button,
) {
    title.set_text(title_text);
    let best = parsed
        .streams
        .iter()
        .enumerate()
        .max_by_key(|(_, stream)| quality_rank(&stream.quality))
        .map(|(index, _)| index)
        .unwrap_or(0);
    let names: Vec<String> = parsed
        .streams
        .iter()
        .map(|stream| stream.quality.clone())
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();

    updating_quality.set(true);
    quality.set_model(Some(&gtk::StringList::new(&refs)));
    quality.set_sensitive(!names.is_empty());
    quality.set_selected(best as u32);
    updating_quality.set(false);

    *http_headers.borrow_mut() = (parsed.cookie.clone(), parsed.referer.clone());
    *streams_store.borrow_mut() = parsed.streams;
    if let Some(stream) = streams_store.borrow().get(best) {
        surface.play_with_options(
            &stream.url,
            PlayOptions {
                cookie: parsed.cookie,
                referer: parsed.referer,
                start_seconds: None,
            },
        );
        pause.set_icon_name("media-playback-pause-symbolic");
    }
}

/// Видео-слой поверх всего окна: видео на весь экран, контролы всплывают по наведению.
#[derive(Clone)]
pub struct PlayerPage {
    pub root: gtk::Overlay,
    surface: MpvSurface,
    state: AppState,
    current: Rc<RefCell<EpisodeRef>>,
    streams: Rc<RefCell<Vec<Stream>>>,
    http_headers: Rc<RefCell<HttpHeaders>>,
    updating_quality: Rc<Cell<bool>>,
    quality: gtk::DropDown,
    updating_upscale: Rc<Cell<bool>>,
    upscale_dropdown: gtk::DropDown,
    episodes: Rc<RefCell<Vec<Episode>>>,
    release_id: Rc<Cell<i64>>,
    updating_episodes: Rc<Cell<bool>>,
    episode_gen: Rc<Cell<u64>>,
    episode_dropdown: gtk::DropDown,
    prev_ep: gtk::Button,
    next_ep: gtk::Button,
    pause: gtk::Button,
    fullscreen: gtk::Button,
    mute: gtk::Button,
    volume: gtk::Scale,
    updating_volume: Rc<Cell<bool>>,
    seek: gtk::Scale,
    time: gtk::Label,
    last_seek: Rc<Cell<Instant>>,
    title: gtk::Label,
    status: gtk::Label,
    dev_hud: gtk::Label,
    dev_overlay: Rc<Cell<bool>>,
    top_bar: gtk::Box,
    bottom_bar: gtk::Box,
    controls_visible: Rc<Cell<bool>>,
    is_open: Rc<Cell<bool>>,
    is_pip: Rc<Cell<bool>>,
    set_pip_fn: PipFn,
    perform_close: Rc<dyn Fn()>,
    last_pointer: Rc<Cell<Option<(f64, f64)>>>,
    schedule_hide: Rc<dyn Fn()>,
    on_opened: CloseSlot,
    on_closed: CloseSlot,
}

impl PlayerPage {
    pub fn new(state: &AppState) -> Self {
        let surface = MpvSurface::new(state.upscale(), state.deband());
        let current: Rc<RefCell<EpisodeRef>> = Rc::new(RefCell::new(None));
        let streams: Rc<RefCell<Vec<Stream>>> = Rc::new(RefCell::new(Vec::new()));
        let http_headers: Rc<RefCell<HttpHeaders>> = Rc::new(RefCell::new((None, None)));
        let updating_quality = Rc::new(Cell::new(false));
        let updating_upscale = Rc::new(Cell::new(false));
        let episodes: Rc<RefCell<Vec<Episode>>> = Rc::new(RefCell::new(Vec::new()));
        let release_id = Rc::new(Cell::new(0i64));
        let updating_episodes = Rc::new(Cell::new(false));
        let episode_gen = Rc::new(Cell::new(0u64));
        let updating_volume = Rc::new(Cell::new(false));

        let title = gtk::Label::new(Some("Ничего не воспроизводится"));
        title.add_css_class("title-3");
        title.set_xalign(0.0);
        title.set_wrap(true);
        title.set_hexpand(true);

        // Выбор серии прямо в плеере.
        let episode_dropdown = gtk::DropDown::from_strings(&["Серия"]);
        episode_dropdown.set_sensitive(false);

        // Качество (с сохранением текущей позиции и сетевых заголовков).
        let quality = gtk::DropDown::from_strings(&["Качество"]);
        quality.set_sensitive(false);
        quality.connect_selected_notify({
            let surface = surface.clone();
            let streams = streams.clone();
            let http_headers = http_headers.clone();
            let updating = updating_quality.clone();
            move |dropdown| {
                if updating.get() {
                    return;
                }
                if let Some(stream) = streams.borrow().get(dropdown.selected() as usize) {
                    let (cookie, referer) = http_headers.borrow().clone();
                    let start_seconds = surface.position().map(|(pos, _)| pos);
                    surface.play_with_options(
                        &stream.url,
                        PlayOptions {
                            cookie,
                            referer,
                            start_seconds,
                        },
                    );
                }
            }
        });

        // Перемотка.
        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
        seek.set_hexpand(true);
        seek.set_draw_value(false);
        let time = gtk::Label::new(Some("00:00:00 / 00:00:00"));
        time.add_css_class("player-time-pill");
        let last_seek = Rc::new(Cell::new(Instant::now() - Duration::from_secs(10)));
        seek.connect_change_value({
            let surface = surface.clone();
            let last_seek = last_seek.clone();
            move |_, _, value| {
                last_seek.set(Instant::now());
                surface.seek(value);
                glib::Propagation::Proceed
            }
        });

        let prev_ep = gtk::Button::builder()
            .icon_name("media-skip-backward-symbolic")
            .tooltip_text("Предыдущая серия")
            .sensitive(false)
            .build();
        prev_ep.add_css_class("flat");
        prev_ep.add_css_class("player-osd-pill");

        let pause = gtk::Button::builder()
            .icon_name("media-playback-pause-symbolic")
            .tooltip_text("Пауза (Space)")
            .build();
        pause.add_css_class("player-play-btn");

        let next_ep = gtk::Button::builder()
            .icon_name("media-skip-forward-symbolic")
            .tooltip_text("Следующая серия")
            .sensitive(false)
            .build();
        next_ep.add_css_class("flat");
        next_ep.add_css_class("player-osd-pill");

        let back = gtk::Button::builder()
            .icon_name("media-seek-backward-symbolic")
            .tooltip_text("Назад на 10 с (←)")
            .build();
        back.add_css_class("flat");
        back.add_css_class("player-osd-pill");

        let forward = gtk::Button::builder()
            .icon_name("media-seek-forward-symbolic")
            .tooltip_text("Вперёд на 10 с (→)")
            .build();
        forward.add_css_class("flat");
        forward.add_css_class("player-osd-pill");

        let mute = gtk::Button::builder()
            .icon_name("audio-volume-high-symbolic")
            .tooltip_text("Звук (M)")
            .build();
        mute.add_css_class("flat");
        mute.add_css_class("player-osd-pill");

        let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 5.0);
        volume.set_width_request(108);
        volume.set_draw_value(false);
        volume.set_value(100.0);
        volume.set_tooltip_text(Some("Громкость (↑ / ↓)"));

        let pip = gtk::Button::builder()
            .icon_name("window-restore-symbolic")
            .tooltip_text("Картинка в картинке (P)")
            .build();
        pip.add_css_class("flat");
        pip.add_css_class("player-osd-pill");

        let fullscreen = gtk::Button::builder()
            .icon_name("view-fullscreen-symbolic")
            .tooltip_text("Во весь экран (F)")
            .build();
        fullscreen.add_css_class("flat");
        fullscreen.add_css_class("player-osd-pill");

        let close = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text("Закрыть плеер (Esc)")
            .build();
        close.add_css_class("flat");
        close.add_css_class("player-osd-pill");

        let close_pip = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text("Закрыть плеер")
            .visible(false)
            .build();
        close_pip.add_css_class("flat");
        close_pip.add_css_class("player-osd-pill");

        let mark = gtk::Button::with_label("Просмотрено");
        mark.set_tooltip_text(Some("Отметить серию просмотренной"));
        mark.add_css_class("flat");
        mark.add_css_class("player-osd-pill");

        let status = gtk::Label::new(None);
        status.set_wrap(true);
        status.set_xalign(0.0);
        status.add_css_class("error");

        // Апскейлинг аниме на GPU AMD в реальном времени (Выкл / 1080p / 2K / 4K).
        let upscale_labels: Vec<&str> = UpscaleMode::ALL
            .iter()
            .map(|m| m.player_label())
            .collect();
        let upscale_dropdown = gtk::DropDown::from_strings(&upscale_labels);
        upscale_dropdown.set_tooltip_text(Some("Апскейлинг аниме (AMD FSR + CAS)"));
        upscale_dropdown.set_selected(state.upscale().as_index());
        upscale_dropdown.connect_selected_notify({
            let state = state.clone();
            let surface = surface.clone();
            let status = status.clone();
            let updating = updating_upscale.clone();
            move |dropdown| {
                if updating.get() {
                    return;
                }
                let mode = UpscaleMode::from_index(dropdown.selected());
                state.set_upscale(mode);
                config::save_upscale(mode.as_key());
                match surface.set_upscale(mode) {
                    Ok(()) => {
                        if mode == UpscaleMode::Off {
                            status.set_text("");
                        } else {
                            status.set_text(&format!(
                                "Апскейлинг AMD: {} (FSR + CAS)",
                                mode.label()
                            ));
                        }
                    }
                    Err(error) => status.set_text(&error),
                }
            }
        });

        let top_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        top_bar.add_css_class("player-top-bar");
        top_bar.set_valign(gtk::Align::Start);
        top_bar.append(&title);
        top_bar.append(&episode_dropdown);
        top_bar.append(&quality);
        top_bar.append(&upscale_dropdown);
        top_bar.append(&close);
        top_bar.set_opacity(0.0);
        top_bar.set_can_target(false);

        let seek_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        seek_row.append(&seek);
        seek_row.append(&time);

        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        let bottom_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        bottom_row.set_valign(gtk::Align::Center);
        bottom_row.append(&prev_ep);
        bottom_row.append(&back);
        bottom_row.append(&pause);
        bottom_row.append(&forward);
        bottom_row.append(&next_ep);
        bottom_row.append(&mute);
        bottom_row.append(&volume);
        bottom_row.append(&spacer);
        bottom_row.append(&mark);
        bottom_row.append(&pip);
        bottom_row.append(&fullscreen);
        bottom_row.append(&close_pip);

        if let Some(display) = gtk::gdk::Display::default() {
            let provider = gtk::CssProvider::new();
            provider.load_from_string(
                ".player-overlay popover.background, \
                 .player-overlay popover > contents, \
                 .player-overlay popover > arrow { \
                    box-shadow: none; \
                    filter: none; \
                }",
            );
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        let bottom_bar = gtk::Box::new(gtk::Orientation::Vertical, 8);
        bottom_bar.add_css_class("player-bottom-bar");
        bottom_bar.set_valign(gtk::Align::End);
        bottom_bar.append(&seek_row);
        bottom_bar.append(&bottom_row);
        bottom_bar.append(&status);
        bottom_bar.set_opacity(0.0);
        bottom_bar.set_can_target(false);

        let dev_overlay = Rc::new(Cell::new(state.dev_overlay()));
        let dev_hud = gtk::Label::new(None);
        dev_hud.add_css_class("dev-hud");
        dev_hud.set_xalign(0.0);
        dev_hud.set_halign(gtk::Align::Start);
        dev_hud.set_valign(gtk::Align::Start);
        dev_hud.set_margin_top(68);
        dev_hud.set_margin_start(16);
        dev_hud.set_can_target(false);
        dev_hud.set_visible(dev_overlay.get());

        let is_open = Rc::new(Cell::new(false));
        let overlay = gtk::Overlay::new();
        overlay.add_css_class("player-overlay");
        overlay.set_focusable(true);
        overlay.set_child(Some(&surface.root));
        overlay.add_overlay(&top_bar);
        overlay.add_overlay(&bottom_bar);
        overlay.add_overlay(&dev_hud);

        // Двойной клик по видео переключает полноэкранный режим (с выходом из PiP, если активен).
        let click = gtk::GestureClick::new();
        click.connect_pressed({
            let fullscreen = fullscreen.clone();
            move |_, n_press, _, _| {
                if n_press == 2 {
                    fullscreen.emit_clicked();
                }
            }
        });
        surface.root.add_controller(click);

        // Выбор серии.
        episode_dropdown.connect_selected_notify({
            let state = state.clone();
            let episodes = episodes.clone();
            let release_id = release_id.clone();
            let updating_episodes = updating_episodes.clone();
            let episode_gen = episode_gen.clone();
            let surface = surface.clone();
            let quality = quality.clone();
            let updating_quality = updating_quality.clone();
            let streams = streams.clone();
            let http_headers = http_headers.clone();
            let title = title.clone();
            let status = status.clone();
            let current = current.clone();
            let pause = pause.clone();
            let prev_ep = prev_ep.clone();
            let next_ep = next_ep.clone();
            let is_open = is_open.clone();
            move |dropdown| {
                let selected = dropdown.selected();
                sync_nav_buttons(&episodes.borrow(), selected, &prev_ep, &next_ep);
                if updating_episodes.get() {
                    return;
                }
                let index = selected as usize;
                let Some(episode) = episodes.borrow().get(index).cloned() else {
                    return;
                };
                let rid = release_id.get();
                let current_gen = episode_gen.get().wrapping_add(1);
                episode_gen.set(current_gen);
                let local_file = state.downloads().local_path(crate::downloads::EpisodeKey {
                    release_id: rid,
                    source_id: episode.source_id,
                    position: episode.position,
                });
                status.set_text(if local_file.is_some() {
                    "Открытие локальной серии…"
                } else {
                    "Загрузка серии…"
                });
                let client = state.client();
                let episode_for_resolve = episode.clone();
                let (sender, receiver) = async_channel::bounded(1);
                runtime::spawn(async move {
                    let result = if let Some(path) = local_file {
                        let text = if episode_for_resolve.name.trim().is_empty() {
                            format!("Эпизод {}", episode_for_resolve.position)
                        } else {
                            episode_for_resolve.name.clone()
                        };
                        Ok(Resolved::Video {
                            parsed: Box::new(ParsedVideo {
                                streams: vec![Stream {
                                    quality: "Локальный".to_owned(),
                                    url: path.to_string_lossy().into_owned(),
                                }],
                                cookie: None,
                                referer: None,
                            }),
                            title: text,
                        })
                    } else {
                        match client {
                            Ok(client) => resolve(&client, rid, &episode_for_resolve).await,
                            Err(error) => Err(error.to_string()),
                        }
                    };
                    let _ = sender.send((episode, result)).await;
                });
                glib::spawn_future_local({
                    let state = state.clone();
                    let episode_gen = episode_gen.clone();
                    let surface = surface.clone();
                    let quality = quality.clone();
                    let updating_quality = updating_quality.clone();
                    let streams = streams.clone();
                    let http_headers = http_headers.clone();
                    let title = title.clone();
                    let status = status.clone();
                    let current = current.clone();
                    let pause = pause.clone();
                    let is_open = is_open.clone();
                    async move {
                        match receiver.recv().await {
                            Ok((
                                episode,
                                Ok(Resolved::Video {
                                    parsed,
                                    title: text,
                                }),
                            )) => {
                                if !is_open.get() || episode_gen.get() != current_gen {
                                    return;
                                }
                                if parsed.streams.is_empty() {
                                    status.set_text("Нет видеоссылок");
                                    return;
                                }
                                apply_streams(
                                    *parsed,
                                    &text,
                                    &quality,
                                    &updating_quality,
                                    &streams,
                                    &http_headers,
                                    &surface,
                                    &title,
                                    &pause,
                                );
                                *current.borrow_mut() =
                                    Some((rid, episode.source_id, episode.position));
                                if let Ok(client) = state.client() {
                                    let source_id = episode.source_id;
                                    let position = episode.position;
                                    runtime::spawn(async move {
                                        let _ = HistoryApi::new(&client)
                                            .add(rid, source_id, position)
                                            .await;
                                    });
                                }
                                status.set_text("");
                            }
                            Ok((_, Ok(Resolved::External { url }))) => {
                                if episode_gen.get() != current_gen {
                                    return;
                                }
                                let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
                                status.set_text("Открыто в браузере");
                            }
                            Ok((_, Err(message))) => {
                                if episode_gen.get() == current_gen {
                                    status.set_text(&message);
                                }
                            }
                            Err(_) => {}
                        }
                    }
                });
            }
        });

        prev_ep.connect_clicked({
            let episode_dropdown = episode_dropdown.clone();
            move |_| {
                let selected = episode_dropdown.selected();
                if selected > 0 && selected != gtk::INVALID_LIST_POSITION {
                    episode_dropdown.set_selected(selected - 1);
                }
            }
        });
        next_ep.connect_clicked({
            let episode_dropdown = episode_dropdown.clone();
            let episodes = episodes.clone();
            move |_| {
                let selected = episode_dropdown.selected();
                if selected != gtk::INVALID_LIST_POSITION
                    && (selected as usize) + 1 < episodes.borrow().len()
                {
                    episode_dropdown.set_selected(selected + 1);
                }
            }
        });

        // Контролы показываются при реальном движении мыши и скрываются через 2 с бездействия.
        let blank_cursor = Rc::new(blank_cursor());
        let hide_source: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let controls_visible = Rc::new(Cell::new(false));
        let last_pointer: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
        let last_hidden: Rc<Cell<Option<Instant>>> = Rc::new(Cell::new(None));
        let schedule_hide_slot: CloseSlot = Rc::new(RefCell::new(None));
        let schedule_hide: Rc<dyn Fn()> = Rc::new({
            let top_bar = top_bar.clone();
            let bottom_bar = bottom_bar.clone();
            let controls_visible = controls_visible.clone();
            let last_hidden = last_hidden.clone();
            let hide_source = hide_source.clone();
            let overlay = overlay.clone();
            let blank_cursor = blank_cursor.clone();
            let schedule_hide_slot = schedule_hide_slot.clone();
            move || {
                if let Some(source) = hide_source.borrow_mut().take() {
                    source.remove();
                }
                let top_bar = top_bar.clone();
                let bottom_bar = bottom_bar.clone();
                let controls_visible = controls_visible.clone();
                let last_hidden = last_hidden.clone();
                let hide_source_for_timeout = hide_source.clone();
                let overlay = overlay.clone();
                let blank_cursor = blank_cursor.clone();
                let schedule_hide_slot = schedule_hide_slot.clone();
                let source = glib::timeout_add_local_once(Duration::from_secs(2), move || {
                    hide_source_for_timeout.borrow_mut().take();
                    if has_open_popover(&top_bar) || has_open_popover(&bottom_bar) {
                        if let Some(reschedule) = schedule_hide_slot.borrow().as_ref() {
                            reschedule();
                        }
                        return;
                    }
                    controls_visible.set(false);
                    last_hidden.set(Some(Instant::now()));
                    show_controls(&top_bar, &bottom_bar, false);
                    if let Some(cursor) = blank_cursor.as_ref() {
                        overlay.set_cursor(Some(cursor));
                    }
                });
                *hide_source.borrow_mut() = Some(source);
            }
        });
        *schedule_hide_slot.borrow_mut() = Some(schedule_hide.clone());

        let reveal_on_pointer = {
            let top_bar = top_bar.clone();
            let bottom_bar = bottom_bar.clone();
            let controls_visible = controls_visible.clone();
            let last_pointer = last_pointer.clone();
            let schedule_hide = schedule_hide.clone();
            let overlay = overlay.clone();
            move |x: f64, y: f64| {
                // Игнорируем синтетические enter/motion в тех же координатах, которые GTK4 шлёт
                // после смены `can_target` / курсора или обновления виджетов оверлея.
                if let Some((lx, ly)) = last_pointer.get() {
                    if (x - lx).abs() < 2.0 && (y - ly).abs() < 2.0 {
                        return;
                    }
                }
                last_pointer.set(Some((x, y)));
                if !controls_visible.get() {
                    controls_visible.set(true);
                    overlay.set_cursor(None);
                    show_controls(&top_bar, &bottom_bar, true);
                }
                schedule_hide();
            }
        };

        let motion = gtk::EventControllerMotion::new();
        motion.set_propagation_phase(gtk::PropagationPhase::Capture);
        motion.connect_enter({
            let reveal = reveal_on_pointer.clone();
            let last_hidden = last_hidden.clone();
            let last_pointer = last_pointer.clone();
            move |_, x, y| {
                if let Some(at) = last_hidden.get() {
                    if at.elapsed() < Duration::from_millis(200) {
                        last_pointer.set(Some((x, y)));
                        return;
                    }
                }
                reveal(x, y);
            }
        });
        motion.connect_motion({
            let reveal = reveal_on_pointer;
            move |_, x, y| reveal(x, y)
        });
        motion.connect_leave({
            let top_bar = top_bar.clone();
            let bottom_bar = bottom_bar.clone();
            let controls_visible = controls_visible.clone();
            let last_pointer = last_pointer.clone();
            let hide_source = hide_source.clone();
            let schedule_hide = schedule_hide.clone();
            let overlay = overlay.clone();
            let blank_cursor = blank_cursor.clone();
            move |_| {
                if has_open_popover(&top_bar) || has_open_popover(&bottom_bar) {
                    schedule_hide();
                    return;
                }
                last_pointer.set(None);
                if let Some(source) = hide_source.borrow_mut().take() {
                    source.remove();
                }
                controls_visible.set(false);
                show_controls(&top_bar, &bottom_bar, false);
                if let Some(cursor) = blank_cursor.as_ref() {
                    overlay.set_cursor(Some(cursor));
                }
            }
        });
        overlay.add_controller(motion);

        pause.connect_clicked({
            let surface = surface.clone();
            let pause = pause.clone();
            move |_| {
                surface.toggle_pause();
                sync_pause_icon(&surface, &pause);
            }
        });
        back.connect_clicked({
            let surface = surface.clone();
            let seek = seek.clone();
            let time = time.clone();
            let last_seek = last_seek.clone();
            move |_| {
                if let Some((position, duration)) = surface.position() {
                    let target = (position - 10.0).max(0.0);
                    last_seek.set(Instant::now());
                    surface.seek(target);
                    seek.set_value(target);
                    time.set_text(&format!(
                        "{} / {}",
                        format_time(target),
                        format_time(duration)
                    ));
                }
            }
        });
        forward.connect_clicked({
            let surface = surface.clone();
            let seek = seek.clone();
            let time = time.clone();
            let last_seek = last_seek.clone();
            move |_| {
                if let Some((position, duration)) = surface.position() {
                    let target = (position + 10.0).min(duration);
                    last_seek.set(Instant::now());
                    surface.seek(target);
                    seek.set_value(target);
                    time.set_text(&format!(
                        "{} / {}",
                        format_time(target),
                        format_time(duration)
                    ));
                }
            }
        });
        mute.connect_clicked({
            let surface = surface.clone();
            let mute = mute.clone();
            move |_| {
                surface.toggle_mute();
                sync_mute_icon(&surface, &mute);
            }
        });
        volume.connect_value_changed({
            let surface = surface.clone();
            let updating_volume = updating_volume.clone();
            move |scale| {
                if updating_volume.get() {
                    return;
                }
                surface.set_volume(scale.value());
            }
        });
        // Режим «Картинка в картинке» (PiP): компактный оверлей + плавающее закреплённое окно.
        let is_pip = Rc::new(Cell::new(false));
        let pip_restore: Rc<RefCell<PipRestore>> = Rc::new(RefCell::new(PipRestore::default()));
        let set_pip_fn: PipFn = Rc::new({
            let is_pip = is_pip.clone();
            let pip_restore = pip_restore.clone();
            let overlay = overlay.clone();
            let top_bar = top_bar.clone();
            let bottom_bar = bottom_bar.clone();
            let prev_ep = prev_ep.clone();
            let back = back.clone();
            let forward = forward.clone();
            let next_ep = next_ep.clone();
            let volume = volume.clone();
            let mark = mark.clone();
            let time = time.clone();
            let pip = pip.clone();
            let fullscreen = fullscreen.clone();
            let close_pip = close_pip.clone();
            move |enable: bool, on_done: Option<Box<dyn FnOnce()>>| {
                if is_pip.get() == enable {
                    if let Some(cb) = on_done {
                        cb();
                    }
                    return;
                }
                is_pip.set(enable);

                top_bar.set_visible(!enable);
                prev_ep.set_visible(!enable);
                back.set_visible(!enable);
                forward.set_visible(!enable);
                next_ep.set_visible(!enable);
                volume.set_visible(!enable);
                mark.set_visible(!enable);
                time.set_visible(!enable);
                close_pip.set_visible(enable);

                if enable {
                    bottom_bar.remove_css_class("player-bottom-bar");
                    bottom_bar.add_css_class("player-bottom-bar-pip");
                    pip.add_css_class("player-osd-pill-active");
                    pip.set_tooltip_text(Some("Выйти из режима «Картинка в картинке» (P)"));
                } else {
                    bottom_bar.remove_css_class("player-bottom-bar-pip");
                    bottom_bar.add_css_class("player-bottom-bar");
                    pip.remove_css_class("player-osd-pill-active");
                    pip.set_tooltip_text(Some("Картинка в картинке (P)"));
                }

                let mut was_fullscreen = false;
                if let Some(window) = overlay.root().and_downcast::<gtk::Window>() {
                    if enable {
                        if window.is_fullscreen() {
                            was_fullscreen = true;
                            window.unfullscreen();
                            fullscreen.set_icon_name("view-fullscreen-symbolic");
                        }
                        let (w, h) = (window.width().max(800), window.height().max(540));
                        pip_restore.borrow_mut().prev_default_size = (w, h);
                        window.set_default_size(PIP_WIDTH, PIP_HEIGHT);
                    } else {
                        let (w, h) = pip_restore.borrow().prev_default_size;
                        if w > 0 && h > 0 {
                            window.set_default_size(w, h);
                        }
                    }
                }

                if enable {
                    let pip_restore = pip_restore.clone();
                    let is_pip_check = is_pip.clone();
                    let run_hypr = move || {
                        if !is_pip_check.get() {
                            return;
                        }
                        let (tx, rx) = async_channel::bounded(1);
                        std::thread::spawn(move || {
                            let _ = tx.send_blocking(hypr_enter_pip());
                        });
                        glib::spawn_future_local(async move {
                            if let Ok(Some(info)) = rx.recv().await {
                                if is_pip_check.get() {
                                    pip_restore.borrow_mut().hypr = Some(info);
                                } else {
                                    std::thread::spawn(move || hypr_exit_pip(info));
                                }
                            }
                            if let Some(cb) = on_done {
                                cb();
                            }
                        });
                    };
                    if was_fullscreen {
                        glib::timeout_add_local_once(Duration::from_millis(80), run_hypr);
                    } else {
                        run_hypr();
                    }
                } else if let Some(info) = pip_restore.borrow_mut().hypr.take() {
                    let (tx, rx) = async_channel::bounded(1);
                    std::thread::spawn(move || {
                        hypr_exit_pip(info);
                        let _ = tx.send_blocking(());
                    });
                    glib::spawn_future_local(async move {
                        let _ = rx.recv().await;
                        if let Some(cb) = on_done {
                            cb();
                        }
                    });
                } else if let Some(cb) = on_done {
                    cb();
                }
            }
        });

        pip.connect_clicked({
            let is_pip = is_pip.clone();
            let set_pip_fn = set_pip_fn.clone();
            move |_| set_pip_fn(!is_pip.get(), None)
        });

        fullscreen.connect_clicked({
            let overlay = overlay.clone();
            let fullscreen = fullscreen.clone();
            let is_pip = is_pip.clone();
            let set_pip_fn = set_pip_fn.clone();
            move |_| {
                if is_pip.get() {
                    let overlay = overlay.clone();
                    let fullscreen = fullscreen.clone();
                    set_pip_fn(
                        false,
                        Some(Box::new(move || {
                            toggle_fullscreen_window(&overlay, &fullscreen);
                        })),
                    );
                } else {
                    toggle_fullscreen_window(&overlay, &fullscreen);
                }
            }
        });
        let on_opened: CloseSlot = Rc::new(RefCell::new(None));
        let on_closed: CloseSlot = Rc::new(RefCell::new(None));

        let perform_close: Rc<dyn Fn()> = Rc::new({
            let overlay = overlay.clone();
            let surface = surface.clone();
            let fullscreen = fullscreen.clone();
            let seek = seek.clone();
            let time = time.clone();
            let top_bar = top_bar.clone();
            let bottom_bar = bottom_bar.clone();
            let controls_visible = controls_visible.clone();
            let is_open = is_open.clone();
            let is_pip = is_pip.clone();
            let set_pip_fn = set_pip_fn.clone();
            let episode_gen = episode_gen.clone();
            let last_pointer = last_pointer.clone();
            let hide_source = hide_source.clone();
            let on_closed = on_closed.clone();
            move || {
                episode_gen.set(episode_gen.get().wrapping_add(1));
                is_open.set(false);
                if is_pip.get() {
                    set_pip_fn(false, None);
                }
                if let Some(source) = hide_source.borrow_mut().take() {
                    source.remove();
                }
                controls_visible.set(false);
                last_pointer.set(None);
                show_controls(&top_bar, &bottom_bar, false);
                surface.stop();
                seek.set_value(0.0);
                time.set_text("00:00:00 / 00:00:00");
                overlay.set_cursor(None);
                if let Some(window) = overlay.root().and_downcast::<gtk::Window>() {
                    if window.is_fullscreen() {
                        window.unfullscreen();
                        fullscreen.set_icon_name("view-fullscreen-symbolic");
                    }
                }
                if let Some(cb) = on_closed.borrow().as_ref() {
                    cb();
                }
            }
        });
        close.connect_clicked({
            let perform_close = perform_close.clone();
            move |_| perform_close()
        });
        close_pip.connect_clicked({
            let perform_close = perform_close.clone();
            move |_| perform_close()
        });

        // Обновление прогресса раз в секунду, только пока плеер открыт и значения реально меняются.
        let last_paused: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
        let last_duration: Rc<Cell<f64>> = Rc::new(Cell::new(0.0));
        let last_time_text: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
        glib::timeout_add_seconds_local(1, {
            let is_open = is_open.clone();
            let surface = surface.clone();
            let seek = seek.clone();
            let time = time.clone();
            let pause = pause.clone();
            let last_seek = last_seek.clone();
            let last_paused = last_paused.clone();
            let last_duration = last_duration.clone();
            let last_time_text = last_time_text.clone();
            let dev_hud = dev_hud.clone();
            let dev_overlay = dev_overlay.clone();
            move || {
                if !is_open.get() {
                    return glib::ControlFlow::Continue;
                }
                if dev_overlay.get() {
                    dev_hud.set_text(&surface.dev_stats_text());
                }
                let paused = surface.is_paused();
                if paused != last_paused.get() {
                    last_paused.set(paused);
                    sync_pause_icon(&surface, &pause);
                }
                if let Some((position, duration)) = surface.position() {
                    if duration > 0.0 {
                        if (duration - last_duration.get()).abs() > 0.25 {
                            last_duration.set(duration);
                            seek.set_range(0.0, duration);
                        }
                        if last_seek.get().elapsed() > Duration::from_millis(1200)
                            && (seek.value() - position).abs() > 0.25
                        {
                            seek.set_value(position);
                        }
                    }
                    let text = format!("{} / {}", format_time(position), format_time(duration));
                    if *last_time_text.borrow() != text {
                        time.set_text(&text);
                        *last_time_text.borrow_mut() = text;
                    }
                }
                glib::ControlFlow::Continue
            }
        });

        mark.connect_clicked({
            let state = state.clone();
            let current = current.clone();
            let status = status.clone();
            move |_| {
                let Some((release_id, source_id, position)) = *current.borrow() else {
                    status.set_text("Нет активного эпизода");
                    return;
                };
                let client = state.client();
                let (sender, receiver) = async_channel::bounded(1);
                runtime::spawn(async move {
                    let result = match client {
                        Ok(client) => {
                            let watch = EpisodeApi::new(&client)
                                .watch(release_id, source_id, position)
                                .await;
                            let history = HistoryApi::new(&client)
                                .add(release_id, source_id, position)
                                .await;
                            watch
                                .map(|_| ())
                                .and(history.map(|_| ()))
                                .map_err(|error| error.to_string())
                        }
                        Err(error) => Err(error.to_string()),
                    };
                    let _ = sender.send(result).await;
                });
                glib::spawn_future_local({
                    let status = status.clone();
                    async move {
                        match receiver.recv().await {
                            Ok(Ok(())) => status.set_text("Отмечено просмотренным"),
                            Ok(Err(message)) => status.set_text(&message),
                            Err(_) => {}
                        }
                    }
                });
            }
        });

        Self {
            root: overlay,
            surface,
            state: state.clone(),
            current,
            streams,
            http_headers,
            updating_quality,
            quality,
            updating_upscale,
            upscale_dropdown,
            episodes,
            release_id,
            updating_episodes,
            episode_gen,
            episode_dropdown,
            prev_ep,
            next_ep,
            pause,
            fullscreen,
            mute,
            volume,
            updating_volume,
            seek,
            time,
            last_seek,
            title,
            status,
            dev_hud,
            dev_overlay,
            top_bar,
            bottom_bar,
            controls_visible,
            is_open,
            is_pip,
            set_pip_fn,
            perform_close,
            last_pointer,
            schedule_hide,
            on_opened,
            on_closed,
        }
    }

    pub fn set_on_opened(&self, callback: Rc<dyn Fn()>) {
        *self.on_opened.borrow_mut() = Some(callback);
    }

    pub fn set_on_closed(&self, callback: Rc<dyn Fn()>) {
        *self.on_closed.borrow_mut() = Some(callback);
    }

    /// Синхронизирует иконку фуллскрина при внешнем переключении (например, `Super+F` в Hyprland).
    pub fn sync_fullscreen_icon(&self, is_fullscreen: bool) {
        self.fullscreen.set_icon_name(if is_fullscreen {
            "view-restore-symbolic"
        } else {
            "view-fullscreen-symbolic"
        });
    }

    /// Включает/выключает HUD статистики GPU и libmpv поверх видео.
    pub fn set_dev_overlay(&self, enabled: bool) {
        self.dev_overlay.set(enabled);
        self.dev_hud.set_visible(enabled);
        if enabled {
            self.dev_hud.set_text(&self.surface.dev_stats_text());
        }
    }

    /// Обновляет режим апскейлинга (например, из вкладки «Настройки») в реальном времени.
    pub fn set_upscale(&self, mode: UpscaleMode) {
        self.updating_upscale.set(true);
        self.upscale_dropdown.set_selected(mode.as_index());
        self.updating_upscale.set(false);
        if let Err(error) = self.surface.set_upscale(mode) {
            self.status.set_text(&error);
        }
    }

    /// Обновляет удаление бандинга (`deband`) в реальном времени.
    pub fn set_deband(&self, enabled: bool) {
        self.surface.set_deband(enabled);
    }

    pub fn is_visible(&self) -> bool {
        self.is_open.get()
    }

    pub fn set_status(&self, text: &str) {
        self.status.set_text(text);
    }

    pub fn show(&self, title: &str) {
        self.title.set_text(title);
        self.status.set_text("");
        if self.dev_overlay.get() {
            self.dev_hud.set_visible(true);
            self.dev_hud.set_text(&self.surface.dev_stats_text());
        }
        self.is_open.set(true);
        self.last_pointer.set(None);
        self.controls_visible.set(true);
        self.root.set_cursor(None);
        show_controls(&self.top_bar, &self.bottom_bar, true);
        (self.schedule_hide)();
        if let Some(cb) = self.on_opened.borrow().as_ref() {
            cb();
        }
        self.root.grab_focus();
    }

    pub fn close(&self) {
        (self.perform_close)();
    }

    fn seek_to(&self, target: f64, duration: f64) {
        self.last_seek.set(Instant::now());
        self.surface.seek(target);
        self.seek.set_value(target);
        self.time.set_text(&format!(
            "{} / {}",
            format_time(target),
            format_time(duration)
        ));
    }

    /// Горячие клавиши активного плеера (работают и при русской раскладке).
    pub fn handle_key(&self, key: gtk::gdk::Key) -> bool {
        if !self.is_visible() {
            return false;
        }
        match key {
            gtk::gdk::Key::space => {
                self.surface.toggle_pause();
                sync_pause_icon(&self.surface, &self.pause);
                true
            }
            gtk::gdk::Key::Left => {
                if let Some((position, duration)) = self.surface.position() {
                    self.seek_to((position - 10.0).max(0.0), duration);
                }
                true
            }
            gtk::gdk::Key::Right => {
                if let Some((position, duration)) = self.surface.position() {
                    self.seek_to((position + 10.0).min(duration), duration);
                }
                true
            }
            gtk::gdk::Key::Up => {
                self.adjust_volume(5.0);
                true
            }
            gtk::gdk::Key::Down => {
                self.adjust_volume(-5.0);
                true
            }
            gtk::gdk::Key::Escape => {
                if self.is_pip.get() {
                    (self.set_pip_fn)(false, None);
                    return true;
                }
                if let Some(window) = self.root.root().and_downcast::<gtk::Window>() {
                    if window.is_fullscreen() {
                        window.unfullscreen();
                        self.fullscreen.set_icon_name("view-fullscreen-symbolic");
                        return true;
                    }
                }
                self.close();
                true
            }
            other => match other.to_unicode() {
                Some('k' | 'K' | 'л' | 'Л') => {
                    self.surface.toggle_pause();
                    sync_pause_icon(&self.surface, &self.pause);
                    true
                }
                Some('f' | 'F' | 'а' | 'А') => {
                    self.fullscreen.emit_clicked();
                    true
                }
                Some('p' | 'P' | 'з' | 'З') => {
                    (self.set_pip_fn)(!self.is_pip.get(), None);
                    true
                }
                Some('m' | 'M' | 'ь' | 'Ь') => {
                    self.surface.toggle_mute();
                    sync_mute_icon(&self.surface, &self.mute);
                    true
                }
                Some('i' | 'I' | 'ш' | 'Ш') => {
                    let next = !self.dev_overlay.get();
                    self.state.set_dev_overlay(next);
                    config::save_dev_overlay(next);
                    self.set_dev_overlay(next);
                    true
                }
                _ => false,
            },
        }
    }

    fn adjust_volume(&self, delta: f64) {
        let current = self.surface.volume().unwrap_or_else(|| self.volume.value());
        let next = (current + delta).clamp(0.0, 100.0);
        self.surface.set_volume(next);
        self.updating_volume.set(true);
        self.volume.set_value(next);
        self.updating_volume.set(false);
    }

    /// Список серий для выбора внутри плеера.
    pub fn set_playlist(&self, release_id: i64, list: Vec<Episode>, index: usize) {
        self.episode_gen.set(self.episode_gen.get().wrapping_add(1));
        self.release_id.set(release_id);
        let names: Vec<String> = list
            .iter()
            .map(|episode| {
                let name = episode.name.trim();
                // Не дублируем номер, если он уже есть в названии («2 серия»).
                if name.starts_with(&episode.position.to_string()) {
                    name.to_owned()
                } else {
                    format!("{}. {name}", episode.position)
                }
            })
            .collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let selected = index.min(list.len().saturating_sub(1)) as u32;
        self.updating_episodes.set(true);
        self.episode_dropdown
            .set_model(Some(&gtk::StringList::new(&refs)));
        self.episode_dropdown.set_sensitive(!names.is_empty());
        self.episode_dropdown.set_selected(selected);
        self.updating_episodes.set(false);
        sync_nav_buttons(&list, selected, &self.prev_ep, &self.next_ep);
        *self.episodes.borrow_mut() = list;
    }

    /// Запускает поток и заполняет выбор качества.
    pub fn play(&self, parsed: ParsedVideo, title: &str, episode: EpisodeRef) {
        self.episode_gen.set(self.episode_gen.get().wrapping_add(1));
        self.show(title);
        *self.current.borrow_mut() = episode;
        if let Some((release_id, source_id, position)) = episode {
            let client = self.state.client();
            runtime::spawn(async move {
                if let Ok(client) = client {
                    let _ = HistoryApi::new(&client)
                        .add(release_id, source_id, position)
                        .await;
                }
            });
        }
        apply_streams(
            parsed,
            title,
            &self.quality,
            &self.updating_quality,
            &self.streams,
            &self.http_headers,
            &self.surface,
            &self.title,
            &self.pause,
        );
    }

    /// Отладочная информация о видео (демо-режим).
    pub fn debug_properties(&self) -> String {
        self.surface.debug_properties()
    }
}
