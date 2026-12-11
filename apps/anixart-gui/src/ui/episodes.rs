use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::EpisodeApi;
use anixart_api::models::{Episode, Source, Type};
use libadwaita as adw;

use crate::{runtime, state::AppState};

/// Данные эпизода для отметки просмотра: (release_id, source_id, position).
pub type EpisodeRef = Option<(i64, i64, i32)>;
/// Запуск воспроизведения: (url, заголовок, эпизод).
pub type PlayCallback = Rc<dyn Fn(Vec<anixart_parsers::Stream>, &str, EpisodeRef)>;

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
}

/// Секция эпизодов для страницы релиза: тип озвучки → источник → эпизоды.
pub fn section(state: &AppState, release_id: i64, sink: PlaySink) -> gtk::Widget {
    let type_dropdown = gtk::DropDown::from_strings(&["Загрузка…"]);
    let source_dropdown = gtk::DropDown::from_strings(&["Источник"]);
    source_dropdown.set_sensitive(false);
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    let status = gtk::Label::new(None);
    status.add_css_class("error");
    status.set_wrap(true);
    status.set_xalign(0.0);

    let title = gtk::Label::new(Some("Эпизоды"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);

    let container = gtk::Box::new(gtk::Orientation::Vertical, 8);
    container.set_margin_top(16);
    container.append(&title);
    container.append(&type_dropdown);
    container.append(&source_dropdown);
    container.append(&list);
    container.append(&status);

    let types = Rc::new(RefCell::new(Vec::<Type>::new()));
    let sources = Rc::new(RefCell::new(Vec::<Source>::new()));

    type_dropdown.connect_selected_notify({
        let types = types.clone();
        let sources = sources.clone();
        let state = state.clone();
        let source_dropdown = source_dropdown.clone();
        let list = list.clone();
        let status = status.clone();
        move |dropdown| {
            let index = dropdown.selected() as usize;
            let Some(entry) = types.borrow().get(index).cloned() else {
                return;
            };
            load_sources(
                &state,
                release_id,
                entry.id,
                sources.clone(),
                source_dropdown.clone(),
                list.clone(),
                status.clone(),
            );
        }
    });

    // Ссылка на выбранный тип нужна в обработчике источника; сохраняем его в общий слот.
    let selected_type = Rc::new(RefCell::new(0i64));
    type_dropdown.connect_selected_notify({
        let selected_type = selected_type.clone();
        let types = types.clone();
        move |dropdown| {
            if let Some(entry) = types.borrow().get(dropdown.selected() as usize) {
                *selected_type.borrow_mut() = entry.id;
            }
        }
    });
    let selected_type_for_source = selected_type.clone();
    source_dropdown.connect_selected_notify({
        let sources = sources.clone();
        let state = state.clone();
        let list = list.clone();
        let status = status.clone();
        move |dropdown| {
            let Some(source) = sources.borrow().get(dropdown.selected() as usize).cloned() else {
                return;
            };
            load_episodes(
                &state,
                release_id,
                *selected_type_for_source.borrow(),
                source.id,
                list.clone(),
                status.clone(),
                sink.clone(),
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
                let names: Vec<String> = list.iter().map(|entry| entry.name.clone()).collect();
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                dropdown.set_model(Some(&gtk::StringList::new(&refs)));
                *types.borrow_mut() = list;
                if !types.borrow().is_empty() {
                    // DropDown по умолчанию уже выбран в 0, поэтому set_selected(0)
                    // не испускает сигнал: уведомляем обработчик явно.
                    if dropdown.selected() == 0 {
                        dropdown.notify("selected");
                    } else {
                        dropdown.set_selected(0);
                    }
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
    list: gtk::ListBox,
    status: gtk::Label,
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
                let names: Vec<String> = entries.iter().map(|entry| entry.name.clone()).collect();
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                dropdown.set_model(Some(&gtk::StringList::new(&refs)));
                dropdown.set_sensitive(!entries.is_empty());
                *sources.borrow_mut() = entries;
                if !sources.borrow().is_empty() {
                    if dropdown.selected() == 0 {
                        dropdown.notify("selected");
                    } else {
                        dropdown.set_selected(0);
                    }
                }
            }
            Ok(Err(message)) => {
                status.set_text(&message);
                while let Some(child) = list.first_child() {
                    list.remove(&child);
                }
            }
            Err(_) => {}
        }
    });
}

fn load_episodes(
    state: &AppState,
    release_id: i64,
    type_id: i64,
    source_id: i64,
    list: gtk::ListBox,
    status: gtk::Label,
    sink: PlaySink,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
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
                if episodes.is_empty() {
                    status.set_text("Эпизодов нет");
                    return;
                }
                let playlist = episodes.clone();
                for (index, episode) in episodes.iter().enumerate() {
                    let row = gtk::ListBoxRow::new();
                    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                    line.set_margin_top(6);
                    line.set_margin_bottom(6);
                    line.set_margin_start(6);
                    line.set_margin_end(6);
                    let label = gtk::Label::new(Some(&{
                        let name = episode.name.trim();
                        if name.starts_with(&episode.position.to_string()) {
                            name.to_owned()
                        } else {
                            format!("{}. {name}", episode.position)
                        }
                    }));
                    label.set_xalign(0.0);
                    label.set_hexpand(true);
                    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    let button = gtk::Button::with_label("Смотреть");
                    button.add_css_class("suggested-action");
                    let episode_owned = episode.clone();
                    button.connect_clicked({
                        let state = state.clone();
                        let status = status.clone();
                        let sink = sink.clone();
                        let playlist = playlist.clone();
                        move |_| {
                            (sink.playlist)(release_id, playlist.clone(), index);
                            play_episode(
                                state.clone(),
                                release_id,
                                episode_owned.clone(),
                                status.clone(),
                                sink.clone(),
                            );
                        }
                    });
                    line.append(&label);
                    line.append(&button);
                    row.set_child(Some(&line));
                    list.append(&row);
                }
                status.set_text("");
            }
            Ok(Err(message)) => status.set_text(&message),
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
                status.set_text("");
                if parsed.streams.is_empty() {
                    status.set_text("Нет видеоссылок");
                    (sink.fail)("Нет видеоссылок");
                } else {
                    (sink.play)(
                        parsed.streams.clone(),
                        &title,
                        Some((release_id, episode.source_id, episode.position)),
                    );
                }
            }
            Ok(Ok(Resolved::External { url })) => {
                if let Err(error) = std::process::Command::new("xdg-open").arg(&url).spawn() {
                    status.set_text(&format!("Не удалось открыть браузер: {error}"));
                    (sink.fail)(&format!("Не удалось открыть браузер: {error}"));
                } else {
                    status.set_text("Встраиваемое видео открыто в браузере");
                    (sink.fail)("Встраиваемое видео открыто в браузере");
                }
            }
            Ok(Err(message)) => {
                status.set_text(&message);
                (sink.fail)(&message);
            }
            Err(_) => {
                status.set_text("Разрешение ссылки отменено");
                (sink.fail)("Разрешение ссылки отменено");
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
