use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::EpisodeApi;
use anixart_api::models::{Episode, Source, Type};
use libadwaita as adw;

use crate::{runtime, state::AppState};

/// Данные эпизода для отметки просмотра: (release_id, source_id, position).
pub type EpisodeRef = Option<(i64, i64, i32)>;
/// Запуск воспроизведения: (потоки и заголовки, заголовок, эпизод).
pub type PlayCallback = Rc<dyn Fn(anixart_parsers::ParsedVideo, &str, EpisodeRef)>;

/// Куда сообщать о ходе разрешения ссылки.
#[derive(Clone)]
pub struct PlaySink {
    /// Открыть страницу плеера и показать заголовок.
    pub open: Rc<dyn Fn(&str)>,
    /// Запустить воспроизведение.
    pub play: PlayCallback,
    /// Показать ошибку на странице плеера.
    pub fail: Rc<dyn Fn(&str)>,
    /// Передать плееру список серий: (release_id, серии, выбранный индекс).
    pub playlist: Rc<dyn Fn(i64, Vec<Episode>, usize)>,
    /// Закрыть плеер (например, если видео открыто во внешнем браузере).
    pub close: Rc<dyn Fn()>,
    /// Открыт ли сейчас плеер (чтобы отменить запоздалый async-резолв после закрытия).
    pub is_open: Rc<dyn Fn() -> bool>,
}

/// Секция эпизодов для страницы релиза: компактная шапка (озвучка + источник) и сетка плиток серий.
pub fn section(state: &AppState, release_id: i64, sink: PlaySink) -> gtk::Widget {
    let type_dropdown = gtk::DropDown::from_strings(&["Загрузка…"]);
    type_dropdown.set_tooltip_text(Some("Озвучка / перевод"));
    let source_dropdown = gtk::DropDown::from_strings(&["Источник"]);
    source_dropdown.set_sensitive(false);
    source_dropdown.set_tooltip_text(Some("Видеохостинг"));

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

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.append(&title);
    header.append(&type_dropdown);
    header.append(&source_dropdown);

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

    type_dropdown.connect_selected_notify({
        let types = types.clone();
        let sources = sources.clone();
        let selected_type = selected_type.clone();
        let sources_gen = sources_gen.clone();
        let state = state.clone();
        let source_dropdown = source_dropdown.clone();
        let grid = grid.clone();
        let status = status.clone();
        move |dropdown| {
            let index = dropdown.selected() as usize;
            let Some(entry) = types.borrow().get(index).cloned() else {
                return;
            };
            selected_type.set(entry.id);
            let current_gen = sources_gen.get().wrapping_add(1);
            sources_gen.set(current_gen);
            load_sources(
                &state,
                release_id,
                entry.id,
                sources.clone(),
                source_dropdown.clone(),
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
        let state = state.clone();
        let grid = grid.clone();
        let status = status.clone();
        move |dropdown| {
            let Some(source) = sources.borrow().get(dropdown.selected() as usize).cloned() else {
                return;
            };
            let current_gen = episodes_gen.get().wrapping_add(1);
            episodes_gen.set(current_gen);
            load_episodes(
                &state,
                release_id,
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

    load_types(state, release_id, types, type_dropdown, status);
    container.upcast()
}

fn load_types(
    state: &AppState,
    release_id: i64,
    types: Rc<RefCell<Vec<Type>>>,
    dropdown: gtk::DropDown,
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
                    dropdown.set_model(Some(&gtk::StringList::new(&["Нет озвучек"])));
                    dropdown.set_sensitive(false);
                    status.set_text("Эпизодов нет");
                    return;
                }
                let names: Vec<String> = list.iter().map(|entry| entry.name.clone()).collect();
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                dropdown.set_model(Some(&gtk::StringList::new(&refs)));
                dropdown.set_sensitive(true);
                *types.borrow_mut() = list;
                // DropDown по умолчанию уже выбран в 0, поэтому set_selected(0)
                // не испускает сигнал: уведомляем обработчик явно.
                if dropdown.selected() == 0 {
                    dropdown.notify("selected");
                } else {
                    dropdown.set_selected(0);
                }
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
    grid: gtk::FlowBox,
    status: gtk::Label,
    generation: Rc<Cell<u64>>,
    expected: u64,
) {
    dropdown.set_sensitive(false);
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
                dropdown.set_model(Some(&gtk::StringList::new(&refs)));
                dropdown.set_sensitive(!entries.is_empty());
                *sources.borrow_mut() = entries;
                if sources.borrow().is_empty() {
                    while let Some(child) = grid.first_child() {
                        grid.remove(&child);
                    }
                    status.set_text("Источников нет");
                } else if dropdown.selected() == 0 {
                    dropdown.notify("selected");
                } else {
                    dropdown.set_selected(0);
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
    release_id: i64,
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
    status.set_text("Загрузка эпизодов…");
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
                let playlist = Rc::new(episodes);
                let play_gen = Rc::new(Cell::new(0u64));
                for (index, episode) in playlist.iter().enumerate() {
                    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                    let icon = gtk::Image::from_icon_name(if episode.is_watched {
                        "object-select-symbolic"
                    } else {
                        "media-playback-start-symbolic"
                    });
                    icon.set_valign(gtk::Align::Center);

                    let title_text = {
                        let name = episode.name.trim();
                        if name.starts_with(&episode.position.to_string()) {
                            name.to_owned()
                        } else {
                            format!("{}. {name}", episode.position)
                        }
                    };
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

                    let button = gtk::Button::new();
                    button.add_css_class("flat");
                    button.add_css_class("episode-tile");
                    if episode.is_watched {
                        button.add_css_class("episode-tile-watched");
                        button.set_tooltip_text(Some("Просмотрено — нажмите, чтобы пересмотреть"));
                    } else {
                        button.set_tooltip_text(Some("Смотреть серию"));
                    }
                    button.set_child(Some(&line));

                    let episode_owned = episode.clone();
                    button.connect_clicked({
                        let state = state.clone();
                        let status = status.clone();
                        let sink = sink.clone();
                        let playlist = playlist.clone();
                        let play_gen = play_gen.clone();
                        move |_| {
                            let req_gen = play_gen.get().wrapping_add(1);
                            play_gen.set(req_gen);
                            (sink.playlist)(release_id, (*playlist).clone(), index);
                            play_episode(
                                state.clone(),
                                release_id,
                                episode_owned.clone(),
                                status.clone(),
                                sink.clone(),
                                play_gen.clone(),
                                req_gen,
                            );
                        }
                    });
                    grid.insert(&button, -1);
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
    status: gtk::Label,
    sink: PlaySink,
    play_gen: Rc<Cell<u64>>,
    expected_gen: u64,
) {
    status.set_text("Получение видеоссылки…");
    (sink.open)(&episode.name);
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
                if play_gen.get() != expected_gen || !(sink.is_open)() {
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
                if play_gen.get() != expected_gen || !(sink.is_open)() {
                    return;
                }
                if let Err(error) = std::process::Command::new("xdg-open").arg(&url).spawn() {
                    status.set_text(&format!("Не удалось открыть браузер: {error}"));
                    (sink.fail)(&format!("Не удалось открыть браузер: {error}"));
                } else {
                    status.set_text("Встраиваемое видео открыто в браузере");
                    (sink.close)();
                }
            }
            Ok(Err(message)) => {
                if play_gen.get() != expected_gen || !(sink.is_open)() {
                    return;
                }
                status.set_text(&message);
                (sink.fail)(&message);
            }
            Err(_) => {
                if play_gen.get() == expected_gen && (sink.is_open)() {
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
    let url = if fresh.url.is_empty() {
        episode.url.clone()
    } else {
        fresh.url.clone()
    };
    let title = if fresh.name.is_empty() {
        format!("Эпизод {}", fresh.position)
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
