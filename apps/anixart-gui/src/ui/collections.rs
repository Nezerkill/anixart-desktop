use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::{CollectionApi, CollectionMyApi};
use anixart_api::models::{Collection, CollectionCreateEditRequest, PageableResponse};
use anixart_api::ApiClient;
use libadwaita as adw;

use crate::{images, runtime, state::AppState};

async fn fetch_collections(
    client: &ApiClient,
    page: u32,
) -> Result<PageableResponse<Collection>, String> {
    CollectionApi::new(client)
        .collections(page)
        .await
        .map_err(|error| error.to_string())
}

fn collection_card(collection: &Collection, on_open: &Rc<dyn Fn(i64)>) -> gtk::Widget {
    let banner = gtk::Overlay::new();
    let placeholder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    placeholder.set_size_request(-1, 132);
    placeholder.add_css_class("collection-banner");
    let folder_icon = gtk::Image::from_icon_name("folder-symbolic");
    folder_icon.set_pixel_size(32);
    folder_icon.add_css_class("dim-label");
    folder_icon.set_valign(gtk::Align::Center);
    folder_icon.set_halign(gtk::Align::Center);
    folder_icon.set_vexpand(true);
    placeholder.append(&folder_icon);
    banner.set_child(Some(&placeholder));

    if !collection.image.is_empty() {
        let cover = gtk::Picture::new();
        cover.set_size_request(-1, 132);
        cover.set_content_fit(gtk::ContentFit::Cover);
        cover.set_overflow(gtk::Overflow::Hidden);
        cover.add_css_class("poster-rounded");
        images::load_sized(&collection.image, &cover, 360, 140);
        banner.add_overlay(&cover);
    }

    let title = gtk::Label::new(Some(&collection.title));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    title.set_wrap(true);
    title.set_lines(2);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);

    let desc_collapsed: String = collection
        .description
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.set_vexpand(true);
    body.append(&banner);
    body.append(&title);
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

    let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    body.append(&spacer);

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let author_text = collection
        .creator
        .as_ref()
        .map(|c| c.login.trim())
        .filter(|s| !s.is_empty())
        .map(|login| format!("@{login}"))
        .unwrap_or_default();
    let author = gtk::Label::new(Some(&author_text));
    author.add_css_class("caption");
    author.add_css_class("dim-label");
    author.set_xalign(0.0);
    author.set_hexpand(true);
    author.set_ellipsize(gtk::pango::EllipsizeMode::End);
    footer.append(&author);

    let mut counts = Vec::new();
    if collection.favorites_count > 0 {
        counts.push(format!("♥ {}", collection.favorites_count));
    }
    if collection.comment_count > 0 {
        counts.push(format!("💬 {}", collection.comment_count));
    }
    if !counts.is_empty() {
        let stats = gtk::Label::new(Some(&counts.join(" · ")));
        stats.add_css_class("caption");
        stats.add_css_class("dim-label");
        footer.append(&stats);
    }
    body.append(&footer);

    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.add_css_class("card");
    button.add_css_class("grid-card");
    button.set_child(Some(&body));
    button.connect_clicked({
        let on_open = on_open.clone();
        let id = collection.id;
        move |_| on_open(id)
    });
    button.upcast()
}

/// Список всех коллекций в виде десктопной сетки карточек с пагинацией.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let create = gtk::Button::with_label("Создать коллекцию");
    create.add_css_class("pill");
    create.add_css_class("suggested-action");

    let heading = gtk::Label::new(Some("Подборки пользователей"));
    heading.add_css_class("title-4");
    heading.set_xalign(0.0);
    heading.set_hexpand(true);

    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    toolbar.set_margin_top(12);
    toolbar.set_margin_start(16);
    toolbar.set_margin_end(16);
    toolbar.append(&heading);
    toolbar.append(&create);

    let grid = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(3)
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

    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.set_margin_bottom(24);
    content.append(&toolbar);
    content.append(&grid);
    content.append(&more);
    content.append(&status);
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

    let load: Rc<dyn Fn(u32)> = {
        let state = state.clone();
        let grid = grid.clone();
        let more = more.clone();
        let status = status.clone();
        let current_page = current_page.clone();
        let total_pages = total_pages.clone();
        let loading = loading.clone();
        let on_open = on_open.clone();
        Rc::new(move |page: u32| {
            if loading.replace(true) {
                return;
            }
            if page == 0 {
                while let Some(child) = grid.first_child() {
                    grid.remove(&child);
                }
                status.set_text("Загрузка…");
            }
            more.set_sensitive(false);
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => fetch_collections(&client, page).await,
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let grid = grid.clone();
                let more = more.clone();
                let status = status.clone();
                let current_page = current_page.clone();
                let total_pages = total_pages.clone();
                let loading = loading.clone();
                let on_open = on_open.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(response)) => {
                            current_page.set(page);
                            total_pages.set(response.total_page_count);
                            for collection in &response.content {
                                grid.insert(&collection_card(collection, &on_open), -1);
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
    let loaded_once = Rc::new(Cell::new(false));
    scroller.connect_map({
        let load = load.clone();
        let loaded_once = loaded_once.clone();
        move |_| {
            if !loaded_once.replace(true) {
                load(0);
            }
        }
    });

    scroller.upcast()
}

/// Страница коллекции: описание, релизы и редактор.
pub fn detail(state: &AppState, id: i64, on_open_release: Rc<dyn Fn(i64)>) -> adw::NavigationPage {
    let title = gtk::Label::new(Some("Коллекция"));
    title.add_css_class("title-1");
    title.set_xalign(0.0);
    title.set_wrap(true);
    let description = gtk::Label::new(None);
    description.set_xalign(0.0);
    description.set_wrap(true);
    let edit = gtk::Button::with_label("Редактировать");
    edit.add_css_class("pill");
    edit.set_halign(gtk::Align::Start);

    let releases = gtk::ListBox::new();
    releases.set_selection_mode(gtk::SelectionMode::None);
    releases.connect_row_activated(move |_, row| {
        if let Ok(id) = row.widget_name().parse() {
            on_open_release(id);
        }
    });

    let status = gtk::Label::new(None);
    status.set_wrap(true);
    status.set_xalign(0.0);
    status.add_css_class("error");

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.append(&title);
    content.append(&description);
    content.append(&edit);
    content.append(&releases);
    content.append(&status);
    let page = super::style::detail_page("Коллекция", &content);

    let current: Rc<RefCell<Option<Collection>>> = Rc::new(RefCell::new(None));
    let load: Rc<dyn Fn()> = {
        let state = state.clone();
        let title = title.clone();
        let description = description.clone();
        let releases = releases.clone();
        let status = status.clone();
        let current = current.clone();
        Rc::new(move || {
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => CollectionApi::new(&client)
                        .collection(id)
                        .await
                        .map_err(|error| error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let title = title.clone();
                let description = description.clone();
                let releases = releases.clone();
                let status = status.clone();
                let current = current.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(response)) => match response.collection {
                            Some(collection) => {
                                title.set_text(&collection.title);
                                description.set_text(&collection.description);
                                while let Some(child) = releases.first_child() {
                                    releases.remove(&child);
                                }
                                for release in &collection.releases {
                                    let row = gtk::ListBoxRow::new();
                                    let label = gtk::Label::new(Some(release.title_ru.as_str()));
                                    label.set_xalign(0.0);
                                    label.set_margin_top(6);
                                    label.set_margin_bottom(6);
                                    label.set_margin_start(12);
                                    label.set_margin_end(12);
                                    row.set_child(Some(&label));
                                    row.set_widget_name(&release.id.to_string());
                                    releases.append(&row);
                                }
                                *current.borrow_mut() = Some(collection);
                                status.set_text("");
                            }
                            None => title.set_text("Коллекция недоступна"),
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
            let collection = current.borrow().clone();
            let dialog = editor(&state, collection, load.clone());
            dialog.present(Some(&page));
        }
    });

    load();
    page
}

/// Диалог создания/редактирования коллекции.
pub fn editor(
    state: &AppState,
    collection: Option<Collection>,
    on_saved: Rc<dyn Fn()>,
) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title("Коллекция")
        .content_width(420)
        .build();

    let title = gtk::Entry::builder().placeholder_text("Название").build();
    let description = gtk::Entry::builder().placeholder_text("Описание").build();
    let releases = gtk::Entry::builder()
        .placeholder_text("ID релизов через запятую")
        .build();
    let private = gtk::Switch::new();
    private.set_active(false);

    let collection_id = collection.as_ref().map(|item| item.id);
    if let Some(item) = &collection {
        title.set_text(&item.title);
        description.set_text(&item.description);
        private.set_active(item.is_private);
        releases.set_text(
            &item
                .releases
                .iter()
                .map(|release| release.id.to_string())
                .collect::<Vec<_>>()
                .join(", "),
        );
    }

    let private_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let private_label = gtk::Label::new(Some("Приватная"));
    private_label.set_hexpand(true);
    private_label.set_xalign(0.0);
    private_row.append(&private_label);
    private_row.append(&private);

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
    content.append(&releases);
    content.append(&private_row);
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
        let releases = releases.clone();
        let private = private.clone();
        move |_| {
            let title_text = title.text().to_string();
            if title_text.trim().is_empty() {
                error.set_text("Введите название");
                return;
            }
            let release_ids: Vec<i64> = releases
                .text()
                .split(',')
                .filter_map(|part| part.trim().parse().ok())
                .collect();
            let request = CollectionCreateEditRequest {
                title: title_text,
                description: description.text().to_string(),
                is_private: private.is_active(),
                releases: release_ids,
            };
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => {
                        let api = CollectionMyApi::new(&client);
                        match collection_id {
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
