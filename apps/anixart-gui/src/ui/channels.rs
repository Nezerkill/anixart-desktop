use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::ChannelApi;
use anixart_api::models::{
    Channel, ChannelCreateEditRequest, ChannelsFilterRequest, PageableResponse,
};
use anixart_api::ApiClient;
use libadwaita as adw;

use crate::ui::style;
use crate::{images, runtime, state::AppState};

const MAX_UPLOAD_BYTES: u64 = 10 * 1024 * 1024;

fn set_detail_status(label: &gtk::Label, text: &str, is_error: bool) {
    if is_error {
        label.add_css_class("error");
        label.remove_css_class("dim-label");
    } else {
        label.remove_css_class("error");
        label.add_css_class("dim-label");
    }
    label.set_text(text);
    label.set_visible(!text.is_empty());
}

async fn fetch_channels(
    client: &ApiClient,
    page: u32,
    only_subscribed: bool,
) -> Result<PageableResponse<Channel>, String> {
    let filter = ChannelsFilterRequest {
        is_subscribed: only_subscribed.then_some(true),
        ..ChannelsFilterRequest::default()
    };
    ChannelApi::new(client)
        .channels(page, &filter)
        .await
        .map_err(|error| error.to_string())
}

fn channel_card(channel: &Channel, on_open: &Rc<dyn Fn(i64)>) -> gtk::Widget {
    let avatar = adw::Avatar::new(48, Some(&channel.title), true);
    if !channel.avatar.is_empty() {
        let weak = avatar.downgrade();
        images::load_texture(&channel.avatar, 96, 96, move |texture| {
            if let Some(av) = weak.upgrade() {
                av.set_custom_image(Some(&texture));
            }
        });
    }

    let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let label = gtk::Label::new(Some(&channel.title));
    label.add_css_class("heading");
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title_row.append(&label);
    if channel.is_verified {
        let verified = gtk::Image::from_icon_name("emblem-ok-symbolic");
        verified.set_tooltip_text(Some("Подтверждённый канал"));
        title_row.append(&verified);
    }

    let meta_text = match channel.subscriber_count {
        Some(subs) if subs > 0 => format!("подписчиков {subs} · статей {}", channel.article_count),
        _ => format!("статей {}", channel.article_count),
    };
    let meta = gtk::Label::new(Some(&meta_text));
    meta.add_css_class("caption");
    meta.add_css_class("dim-label");
    meta.set_xalign(0.0);

    let head_text = gtk::Box::new(gtk::Orientation::Vertical, 3);
    head_text.set_hexpand(true);
    head_text.set_valign(gtk::Align::Center);
    head_text.append(&title_row);
    head_text.append(&meta);

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    top.append(&avatar);
    top.append(&head_text);
    if channel.is_subscribed {
        let subscribed = gtk::Label::new(Some("Подписан"));
        subscribed.add_css_class("sub-pill");
        subscribed.set_valign(gtk::Align::Start);
        top.append(&subscribed);
    }

    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.append(&top);

    let desc_collapsed: String = channel
        .description
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if !desc_collapsed.is_empty() {
        let desc = gtk::Label::new(Some(&desc_collapsed));
        desc.add_css_class("caption");
        desc.add_css_class("dim-label");
        desc.set_xalign(0.0);
        desc.set_wrap(true);
        desc.set_lines(2);
        desc.set_ellipsize(gtk::pango::EllipsizeMode::End);
        body.append(&desc);
    }

    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.add_css_class("card");
    button.add_css_class("grid-card");
    button.set_child(Some(&body));
    button.connect_clicked({
        let on_open = on_open.clone();
        let id = channel.id;
        move |_| on_open(id)
    });
    button.upcast()
}

/// Список каналов в виде 2-колоночной сетки карточек с фильтром и созданием новых.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let only_subscribed = Rc::new(Cell::new(false));

    let tab_all = gtk::Button::with_label("Все каналы");
    tab_all.add_css_class("flat");
    tab_all.add_css_class("segmented-btn");
    tab_all.add_css_class("segmented-btn-active");
    let tab_sub = gtk::Button::with_label("Мои подписки");
    tab_sub.add_css_class("flat");
    tab_sub.add_css_class("segmented-btn");

    let filter_bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    filter_bar.add_css_class("segmented-bar");
    filter_bar.append(&tab_all);
    filter_bar.append(&tab_sub);

    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);

    let refresh = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Обновить")
        .valign(gtk::Align::Center)
        .build();

    let create = gtk::Button::with_label("Создать канал");
    create.add_css_class("pill");
    create.add_css_class("suggested-action");
    create.set_valign(gtk::Align::Center);
    create.set_visible(state.is_authed());

    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    toolbar.set_margin_top(12);
    toolbar.set_margin_start(16);
    toolbar.set_margin_end(16);
    toolbar.append(&filter_bar);
    toolbar.append(&spacer);
    toolbar.append(&refresh);
    toolbar.append(&create);

    let grid = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(2)
        .row_spacing(12)
        .column_spacing(12)
        .homogeneous(true)
        .margin_start(16)
        .margin_end(16)
        .margin_top(8)
        .build();

    let more = gtk::Button::with_label("Показать ещё");
    more.add_css_class("pill");
    more.set_halign(gtk::Align::Center);
    more.set_visible(false);
    let status = gtk::Label::new(None);
    status.add_css_class("dim-label");
    status.set_wrap(true);
    let retry = gtk::Button::with_label("Повторить");
    retry.add_css_class("pill");
    retry.set_halign(gtk::Align::Center);
    retry.set_visible(false);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.set_margin_bottom(24);
    content.append(&toolbar);
    content.append(&grid);
    content.append(&more);
    content.append(&status);
    content.append(&retry);
    let clamp = adw::Clamp::builder()
        .maximum_size(1080)
        .tightening_threshold(680)
        .child(&content)
        .build();
    let scroller = gtk::ScrolledWindow::builder()
        .child(&clamp)
        .vexpand(true)
        .build();

    let current_page = Rc::new(Cell::new(0u32));
    let total_pages = Rc::new(Cell::new(0i32));
    let loading = Rc::new(Cell::new(false));
    let generation = Rc::new(Cell::new(0u64));

    let load: Rc<dyn Fn(u32)> = {
        let state = state.clone();
        let grid = grid.clone();
        let more = more.clone();
        let status = status.clone();
        let retry = retry.clone();
        let current_page = current_page.clone();
        let total_pages = total_pages.clone();
        let loading = loading.clone();
        let generation = generation.clone();
        let only_subscribed = only_subscribed.clone();
        let on_open = on_open.clone();
        Rc::new(move |page: u32| {
            if page != 0 && loading.get() {
                return;
            }
            let sub_only = only_subscribed.get();
            if sub_only && !state.is_authed() {
                generation.set(generation.get().wrapping_add(1));
                while let Some(child) = grid.first_child() {
                    grid.remove(&child);
                }
                more.set_visible(false);
                retry.set_visible(false);
                status.remove_css_class("error");
                status.add_css_class("dim-label");
                status.set_text("Войдите в аккаунт, чтобы видеть подписки");
                loading.set(false);
                return;
            }
            let expected_gen = if page == 0 {
                let next = generation.get().wrapping_add(1);
                generation.set(next);
                while let Some(child) = grid.first_child() {
                    grid.remove(&child);
                }
                more.set_visible(false);
                retry.set_visible(false);
                status.remove_css_class("error");
                status.add_css_class("dim-label");
                status.set_text("Загрузка…");
                next
            } else {
                generation.get()
            };
            loading.set(true);
            more.set_sensitive(false);
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => fetch_channels(&client, page, sub_only).await,
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let grid = grid.clone();
                let more = more.clone();
                let status = status.clone();
                let retry = retry.clone();
                let current_page = current_page.clone();
                let total_pages = total_pages.clone();
                let loading = loading.clone();
                let generation = generation.clone();
                let on_open = on_open.clone();
                async move {
                    let received = receiver.recv().await;
                    if generation.get() != expected_gen {
                        return;
                    }
                    loading.set(false);
                    match received {
                        Ok(Ok(response)) => {
                            current_page.set(page);
                            total_pages.set(response.total_page_count);
                            for channel in &response.content {
                                grid.insert(&channel_card(channel, &on_open), -1);
                            }
                            more.set_visible(i64::from(page) + 1 < i64::from(total_pages.get()));
                            more.set_sensitive(true);
                            retry.set_visible(false);
                            if page == 0 && response.content.is_empty() {
                                status.set_text("Каналов пока нет");
                            } else {
                                status.set_text("");
                            }
                        }
                        Ok(Err(message)) => {
                            status.add_css_class("error");
                            status.remove_css_class("dim-label");
                            status.set_text(&message);
                            retry.set_visible(page == 0);
                            more.set_sensitive(true);
                        }
                        Err(_) => {
                            retry.set_visible(page == 0);
                            more.set_sensitive(true);
                        }
                    }
                }
            });
        })
    };

    tab_all.connect_clicked({
        let tab_all = tab_all.clone();
        let tab_sub = tab_sub.clone();
        let only_subscribed = only_subscribed.clone();
        let load = load.clone();
        move |_| {
            if !only_subscribed.replace(false) {
                return;
            }
            tab_all.add_css_class("segmented-btn-active");
            tab_sub.remove_css_class("segmented-btn-active");
            load(0);
        }
    });
    tab_sub.connect_clicked({
        let tab_all = tab_all.clone();
        let tab_sub = tab_sub.clone();
        let only_subscribed = only_subscribed.clone();
        let load = load.clone();
        move |_| {
            if only_subscribed.replace(true) {
                return;
            }
            tab_sub.add_css_class("segmented-btn-active");
            tab_all.remove_css_class("segmented-btn-active");
            load(0);
        }
    });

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
    refresh.connect_clicked({
        let load = load.clone();
        move |_| load(0)
    });
    retry.connect_clicked({
        let load = load.clone();
        move |_| load(0)
    });
    more.connect_clicked({
        let load = load.clone();
        let current_page = current_page.clone();
        move |_| load(current_page.get() + 1)
    });
    let loaded_epoch: Rc<Cell<Option<u64>>> = Rc::new(Cell::new(None));
    scroller.connect_map({
        let state = state.clone();
        let load = load.clone();
        let loaded_epoch = loaded_epoch.clone();
        let create = create.clone();
        move |_| {
            create.set_visible(state.is_authed());
            let epoch = state.session_epoch();
            if loaded_epoch.get() != Some(epoch) {
                loaded_epoch.set(Some(epoch));
                load(0);
            }
        }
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
    actions.set_visible(false);
    actions.append(&edit);
    actions.append(&avatar_button);
    actions.append(&cover_button);
    actions.append(&delete);
    let status = gtk::Label::new(None);
    status.set_wrap(true);
    status.set_xalign(0.0);
    status.set_visible(false);
    let retry_detail = gtk::Button::with_label("Повторить");
    retry_detail.add_css_class("pill");
    retry_detail.set_halign(gtk::Align::Start);
    retry_detail.set_visible(false);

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
    content.append(&retry_detail);
    let page = super::style::detail_page("Канал", &content);

    let current: Rc<RefCell<Option<Channel>>> = Rc::new(RefCell::new(None));
    let load: Rc<dyn Fn()> = {
        let state = state.clone();
        let page = page.clone();
        let title = title.clone();
        let description = description.clone();
        let meta = meta.clone();
        let avatar = avatar.clone();
        let actions = actions.clone();
        let status = status.clone();
        let retry_detail = retry_detail.clone();
        let current = current.clone();
        Rc::new(move || {
            retry_detail.set_visible(false);
            set_detail_status(&status, "Загрузка…", false);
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
                let state = state.clone();
                let page = page.clone();
                let title = title.clone();
                let description = description.clone();
                let meta = meta.clone();
                let avatar = avatar.clone();
                let actions = actions.clone();
                let status = status.clone();
                let retry_detail = retry_detail.clone();
                let current = current.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(response)) => match response.channel {
                            Some(channel) => {
                                page.set_title(&channel.title);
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
                                if !channel.avatar.is_empty() {
                                    let weak = avatar.downgrade();
                                    images::load_texture(&channel.avatar, 128, 128, move |tex| {
                                        if let Some(av) = weak.upgrade() {
                                            av.set_custom_image(Some(&tex));
                                        }
                                    });
                                }
                                let can_manage = state.is_authed() && channel.permission > 0;
                                actions.set_visible(can_manage);
                                *current.borrow_mut() = Some(channel);
                                set_detail_status(&status, "", false);
                            }
                            None => {
                                actions.set_visible(false);
                                title.set_text("Канал недоступен");
                                set_detail_status(&status, "", false);
                            }
                        },
                        Ok(Err(message)) => {
                            set_detail_status(&status, &message, true);
                            retry_detail.set_visible(true);
                        }
                        Err(_) => {
                            set_detail_status(&status, "Загрузка отменена", true);
                            retry_detail.set_visible(true);
                        }
                    }
                }
            });
        })
    };

    retry_detail.connect_clicked({
        let load = load.clone();
        move |_| load()
    });

    edit.connect_clicked({
        let state = state.clone();
        let page = page.clone();
        let current = current.clone();
        let load = load.clone();
        move |_| {
            let Some(channel) = current.borrow().clone() else {
                return;
            };
            let dialog = editor(&state, Some(channel), load.clone());
            dialog.present(Some(&page));
        }
    });
    delete.connect_clicked({
        let state = state.clone();
        let status = status.clone();
        let actions = actions.clone();
        move |btn| {
            let state = state.clone();
            let status = status.clone();
            let actions = actions.clone();
            style::confirm_destructive(
                btn,
                "Удалить канал?",
                "Канал и его публикации станут недоступны. Это действие нельзя отменить.",
                "Удалить",
                true,
                move || {
                    actions.set_sensitive(false);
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
                        let actions = actions.clone();
                        async move {
                            match receiver.recv().await {
                                Ok(Ok(())) => {
                                    actions.set_visible(false);
                                    set_detail_status(&status, "Канал удалён", false);
                                }
                                Ok(Err(message)) => {
                                    actions.set_sensitive(true);
                                    set_detail_status(&status, &message, true);
                                }
                                Err(_) => {
                                    actions.set_sensitive(true);
                                }
                            }
                        }
                    });
                },
            );
        }
    });

    avatar_button.connect_clicked({
        let state = state.clone();
        let status = status.clone();
        let reload: Rc<dyn Fn()> = Rc::new({
            let load = load.clone();
            move || load()
        });
        move |btn| choose_and_upload(&state, id, false, btn, &status, &reload)
    });
    cover_button.connect_clicked({
        let state = state.clone();
        let status = status.clone();
        let reload: Rc<dyn Fn()> = Rc::new({
            let load = load.clone();
            move || load()
        });
        move |btn| choose_and_upload(&state, id, true, btn, &status, &reload)
    });

    load();
    page
}

/// Выбор файла изображения и загрузка аватара/обложки канала.
fn choose_and_upload(
    state: &AppState,
    channel_id: i64,
    is_cover: bool,
    trigger: &gtk::Button,
    status: &gtk::Label,
    reload: &Rc<dyn Fn()>,
) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Изображения"));
    filter.add_mime_type("image/*");
    let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);

    let dialog = gtk::FileDialog::builder()
        .title(if is_cover {
            "Обложка канала"
        } else {
            "Аватар канала"
        })
        .filters(&filters)
        .build();
    let window = trigger.root().and_downcast::<gtk::Window>();
    let state = state.clone();
    let trigger = trigger.clone();
    let status = status.clone();
    let reload = reload.clone();
    dialog.open(
        window.as_ref(),
        None::<&gtk::gio::Cancellable>,
        move |result| {
            let Ok(file) = result else {
                return;
            };
            let Some(path) = file.path() else {
                set_detail_status(&status, "Нет пути к файлу", true);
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
            trigger.set_sensitive(false);
            set_detail_status(&status, "Загрузка изображения…", false);
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = async {
                    let meta = tokio::fs::metadata(&path)
                        .await
                        .map_err(|_| "Не удалось прочитать файл".to_owned())?;
                    if meta.len() > MAX_UPLOAD_BYTES {
                        return Err("Файл слишком большой (максимум 10 МБ)".to_owned());
                    }
                    let bytes = tokio::fs::read(&path)
                        .await
                        .map_err(|_| "Не удалось прочитать файл".to_owned())?;
                    let client = client.map_err(|error| error.to_string())?;
                    let api = ChannelApi::new(&client);
                    let upload = if is_cover {
                        api.cover_upload(channel_id, &file_name, &mime, bytes).await
                    } else {
                        api.avatar_upload(channel_id, &file_name, &mime, bytes)
                            .await
                    };
                    upload.map(|_| ()).map_err(|error| error.to_string())
                }
                .await;
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let trigger = trigger.clone();
                let status = status.clone();
                let reload = reload.clone();
                async move {
                    trigger.set_sensitive(true);
                    match receiver.recv().await {
                        Ok(Ok(())) => {
                            set_detail_status(&status, "Изображение загружено", false);
                            reload();
                        }
                        Ok(Err(message)) => set_detail_status(&status, &message, true),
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
        commenting.set_active(item.is_commenting_enabled);
        suggestion.set_active(item.is_article_suggestion_enabled);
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
        move |btn| {
            let title_text = title.text().to_string();
            if title_text.trim().is_empty() {
                error.set_text("Введите название");
                return;
            }
            btn.set_sensitive(false);
            error.set_text("");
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
                let btn = btn.clone();
                let dialog = dialog.clone();
                let on_saved = on_saved.clone();
                let error = error.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(())) => {
                            dialog.close();
                            on_saved();
                        }
                        Ok(Err(message)) => {
                            btn.set_sensitive(true);
                            error.set_text(&message);
                        }
                        Err(_) => btn.set_sensitive(true),
                    }
                }
            });
        }
    });

    dialog
}
