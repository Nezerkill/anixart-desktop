use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use anixart_api::endpoints::{EpisodeApi, HistoryApi};
use anixart_api::models::Episode;
use anixart_parsers::Stream;
use libadwaita as adw;

use crate::mpv::MpvSurface;
use crate::runtime;
use crate::state::AppState;
use crate::ui::episodes::{resolve, EpisodeRef, Resolved};

fn format_time(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    format!(
        "{:02}:{:02}:{:02}",
        total / 3600,
        (total % 3600) / 60,
        total % 60
    )
}

/// Прозрачный курсор 1×1 — чтобы спрятать указатель вместе с контролами.
fn blank_cursor() -> Option<gtk::gdk::Cursor> {
    let bytes = glib::Bytes::from_static(&[0, 0, 0, 0]);
    let texture = gtk::gdk::MemoryTexture::new(1, 1, gtk::gdk::MemoryFormat::R8g8b8a8, &bytes, 4);
    Some(gtk::gdk::Cursor::from_texture(&texture, 0, 0, None))
}

/// Показ/скрытие панели без unmap: popup выпадающих списков не должен уничтожаться.
fn show_controls(controls: &gtk::Box, visible: bool) {
    controls.set_opacity(if visible { 1.0 } else { 0.0 });
    controls.set_can_target(visible);
}

fn quality_rank(quality: &str) -> u32 {
    quality
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}

/// Показывает потоки в плеере и в выборе качества.
fn apply_streams(
    new_streams: Vec<Stream>,
    title_text: &str,
    quality: &gtk::DropDown,
    updating_quality: &Rc<Cell<bool>>,
    streams_store: &Rc<RefCell<Vec<Stream>>>,
    surface: &MpvSurface,
    title: &gtk::Label,
) {
    title.set_text(title_text);
    let best = new_streams
        .iter()
        .enumerate()
        .max_by_key(|(_, stream)| quality_rank(&stream.quality))
        .map(|(index, _)| index)
        .unwrap_or(0);
    let names: Vec<String> = new_streams
        .iter()
        .map(|stream| stream.quality.clone())
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();

    updating_quality.set(true);
    quality.set_model(Some(&gtk::StringList::new(&refs)));
    quality.set_sensitive(!names.is_empty());
    quality.set_selected(best as u32);
    updating_quality.set(false);

    *streams_store.borrow_mut() = new_streams;
    if let Some(stream) = streams_store.borrow().get(best) {
        surface.play(&stream.url);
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
    updating_quality: Rc<Cell<bool>>,
    quality: gtk::DropDown,
    episodes: Rc<RefCell<Vec<Episode>>>,
    release_id: Rc<Cell<i64>>,
    updating_episodes: Rc<Cell<bool>>,
    episode_dropdown: gtk::DropDown,
    title: gtk::Label,
    status: gtk::Label,
}

impl PlayerPage {
    pub fn new(state: &AppState) -> Self {
        let surface = MpvSurface::new();
        let current: Rc<RefCell<EpisodeRef>> = Rc::new(RefCell::new(None));
        let streams: Rc<RefCell<Vec<Stream>>> = Rc::new(RefCell::new(Vec::new()));
        let updating_quality = Rc::new(Cell::new(false));
        let episodes: Rc<RefCell<Vec<Episode>>> = Rc::new(RefCell::new(Vec::new()));
        let release_id = Rc::new(Cell::new(0i64));
        let updating_episodes = Rc::new(Cell::new(false));

        let title = gtk::Label::new(Some("Ничего не воспроизводится"));
        title.add_css_class("title-3");
        title.set_xalign(0.0);
        title.set_wrap(true);
        title.set_hexpand(true);

        // Выбор серии прямо в плеере.
        let episode_dropdown = gtk::DropDown::from_strings(&["Серия"]);
        episode_dropdown.set_sensitive(false);

        // Качество.
        let quality = gtk::DropDown::from_strings(&["Качество"]);
        quality.set_sensitive(false);
        quality.connect_selected_notify({
            let surface = surface.clone();
            let streams = streams.clone();
            let updating = updating_quality.clone();
            move |dropdown| {
                if updating.get() {
                    return;
                }
                if let Some(stream) = streams.borrow().get(dropdown.selected() as usize) {
                    surface.play(&stream.url);
                }
            }
        });

        // Перемотка.
        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
        seek.set_hexpand(true);
        seek.set_draw_value(false);
        let time = gtk::Label::new(Some("00:00:00 / 00:00:00"));
        time.add_css_class("caption");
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

        let pause = gtk::Button::builder()
            .icon_name("media-playback-pause-symbolic")
            .tooltip_text("Пауза")
            .build();
        let back = gtk::Button::with_label("−10 с");
        let forward = gtk::Button::with_label("+10 с");
        let fullscreen = gtk::Button::builder()
            .icon_name("view-fullscreen-symbolic")
            .tooltip_text("Во весь экран")
            .build();
        let close = gtk::Button::with_label("Закрыть");
        let mark = gtk::Button::with_label("Отметить просмотренным");
        mark.add_css_class("pill");

        let status = gtk::Label::new(None);
        status.set_wrap(true);
        status.set_xalign(0.0);
        status.add_css_class("error");

        let top_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        top_row.append(&title);
        top_row.append(&episode_dropdown);
        top_row.append(&quality);
        top_row.append(&fullscreen);
        top_row.append(&close);

        let seek_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        seek_row.append(&seek);
        seek_row.append(&time);

        let bottom_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        bottom_row.append(&pause);
        bottom_row.append(&back);
        bottom_row.append(&forward);
        bottom_row.append(&mark);

        // Панель управления: прозрачный градиент вместо непрозрачной полосы.
        if let Some(display) = gtk::gdk::Display::default() {
            let provider = gtk::CssProvider::new();
            provider.load_from_string(
                ".player-controls { \
                    background: linear-gradient(to top, rgba(0,0,0,0.85), rgba(0,0,0,0)); \
                    padding-top: 72px; \
                } \
                popover.background, popover > contents, popover > arrow { \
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
        let controls = gtk::Box::new(gtk::Orientation::Vertical, 8);
        controls.add_css_class("player-controls");
        controls.set_valign(gtk::Align::End);
        controls.append(&top_row);
        controls.append(&seek_row);
        controls.append(&bottom_row);
        controls.append(&status);
        controls.set_opacity(0.0);
        controls.set_can_target(false);

        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&surface.root));
        overlay.add_overlay(&controls);
        overlay.set_visible(false);

        // Выбор серии.
        episode_dropdown.connect_selected_notify({
            let state = state.clone();
            let episodes = episodes.clone();
            let release_id = release_id.clone();
            let updating_episodes = updating_episodes.clone();
            let surface = surface.clone();
            let quality = quality.clone();
            let updating_quality = updating_quality.clone();
            let streams = streams.clone();
            let title = title.clone();
            let status = status.clone();
            let current = current.clone();
            move |dropdown| {
                if updating_episodes.get() {
                    return;
                }
                let index = dropdown.selected() as usize;
                let Some(episode) = episodes.borrow().get(index).cloned() else {
                    return;
                };
                let rid = release_id.get();
                status.set_text("Загрузка серии…");
                let client = state.client();
                let episode_for_resolve = episode.clone();
                let (sender, receiver) = async_channel::bounded(1);
                runtime::spawn(async move {
                    let result = match client {
                        Ok(client) => resolve(&client, rid, &episode_for_resolve).await,
                        Err(error) => Err(error.to_string()),
                    };
                    let _ = sender.send((episode, result)).await;
                });
                glib::spawn_future_local({
                    let surface = surface.clone();
                    let quality = quality.clone();
                    let updating_quality = updating_quality.clone();
                    let streams = streams.clone();
                    let title = title.clone();
                    let status = status.clone();
                    let current = current.clone();
                    async move {
                        match receiver.recv().await {
                            Ok((
                                episode,
                                Ok(Resolved::Video {
                                    parsed,
                                    title: text,
                                }),
                            )) => {
                                apply_streams(
                                    parsed.streams,
                                    &text,
                                    &quality,
                                    &updating_quality,
                                    &streams,
                                    &surface,
                                    &title,
                                );
                                *current.borrow_mut() =
                                    Some((rid, episode.source_id, episode.position));
                                status.set_text("");
                            }
                            Ok((_, Ok(Resolved::External { url }))) => {
                                let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
                                status.set_text("Открыто в браузере");
                            }
                            Ok((_, Err(message))) => status.set_text(&message),
                            Err(_) => {}
                        }
                    }
                });
            }
        });

        // Контролы показываются при наведении и скрываются через 2 с бездействия.
        let blank_cursor = Rc::new(blank_cursor());
        let hide_source: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let schedule_hide = {
            let controls = controls.clone();
            let hide_source = hide_source.clone();
            let overlay = overlay.clone();
            let blank_cursor = blank_cursor.clone();
            move || {
                if let Some(source) = hide_source.borrow_mut().take() {
                    source.remove();
                }
                let controls = controls.clone();
                let hide_source_for_timeout = hide_source.clone();
                let overlay = overlay.clone();
                let blank_cursor = blank_cursor.clone();
                let source = glib::timeout_add_local_once(Duration::from_secs(2), move || {
                    show_controls(&controls, false);
                    if let Some(cursor) = blank_cursor.as_ref() {
                        overlay.set_cursor(Some(cursor));
                    }
                    hide_source_for_timeout.borrow_mut().take();
                });
                *hide_source.borrow_mut() = Some(source);
            }
        };
        let motion = gtk::EventControllerMotion::new();
        motion.connect_enter({
            let controls = controls.clone();
            let schedule_hide = schedule_hide.clone();
            let overlay = overlay.clone();
            move |_, _, _| {
                overlay.set_cursor(None);
                show_controls(&controls, true);
                schedule_hide();
            }
        });
        motion.connect_motion({
            let controls = controls.clone();
            let schedule_hide = schedule_hide.clone();
            let overlay = overlay.clone();
            move |_, _, _| {
                overlay.set_cursor(None);
                show_controls(&controls, true);
                schedule_hide();
            }
        });
        motion.connect_leave({
            let controls = controls.clone();
            let hide_source = hide_source.clone();
            let overlay = overlay.clone();
            let blank_cursor = blank_cursor.clone();
            move |_| {
                if let Some(source) = hide_source.borrow_mut().take() {
                    source.remove();
                }
                show_controls(&controls, false);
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
                let paused = surface.is_paused().unwrap_or(false);
                pause.set_icon_name(if paused {
                    "media-playback-start-symbolic"
                } else {
                    "media-playback-pause-symbolic"
                });
            }
        });
        back.connect_clicked({
            let surface = surface.clone();
            move |_| {
                if let Some((position, _)) = surface.position() {
                    surface.seek((position - 10.0).max(0.0));
                }
            }
        });
        forward.connect_clicked({
            let surface = surface.clone();
            move |_| {
                if let Some((position, duration)) = surface.position() {
                    surface.seek((position + 10.0).min(duration));
                }
            }
        });
        fullscreen.connect_clicked({
            let overlay = overlay.clone();
            let fullscreen = fullscreen.clone();
            move |_| {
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
        });
        close.connect_clicked({
            let overlay = overlay.clone();
            let surface = surface.clone();
            move |_| {
                surface.stop();
                overlay.set_visible(false);
                if let Some(window) = overlay.root().and_downcast::<gtk::Window>() {
                    if window.is_fullscreen() {
                        window.unfullscreen();
                    }
                }
            }
        });

        // Обновление прогресса раз в секунду.
        glib::timeout_add_seconds_local(1, {
            let surface = surface.clone();
            let seek = seek.clone();
            let time = time.clone();
            let last_seek = last_seek.clone();
            move || {
                if let Some((position, duration)) = surface.position() {
                    if duration > 0.0 {
                        seek.set_range(0.0, duration);
                        if last_seek.get().elapsed() > Duration::from_millis(1200) {
                            seek.set_value(position);
                        }
                    }
                    time.set_text(&format!(
                        "{} / {}",
                        format_time(position),
                        format_time(duration)
                    ));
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
            updating_quality,
            quality,
            episodes,
            release_id,
            updating_episodes,
            episode_dropdown,
            title,
            status,
        }
    }

    pub fn set_status(&self, text: &str) {
        self.status.set_text(text);
    }

    pub fn show(&self, title: &str) {
        self.title.set_text(title);
        self.status.set_text("");
        self.root.set_visible(true);
    }

    /// Список серий для выбора внутри плеера.
    pub fn set_playlist(&self, release_id: i64, list: Vec<Episode>, index: usize) {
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
        self.updating_episodes.set(true);
        self.episode_dropdown
            .set_model(Some(&gtk::StringList::new(&refs)));
        self.episode_dropdown.set_sensitive(!names.is_empty());
        self.episode_dropdown
            .set_selected(index.min(list.len().saturating_sub(1)) as u32);
        self.updating_episodes.set(false);
        *self.episodes.borrow_mut() = list;
    }

    /// Запускает поток и заполняет выбор качества.
    pub fn play(&self, streams: Vec<Stream>, title: &str, episode: EpisodeRef) {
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
            streams,
            title,
            &self.quality,
            &self.updating_quality,
            &self.streams,
            &self.surface,
            &self.title,
        );
    }

    /// Отладочная информация о видео (демо-режим).
    pub fn debug_properties(&self) -> String {
        self.surface.debug_properties()
    }
}
