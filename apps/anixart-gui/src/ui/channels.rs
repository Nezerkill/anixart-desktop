use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::ChannelApi;
use anixart_api::models::{
    Channel, ChannelCreateEditRequest, ChannelsFilterRequest, PageableResponse,
};
use anixart_api::ApiClient;
use libadwaita as adw;

use crate::{runtime, state::AppState};

async fn fetch_channels(
    client: &ApiClient,
    page: u32,
) -> Result<PageableResponse<Channel>, String> {
    ChannelApi::new(client)
        .channels(page, &ChannelsFilterRequest::default())
        .await
        .map_err(|error| error.to_string())
}

fn channel_row(channel: &Channel) -> gtk::Widget {
    let row = gtk::ListBoxRow::new();
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.set_margin_top(8);
    line.set_margin_bottom(8);
    line.set_margin_start(12);
    line.set_margin_end(12);
    let label = gtk::Label::new(Some(&channel.title));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let subscribed = gtk::Label::new(Some(if channel.is_subscribed {
        "подписан"
    } else {
        ""
    }));
    subscribed.add_css_class("caption");
    line.append(&label);
    line.append(&subscribed);
    row.set_child(Some(&line));
    row.set_widget_name(&channel.id.to_string());
    row.upcast()
}

/// Список каналов с созданием новых.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let create = gtk::Button::with_label("Создать канал");
    create.add_css_class("pill");
    create.set_halign(gtk::Align::Center);
    create.set_margin_top(8);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    list.set_margin_start(12);
    list.set_margin_end(12);
    list.connect_row_activated(move |_, row| {
        if let Ok(id) = row.widget_name().parse() {
            on_open(id);
        }
    });

    let more = gtk::Button::with_label("Показать ещё");
    more.add_css_class("pill");
    more.set_halign(gtk::Align::Center);
    more.set_visible(false);
    let status = gtk::Label::new(None);
    status.set_wrap(true);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.append(&create);
    content.append(&list);
    content.append(&more);
    content.append(&status);
    let scroller = gtk::ScrolledWindow::builder()
        .child(&content)
        .vexpand(true)
        .build();

    let current_page = Rc::new(Cell::new(0u32));
    let total_pages = Rc::new(Cell::new(0i32));
    let loading = Rc::new(Cell::new(false));

    let load: Rc<dyn Fn(u32)> = {
        let state = state.clone();
        let list = list.clone();
        let more = more.clone();
        let status = status.clone();
        let current_page = current_page.clone();
        let total_pages = total_pages.clone();
        let loading = loading.clone();
        Rc::new(move |page: u32| {
            if loading.replace(true) {
                return;
            }
            if page == 0 {
                while let Some(child) = list.first_child() {
                    list.remove(&child);
                }
            }
            more.set_sensitive(false);
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => fetch_channels(&client, page).await,
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let list = list.clone();
                let more = more.clone();
                let status = status.clone();
                let current_page = current_page.clone();
                let total_pages = total_pages.clone();
                let loading = loading.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(response)) => {
                            current_page.set(page);
                            total_pages.set(response.total_page_count);
                            for channel in &response.content {
                                list.append(&channel_row(channel));
                            }
                            more.set_visible(i64::from(page) + 1 < i64::from(total_pages.get()));
                            more.set_sensitive(true);
                            status.set_text("");
                        }
                        Ok(Err(message)) => {
                            status.set_text(&message);
                            more.set_sensitive(true);
                        }
                        Err(_) => {}
                    }
                    loading.set(false);
                }
            });
        })
    };

    create.connect_clicked({
        let state = state.clone();
        let load = load.clone();
        let create = create.clone();
        move |_| {
            let reload: Rc<dyn Fn()> = Rc::new({
                let load = load.clone();
                move || load(0)
            });
            let dialog = editor(&state, None, reload);
            dialog.present(Some(&create));
        }
    });
    more.connect_clicked({
        let load = load.clone();
        let current_page = current_page.clone();
        move |_| load(current_page.get() + 1)
    });
    scroller.connect_map({
        let load = load.clone();
        move |_| load(0)
    });

    scroller.upcast()
}

/// Страница канала с редактированием и удалением.
pub fn detail(state: &AppState, id: i64) -> adw::NavigationPage {
    let avatar = adw::Avatar::new(72, Some("C"), true);
    let title = gtk::Label::new(Some("Канал"));
    title.add_css_class("title-1");
    title.set_xalign(0.0);
    title.set_wrap(true);
    let description = gtk::Label::new(None);
    description.set_xalign(0.0);
    description.set_wrap(true);
    let meta = gtk::Label::new(None);
    meta.add_css_class("dim-label");
    meta.set_xalign(0.0);
    let edit = gtk::Button::with_label("Редактировать");
    edit.add_css_class("pill");
    let delete = gtk::Button::with_label("Удалить");
    delete.add_css_class("destructive-action");
    let avatar_button = gtk::Button::with_label("Аватар");
    avatar_button.add_css_class("pill");
    let cover_button = gtk::Button::with_label("Обложка");
    cover_button.add_css_class("pill");
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.append(&edit);
    actions.append(&avatar_button);
    actions.append(&cover_button);
    actions.append(&delete);
    let status = gtk::Label::new(None);
    status.set_wrap(true);
    status.set_xalign(0.0);
    status.add_css_class("error");

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.append(&avatar);
    content.append(&title);
    content.append(&description);
    content.append(&meta);
    content.append(&actions);
    content.append(&status);
    let scroller = gtk::ScrolledWindow::builder()
        .child(&content)
        .vexpand(true)
        .build();
    let page = adw::NavigationPage::builder()
        .title("Канал")
        .child(&scroller)
        .build();

    let current: Rc<RefCell<Option<Channel>>> = Rc::new(RefCell::new(None));
    let load: Rc<dyn Fn()> = {
        let state = state.clone();
        let title = title.clone();
        let description = description.clone();
        let meta = meta.clone();
        let avatar = avatar.clone();
        let status = status.clone();
        let current = current.clone();
        Rc::new(move || {
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => ChannelApi::new(&client)
                        .channel(id)
                        .await
                        .map_err(|error| error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let title = title.clone();
                let description = description.clone();
                let meta = meta.clone();
                let avatar = avatar.clone();
                let status = status.clone();
                let current = current.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(response)) => match response.channel {
                            Some(channel) => {
                                title.set_text(&channel.title);
                                description.set_text(&channel.description);
                                meta.set_text(&format!(
                                    "статей {} · {}",
                                    channel.article_count,
                                    if channel.is_subscribed {
                                        "вы подписаны"
                                    } else {
                                        "не подписаны"
                                    }
                                ));
                                avatar.set_text(Some(&channel.title));
                                *current.borrow_mut() = Some(channel);
                                status.set_text("");
                            }
                            None => title.set_text("Канал недоступен"),
                        },
                        Ok(Err(message)) => status.set_text(&message),
                        Err(_) => {}
                    }
                }
            });
        })
    };

    edit.connect_clicked({
        let state = state.clone();
        let page = page.clone();
        let current = current.clone();
        let load = load.clone();
        move |_| {
            let channel = current.borrow().clone();
            let dialog = editor(&state, channel, load.clone());
            dialog.present(Some(&page));
        }
    });
    delete.connect_clicked({
        let state = state.clone();
        let status = status.clone();
        move |_| {
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => ChannelApi::new(&client)
                        .delete(id)
                        .await
                        .map(|_| ())
                        .map_err(|error| error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let status = status.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(())) => status.set_text("Канал удалён"),
                        Ok(Err(message)) => status.set_text(&message),
                        Err(_) => {}
                    }
                }
            });
        }
    });

    avatar_button.connect_clicked({
        let state = state.clone();
        let status = status.clone();
        let reload: Rc<dyn Fn()> = Rc::new({
            let load = load.clone();
            move || load()
        });
        move |_| choose_and_upload(&state, id, false, &status, &reload)
    });
    cover_button.connect_clicked({
        let state = state.clone();
        let status = status.clone();
        let reload: Rc<dyn Fn()> = Rc::new({
            let load = load.clone();
            move || load()
        });
        move |_| choose_and_upload(&state, id, true, &status, &reload)
    });

    load();
    page
}

/// Выбор файла изображения и загрузка аватара/обложки канала.
fn choose_and_upload(
    state: &AppState,
    channel_id: i64,
    is_cover: bool,
    status: &gtk::Label,
    reload: &Rc<dyn Fn()>,
) {
    let dialog = gtk::FileDialog::builder()
        .title(if is_cover {
            "Обложка канала"
        } else {
            "Аватар канала"
        })
        .build();
    let state = state.clone();
    let status = status.clone();
    let reload = reload.clone();
    dialog.open(
        None::<&gtk::Window>,
        None::<&gtk::gio::Cancellable>,
        move |result| {
            let Ok(file) = result else {
                return;
            };
            let Some(path) = file.path() else {
                status.set_text("Нет пути к файлу");
                return;
            };
            let Ok(bytes) = std::fs::read(&path) else {
                status.set_text("Не удалось прочитать файл");
                return;
            };
            let file_name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "image".to_owned());
            let mime = match path
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str()
            {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                _ => "application/octet-stream",
            }
            .to_owned();
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => {
                        let api = ChannelApi::new(&client);
                        let upload = if is_cover {
                            api.cover_upload(channel_id, &file_name, &mime, bytes).await
                        } else {
                            api.avatar_upload(channel_id, &file_name, &mime, bytes)
                                .await
                        };
                        upload.map(|_| ()).map_err(|error| error.to_string())
                    }
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let status = status.clone();
                let reload = reload.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(())) => {
                            status.set_text("Изображение загружено");
                            reload();
                        }
                        Ok(Err(message)) => status.set_text(&message),
                        Err(_) => {}
                    }
                }
            });
        },
    );
}

/// Диалог создания/редактирования канала.
pub fn editor(state: &AppState, channel: Option<Channel>, on_saved: Rc<dyn Fn()>) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title("Канал")
        .content_width(420)
        .build();

    let title = gtk::Entry::builder().placeholder_text("Название").build();
    let description = gtk::Entry::builder().placeholder_text("Описание").build();
    let commenting = gtk::Switch::new();
    let suggestion = gtk::Switch::new();
    let channel_id = channel.as_ref().map(|item| item.id);
    if let Some(item) = &channel {
        title.set_text(&item.title);
        description.set_text(&item.description);
    }

    let commenting_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let commenting_label = gtk::Label::new(Some("Комментарии разрешены"));
    commenting_label.set_hexpand(true);
    commenting_label.set_xalign(0.0);
    commenting_row.append(&commenting_label);
    commenting_row.append(&commenting);
    let suggestion_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let suggestion_label = gtk::Label::new(Some("Предложения статей"));
    suggestion_label.set_hexpand(true);
    suggestion_label.set_xalign(0.0);
    suggestion_row.append(&suggestion_label);
    suggestion_row.append(&suggestion);

    let save = gtk::Button::with_label("Сохранить");
    save.add_css_class("suggested-action");
    let cancel = gtk::Button::with_label("Отмена");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&save);
    let error = gtk::Label::new(None);
    error.add_css_class("error");
    error.set_wrap(true);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.append(&title);
    content.append(&description);
    content.append(&commenting_row);
    content.append(&suggestion_row);
    content.append(&buttons);
    content.append(&error);
    dialog.set_child(Some(&content));

    cancel.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            dialog.close();
        }
    });

    save.connect_clicked({
        let state = state.clone();
        let dialog = dialog.clone();
        let on_saved = on_saved.clone();
        let error = error.clone();
        let title = title.clone();
        let description = description.clone();
        let commenting = commenting.clone();
        let suggestion = suggestion.clone();
        move |_| {
            let title_text = title.text().to_string();
            if title_text.trim().is_empty() {
                error.set_text("Введите название");
                return;
            }
            let request = ChannelCreateEditRequest {
                title: title_text,
                description: description.text().to_string(),
                is_article_suggestion_enabled: suggestion.is_active(),
                is_commenting_enabled: commenting.is_active(),
                ..ChannelCreateEditRequest::default()
            };
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => {
                        let api = ChannelApi::new(&client);
                        match channel_id {
                            Some(id) => api.edit(id, &request).await.map(|_| ()),
                            None => api.create(&request).await.map(|_| ()),
                        }
                    }
                    Err(error) => Err(error),
                }
                .map_err(|error| error.to_string());
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let dialog = dialog.clone();
                let on_saved = on_saved.clone();
                let error = error.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(())) => {
                            dialog.close();
                            on_saved();
                        }
                        Ok(Err(message)) => error.set_text(&message),
                        Err(_) => {}
                    }
                }
            });
        }
    });

    dialog
}
