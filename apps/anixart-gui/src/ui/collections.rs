use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::{CollectionApi, CollectionMyApi};
use anixart_api::models::{Collection, CollectionCreateEditRequest, PageableResponse};
use anixart_api::ApiClient;
use libadwaita as adw;

use crate::{runtime, state::AppState};

async fn fetch_collections(
    client: &ApiClient,
    page: u32,
) -> Result<PageableResponse<Collection>, String> {
    CollectionApi::new(client)
        .collections(page)
        .await
        .map_err(|error| error.to_string())
}

/// Список всех коллекций с пагинацией.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    list.set_margin_start(12);
    list.set_margin_end(12);
    list.set_margin_top(8);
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
                    Ok(client) => fetch_collections(&client, page).await,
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
                            for collection in response.content {
                                let row = gtk::ListBoxRow::new();
                                let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                                line.set_margin_top(8);
                                line.set_margin_bottom(8);
                                line.set_margin_start(12);
                                line.set_margin_end(12);
                                let label = gtk::Label::new(Some(&format!(
                                    "{} · релизов {}",
                                    collection.title,
                                    collection.releases.len()
                                )));
                                label.set_xalign(0.0);
                                label.set_hexpand(true);
                                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                                line.append(&label);
                                row.set_child(Some(&line));
                                row.set_widget_name(&collection.id.to_string());
                                list.append(&row);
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
    let scroller = gtk::ScrolledWindow::builder()
        .child(&content)
        .vexpand(true)
        .build();
    let page = adw::NavigationPage::builder()
        .title("Коллекция")
        .child(&scroller)
        .build();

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
