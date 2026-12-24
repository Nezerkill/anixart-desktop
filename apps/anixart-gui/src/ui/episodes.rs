use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::EpisodeApi;
use anixart_api::models::{Episode, Source, Type};
use libadwaita as adw;

use crate::downloads::{DownloadRequest, DownloadStatus, EpisodeKey};
use crate::ui::style;
use crate::{runtime, state::AppState};

/// Данные эпизода для отметки просмотра: (release_id, source_id, position).
pub type EpisodeRef = Option<(i64, i64, i32)>;
/// Запуск воспроизведения: (потоки и заголовки, заголовок, эпизод).
pub type PlayCallback = Rc<dyn Fn(anixart_parsers::ParsedVideo, &str, EpisodeRef)>;
/// Запуск локального скачанного видеофайла: (путь, заголовок, эпизод).
pub type PlayLocalCallback = Rc<dyn Fn(PathBuf, &str, EpisodeRef)>;

/// Куда сообщать о ходе разрешения ссылки.
#[derive(Clone)]
pub struct PlaySink {
    /// Открыть страницу плеера, показать заголовок и вернуть уникальный токен сессии открытия.
    pub open: Rc<dyn Fn(&str) -> u64>,
    /// Запустить сетевое воспроизведение.
    pub play: PlayCallback,
    /// Запустить локальный скачанный файл.
    pub play_local: PlayLocalCallback,
    /// Показать ошибку на странице плеера.
    pub fail: Rc<dyn Fn(&str)>,
    /// Передать плееру список серий: (release_id, серии, выбранный индекс).
    pub playlist: Rc<dyn Fn(i64, Vec<Episode>, usize)>,
    /// Очистить плейлист плеера (например, при запуске отдельной офлайн-серии из «Загрузок»).
    pub clear_playlist: Rc<dyn Fn()>,
    /// Закрыть плеер (например, если видео открыто во внешнем браузере).
    pub close: Rc<dyn Fn()>,
    /// Открыт ли сейчас плеер с тем же токеном открытия (защита от запоздалых async-ответов).
    pub is_token_current: Rc<dyn Fn(u64) -> bool>,
}

type DownloadButtons = Rc<RefCell<Vec<(EpisodeKey, gtk::Button)>>>;

struct EpisodesCtx {
    release_id: i64,
    release_title: Rc<RefCell<String>>,
    selected_type_name: Rc<RefCell<String>>,
    selected_source_name: Rc<RefCell<String>>,
    current_episodes: Rc<RefCell<Vec<Episode>>>,
    dl_buttons: DownloadButtons,
    download_all_btn: gtk::Button,
}

fn format_episode_title(episode: &Episode) -> String {
    let name = episode.name.trim();
    if name.is_empty() {
        format!("Серия {}", episode.position)
    } else if name.starts_with(&episode.position.to_string()) {
        name.to_owned()
    } else {
        format!("{}. {name}", episode.position)
    }
}

fn sync_dl_button(btn: &gtk::Button, status: Option<&DownloadStatus>) {
    btn.remove_css_class("episode-dl-done");
    match status {
        Some(DownloadStatus::Completed { .. }) => {
            btn.set_icon_name("emblem-ok-symbolic");
            btn.add_css_class("episode-dl-done");
            btn.set_tooltip_text(Some(
                "Серия скачана (клик откроет папку; запуск серии играет офлайн)",
            ));
            btn.set_sensitive(true);
        }
        Some(DownloadStatus::Queued) => {
            btn.set_icon_name("content-loading-symbolic");
            btn.set_tooltip_text(Some("В очереди на скачивание…"));
            btn.set_sensitive(false);
        }
        Some(DownloadStatus::Resolving) => {
            btn.set_icon_name("content-loading-symbolic");
            btn.set_tooltip_text(Some("Получение видеоссылки…"));
            btn.set_sensitive(false);
        }
        Some(DownloadStatus::Downloading { progress, .. }) => {
            btn.set_icon_name("content-loading-symbolic");
            let tip = match progress {
                Some(p) => format!("Скачивание: {}%…", (p * 100.0).round() as i32),
                None => "Скачивание…".to_owned(),
            };
            btn.set_tooltip_text(Some(&tip));
            btn.set_sensitive(false);
        }
        Some(DownloadStatus::Failed { message }) => {
            btn.set_icon_name("dialog-warning-symbolic");
            btn.set_tooltip_text(Some(&format!(
                "Ошибка: {message} — нажмите, чтобы повторить"
            )));
            btn.set_sensitive(true);
        }
        _ => {
            btn.set_icon_name("folder-download-symbolic");
            btn.set_tooltip_text(Some("Скачать серию"));
            btn.set_sensitive(true);
        }
    }
}

/// Секция эпизодов для страницы релиза: компактная шапка (озвучка + источник + скачать все) и сетка плиток серий.
pub fn section(
    state: &AppState,
    release_id: i64,
    release_title: Rc<RefCell<String>>,
    sink: PlaySink,
) -> gtk::Widget {
    let type_dropdown = gtk::DropDown::from_strings(&["Загрузка…"]);
    type_dropdown.set_sensitive(false);
    type_dropdown.set_tooltip_text(Some("Озвучка / перевод"));
    let source_dropdown = gtk::DropDown::from_strings(&["Источник"]);
    source_dropdown.set_sensitive(false);
    source_dropdown.set_tooltip_text(Some("Видеохостинг"));

    let download_all_btn = gtk::Button::builder()
        .icon_name("folder-download-symbolic")
        .tooltip_text("Скачать все серии текущей озвучки")
        .sensitive(false)
        .build();
    download_all_btn.add_css_class("flat");

    let grid = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(2)
        .max_children_per_line(5)
        .row_spacing(8)
        .column_spacing(8)
        .homogeneous(true)
        .build();

    let status = gtk::Label::new(None);
    status.add_css_class("dim-label");
    status.set_wrap(true);
    status.set_xalign(0.0);

    let title = gtk::Label::new(Some("Эпизоды"));
    title.add_css_class("title-3");
    title.set_xalign(0.0);
    title.set_hexpand(true);

    let controls_wrap = adw::WrapBox::builder()
        .child_spacing(8)
        .line_spacing(6)
        .build();
    controls_wrap.append(&type_dropdown);
    controls_wrap.append(&source_dropdown);
    controls_wrap.append(&download_all_btn);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.append(&title);
    header.append(&controls_wrap);

    let container = gtk::Box::new(gtk::Orientation::Vertical, 12);
    container.add_css_class("card");
    container.add_css_class("profile-card");
    container.append(&header);
    container.append(&grid);
    container.append(&status);

    let types = Rc::new(RefCell::new(Vec::<Type>::new()));
    let sources = Rc::new(RefCell::new(Vec::<Source>::new()));
    let selected_type = Rc::new(Cell::new(0i64));
    let sources_gen = Rc::new(Cell::new(0u64));
    let episodes_gen = Rc::new(Cell::new(0u64));
    let updating_types = Rc::new(Cell::new(false));
    let updating_sources = Rc::new(Cell::new(false));

    let ctx = Rc::new(EpisodesCtx {
        release_id,
        release_title,
        selected_type_name: Rc::new(RefCell::new(String::new())),
        selected_source_name: Rc::new(RefCell::new(String::new())),
        current_episodes: Rc::new(RefCell::new(Vec::new())),
        dl_buttons: Rc::new(RefCell::new(Vec::new())),
        download_all_btn: download_all_btn.clone(),
    });

    // Подписка на обновления менеджера загрузок для живых иконок на плитках (без stat() на каждый тик).
    let sub_token = state.downloads().subscribe(Rc::new({
        let state = state.clone();
        let dl_buttons = ctx.dl_buttons.clone();
        move || {
            let downloads = state.downloads();
            for (key, btn) in dl_buttons.borrow().iter() {
                let st = downloads.status_for(*key);
                sync_dl_button(btn, st.as_ref());
            }
        }
    }));
    container.connect_destroy({
        let downloads = state.downloads();
        move |_| downloads.unsubscribe(sub_token)
    });

    download_all_btn.connect_clicked({
        let state = state.clone();
        let ctx = ctx.clone();
        let status = status.clone();
        move |btn| {
            let Ok(client) = state.client() else {
                status.set_text("Не удалось создать клиент API");
                return;
            };
            let episodes = ctx.current_episodes.borrow().clone();
            if episodes.is_empty() {
                return;
            }
            let downloads = state.downloads();
            let pending: Vec<Episode> = episodes
                .into_iter()
                .filter(|episode| {
                    let key = EpisodeKey {
                        release_id: ctx.release_id,
                        source_id: episode.source_id,
                        position: episode.position,
                    };
                    match downloads.status_for(key) {
                        Some(st) if st.is_active() => false,
                        Some(DownloadStatus::Completed { path, .. }) if path.is_file() => false,
                        _ => true,
                    }
                })
                .collect();

            if pending.is_empty() {
                status.set_text("Все серии уже скачаны или находятся в очереди");
                return;
            }

            let enqueue_all = {
                let state = state.clone();
                let ctx = ctx.clone();
                let status = status.clone();
                let pending = pending.clone();
                move || {
                    let release_title = ctx.release_title.borrow().clone();
                    let voice_name = ctx.selected_type_name.borrow().clone();
                    let source_name = ctx.selected_source_name.borrow().clone();
                    let download_dir = state.download_dir();
                    let quality = state.download_quality();
                    let downloads = state.downloads();
                    let count = pending.len();
                    for episode in &pending {
                        downloads.enqueue(
                            client.clone(),
                            DownloadRequest {
                                release_id: ctx.release_id,
                                release_title: release_title.clone(),
                                voice_name: voice_name.clone(),
                                source_name: source_name.clone(),
                                episode: episode.clone(),
                                quality,
                                download_dir: download_dir.clone(),
                            },
                        );
                    }
                    status.set_text(&format!("Добавлено в очередь загрузок: {count}"));
                }
            };

            if pending.len() > 1 {
                style::confirm_destructive(
                    btn,
                    "Скачать все серии?",
                    &format!(
                        "В очередь загрузок будет добавлено серий: {} ({}, {}).",
                        pending.len(),
                        ctx.selected_type_name.borrow(),
                        state.download_quality().label(),
                    ),
                    "Скачать",
                    false,
                    enqueue_all,
                );
            } else {
                enqueue_all();
            }
        }
    });

    type_dropdown.connect_selected_notify({
        let types = types.clone();
        let sources = sources.clone();
        let selected_type = selected_type.clone();
        let sources_gen = sources_gen.clone();
        let episodes_gen = episodes_gen.clone();
        let updating_types = updating_types.clone();
        let updating_sources = updating_sources.clone();
        let state = state.clone();
        let source_dropdown = source_dropdown.clone();
        let grid = grid.clone();
        let status = status.clone();
        let ctx = ctx.clone();
        move |dropdown| {
            if updating_types.get() {
                return;
            }
            let index = dropdown.selected() as usize;
            let Some(entry) = types.borrow().get(index).cloned() else {
                return;
            };
            selected_type.set(entry.id);
            *ctx.selected_type_name.borrow_mut() = entry.name.clone();
            // Сразу инвалидируем устаревшие запросы серий и очищаем старую сетку.
            episodes_gen.set(episodes_gen.get().wrapping_add(1));
            while let Some(child) = grid.first_child() {
                grid.remove(&child);
            }
            ctx.download_all_btn.set_sensitive(false);
            ctx.current_episodes.borrow_mut().clear();
            ctx.dl_buttons.borrow_mut().clear();
            let current_gen = sources_gen.get().wrapping_add(1);
            sources_gen.set(current_gen);
            load_sources(
                &state,
                release_id,
                entry.id,
                sources.clone(),
                source_dropdown.clone(),
                updating_sources.clone(),
                grid.clone(),
                status.clone(),
                sources_gen.clone(),
                current_gen,
            );
        }
    });

    source_dropdown.connect_selected_notify({
        let sources = sources.clone();
        let selected_type = selected_type.clone();
        let episodes_gen = episodes_gen.clone();
        let updating_sources = updating_sources.clone();
        let state = state.clone();
        let grid = grid.clone();
        let status = status.clone();
        let ctx = ctx.clone();
        move |dropdown| {
            if updating_sources.get() {
                return;
            }
            let Some(source) = sources.borrow().get(dropdown.selected() as usize).cloned() else {
                return;
            };
            *ctx.selected_source_name.borrow_mut() = source.name.clone();
            let current_gen = episodes_gen.get().wrapping_add(1);
            episodes_gen.set(current_gen);
            load_episodes(
                &state,
                ctx.clone(),
                selected_type.get(),
                source.id,
                grid.clone(),
                status.clone(),
                sink.clone(),
                episodes_gen.clone(),
                current_gen,
            );
        }
    });

    load_types(state, release_id, types, type_dropdown, updating_types, status);
    container.upcast()
}

fn load_types(
    state: &AppState,
    release_id: i64,
    types: Rc<RefCell<Vec<Type>>>,
    dropdown: gtk::DropDown,
    updating: Rc<Cell<bool>>,
    status: gtk::Label,
) {
    let client = state.client();
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let result = match client {
            Ok(client) => EpisodeApi::new(&client)
                .types(release_id)
                .await
                .map(|response| response.types)
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    glib::spawn_future_local(async move {
        match receiver.recv().await {
            Ok(Ok(list)) => {
                if list.is_empty() {
                    updating.set(true);
                    dropdown.set_model(Some(&gtk::StringList::new(&["Нет озвучек"])));
                    dropdown.set_sensitive(false);
                    updating.set(false);
                    status.set_text("Эпизодов нет");
                    return;
                }
                let names: Vec<String> = list.iter().map(|entry| entry.name.clone()).collect();
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                *types.borrow_mut() = list;
                updating.set(true);
                dropdown.set_model(Some(&gtk::StringList::new(&refs)));
                dropdown.set_selected(0);
                dropdown.set_sensitive(true);
                updating.set(false);
                dropdown.notify("selected");
            }
            Ok(Err(message)) => status.set_text(&message),
            Err(_) => {}
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn load_sources(
    state: &AppState,
    release_id: i64,
    type_id: i64,
    sources: Rc<RefCell<Vec<Source>>>,
    dropdown: gtk::DropDown,
    updating: Rc<Cell<bool>>,
    grid: gtk::FlowBox,
    status: gtk::Label,
    generation: Rc<Cell<u64>>,
    expected: u64,
) {
    dropdown.set_sensitive(false);
    status.set_text("Загрузка источников…");
    let client = state.client();
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let result = match client {
            Ok(client) => EpisodeApi::new(&client)
                .sources(release_id, type_id)
                .await
                .map(|response| response.sources)
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    glib::spawn_future_local(async move {
        match receiver.recv().await {
            Ok(Ok(entries)) => {
                if generation.get() != expected {
                    return;
                }
                let names: Vec<String> = entries.iter().map(|entry| entry.name.clone()).collect();
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                let is_empty = entries.is_empty();
                *sources.borrow_mut() = entries;
                updating.set(true);
                dropdown.set_model(Some(&gtk::StringList::new(&refs)));
                dropdown.set_sensitive(!is_empty);
                if !is_empty {
                    dropdown.set_selected(0);
                }
                updating.set(false);
                if is_empty {
                    while let Some(child) = grid.first_child() {
                        grid.remove(&child);
                    }
                    status.set_text("Источников нет");
                } else {
                    dropdown.notify("selected");
                }
            }
            Ok(Err(message)) => {
                if generation.get() != expected {
                    return;
                }
                status.set_text(&message);
                while let Some(child) = grid.first_child() {
                    grid.remove(&child);
                }
            }
            Err(_) => {}
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn load_episodes(
    state: &AppState,
    ctx: Rc<EpisodesCtx>,
    type_id: i64,
    source_id: i64,
    grid: gtk::FlowBox,
    status: gtk::Label,
    sink: PlaySink,
    generation: Rc<Cell<u64>>,
    expected: u64,
) {
    while let Some(child) = grid.first_child() {
        grid.remove(&child);
    }
    ctx.dl_buttons.borrow_mut().clear();
    ctx.current_episodes.borrow_mut().clear();
    ctx.download_all_btn.set_sensitive(false);
    status.set_text("Загрузка эпизодов…");
    let release_id = ctx.release_id;
    let client = state.client();
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let result = match client {
            Ok(client) => EpisodeApi::new(&client)
                .episodes(release_id, type_id, source_id, 0)
                .await
                .map(|response| response.episodes)
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    let state = state.clone();
    glib::spawn_future_local(async move {
        match receiver.recv().await {
            Ok(Ok(episodes)) => {
                if generation.get() != expected {
                    return;
                }
                if episodes.is_empty() {
                    status.set_text("Эпизодов нет");
                    return;
                }
                *ctx.current_episodes.borrow_mut() = episodes.clone();
                ctx.download_all_btn.set_sensitive(true);

                let playlist = Rc::new(episodes);
                let downloads = state.downloads();

                for (index, episode) in playlist.iter().enumerate() {
                    let key = EpisodeKey {
                        release_id,
                        source_id: episode.source_id,
                        position: episode.position,
                    };

                    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                    let icon = gtk::Image::from_icon_name(if episode.is_watched {
                        "object-select-symbolic"
                    } else {
                        "media-playback-start-symbolic"
                    });
                    icon.set_valign(gtk::Align::Center);

                    let title_text = format_episode_title(episode);
                    let label = gtk::Label::new(Some(&title_text));
                    label.set_xalign(0.0);
                    label.set_hexpand(true);
                    label.set_ellipsize(gtk::pango::EllipsizeMode::End);

                    line.append(&icon);
                    line.append(&label);
                    if episode.is_filler {
                        let filler = gtk::Label::new(Some("Филлер"));
                        filler.add_css_class("caption");
                        filler.add_css_class("dim-label");
                        line.append(&filler);
                    }

                    let play_btn = gtk::Button::new();
                    play_btn.add_css_class("flat");
                    play_btn.add_css_class("episode-tile-main");
                    play_btn.set_hexpand(true);
                    if episode.is_watched {
                        play_btn.set_tooltip_text(Some("Просмотрено — нажмите, чтобы пересмотреть"));
                    } else {
                        play_btn.set_tooltip_text(Some("Смотреть серию"));
                    }
                    play_btn.set_child(Some(&line));

                    let dl_btn = gtk::Button::builder()
                        .icon_name("folder-download-symbolic")
                        .valign(gtk::Align::Fill)
                        .build();
                    dl_btn.add_css_class("flat");
                    dl_btn.add_css_class("episode-dl-btn");
                    let cur_status = downloads.status_for(key);
                    sync_dl_button(&dl_btn, cur_status.as_ref());
                    ctx.dl_buttons.borrow_mut().push((key, dl_btn.clone()));

                    let tile_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                    tile_row.add_css_class("episode-tile-row");
                    if episode.is_watched {
                        tile_row.add_css_class("episode-tile-watched");
                    }
                    tile_row.append(&play_btn);
                    tile_row.append(&dl_btn);

                    let episode_owned = episode.clone();
                    play_btn.connect_clicked({
                        let state = state.clone();
                        let status = status.clone();
                        let sink = sink.clone();
                        let playlist = playlist.clone();
                        let title_text = title_text.clone();
                        move |_| {
                            (sink.playlist)(release_id, (*playlist).clone(), index);
                            if let Some(local_path) = state.downloads().local_path(key) {
                                status.set_text("");
                                (sink.play_local)(
                                    local_path,
                                    &title_text,
                                    Some((
                                        release_id,
                                        episode_owned.source_id,
                                        episode_owned.position,
                                    )),
                                );
                                return;
                            }
                            play_episode(
                                state.clone(),
                                release_id,
                                episode_owned.clone(),
                                title_text.clone(),
                                status.clone(),
                                sink.clone(),
                            );
                        }
                    });

                    dl_btn.connect_clicked({
                        let state = state.clone();
                        let ctx = ctx.clone();
                        let episode = episode.clone();
                        let status = status.clone();
                        move |_| {
                            if let Some(local_path) = state.downloads().local_path(key) {
                                let dir = local_path.parent().unwrap_or(&local_path);
                                if let Err(err) = style::open_local_dir(dir) {
                                    status.set_text(&err);
                                }
                                return;
                            }
                            match state.client() {
                                Ok(client) => {
                                    state.downloads().enqueue(
                                        client,
                                        DownloadRequest {
                                            release_id: ctx.release_id,
                                            release_title: ctx.release_title.borrow().clone(),
                                            voice_name: ctx.selected_type_name.borrow().clone(),
                                            source_name: ctx.selected_source_name.borrow().clone(),
                                            episode: episode.clone(),
                                            quality: state.download_quality(),
                                            download_dir: state.download_dir(),
                                        },
                                    );
                                    status.set_text("");
                                }
                                Err(err) => status.set_text(&err.to_string()),
                            }
                        }
                    });

                    grid.insert(&tile_row, -1);
                }
                status.set_text("");
            }
            Ok(Err(message)) => {
                if generation.get() == expected {
                    status.set_text(&message);
                }
            }
            Err(_) => {}
        }
    });
}

fn play_episode(
    state: AppState,
    release_id: i64,
    episode: Episode,
    fallback_title: String,
    status: gtk::Label,
    sink: PlaySink,
) {
    status.set_text("Получение видеоссылки…");
    let open_token = (sink.open)(&fallback_title);
    let client = state.client();
    let episode_for_resolve = episode.clone();
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let result = match client {
            Ok(client) => resolve(&client, release_id, &episode_for_resolve).await,
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    glib::spawn_future_local(async move {
        match receiver.recv().await {
            Ok(Ok(Resolved::Video { parsed, title })) => {
                if !(sink.is_token_current)(open_token) {
                    return;
                }
                status.set_text("");
                if parsed.streams.is_empty() {
                    status.set_text("Нет видеоссылок");
                    (sink.fail)("Нет видеоссылок");
                } else {
                    (sink.play)(
                        *parsed,
                        &title,
                        Some((release_id, episode.source_id, episode.position)),
                    );
                }
            }
            Ok(Ok(Resolved::External { url })) => {
                if !(sink.is_token_current)(open_token) {
                    return;
                }
                if let Err(error) = style::open_http_url(&url) {
                    status.set_text(&error);
                    (sink.fail)(&error);
                } else {
                    status.set_text("Встраиваемое видео открыто в браузере");
                    (sink.close)();
                }
            }
            Ok(Err(message)) => {
                if !(sink.is_token_current)(open_token) {
                    return;
                }
                status.set_text(&message);
                (sink.fail)(&message);
            }
            Err(_) => {
                if (sink.is_token_current)(open_token) {
                    status.set_text("Разрешение ссылки отменено");
                    (sink.fail)("Разрешение ссылки отменено");
                }
            }
        }
    });
}

/// Итог разрешения эпизода.
pub enum Resolved {
    /// Есть поток для встроенного плеера.
    Video {
        parsed: Box<anixart_parsers::ParsedVideo>,
        title: String,
    },
    /// Встраиваемое видео (iframe), которое открывается во внешнем браузере.
    External { url: String },
}

pub(crate) async fn resolve(
    client: &anixart_api::ApiClient,
    release_id: i64,
    episode: &Episode,
) -> Result<Resolved, String> {
    let fresh = EpisodeApi::new(client)
        .target(release_id, episode.source_id, episode.position)
        .await
        .ok()
        .and_then(|response| response.episode)
        .unwrap_or_else(|| episode.clone());
    let raw_url = if fresh.url.is_empty() {
        episode.url.clone()
    } else {
        fresh.url.clone()
    };
    let url = anixart_parsers::normalize_url(&raw_url);
    let title = if fresh.name.trim().is_empty() {
        format!("Серия {}", fresh.position)
    } else {
        fresh.name.clone()
    };
    let iframe = fresh.iframe || episode.iframe;
    if let Some(parser) = anixart_parsers::parser_for(&url) {
        let http = anixart_parsers::http::Http::new().map_err(|error| error.to_string())?;
        let parsed = parser
            .parse(&url, &http)
            .await
            .map_err(|error| error.to_string())?;
        return Ok(Resolved::Video {
            parsed: Box::new(parsed),
            title,
        });
    }
    if iframe {
        return Ok(Resolved::External { url });
    }
    Err(format!("хостинг не поддерживается: {url}"))
}
