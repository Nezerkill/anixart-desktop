use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::NotificationApi;
use anixart_api::models::NotificationItem;
use libadwaita as adw;

use crate::{runtime, state::AppState};

fn formatted_time(timestamp: i64) -> String {
    glib::DateTime::from_unix_local(timestamp)
        .ok()
        .and_then(|date| date.format("%d.%m.%Y %H:%M").ok())
        .map(|text| text.to_string())
        .unwrap_or_default()
}

fn notification_row(item: &NotificationItem, on_open: &Rc<dyn Fn(i64)>) -> gtk::Widget {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.set_margin_top(8);
    content.set_margin_bottom(8);
    content.set_margin_start(12);
    content.set_margin_end(12);

    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    let title = gtk::Label::new(Some(item.title()));
    title.set_xalign(0.0);
    if item.is_new {
        title.add_css_class("heading");
    }
    let time = gtk::Label::new(Some(&formatted_time(item.timestamp)));
    time.add_css_class("caption");
    time.set_xalign(0.0);
    text.append(&title);
    text.append(&time);
    content.append(&text);

    if let Some(release_id) = item.release_id() {
        let open = gtk::Button::with_label("Открыть");
        open.add_css_class("flat");
        open.connect_clicked({
            let on_open = on_open.clone();
            move |_| on_open(release_id)
        });
        content.append(&open);
    }

    row.set_child(Some(&content));
    row.upcast()
}

/// Вкладка «Уведомления»: список, отметка прочитанными, переход к релизу.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_margin_start(12);
    list.set_margin_end(12);

    let read_all = gtk::Button::with_label("Прочитать все");
    read_all.add_css_class("pill");
    read_all.set_halign(gtk::Align::Center);
    let more = gtk::Button::with_label("Показать ещё");
    more.add_css_class("pill");
    more.set_halign(gtk::Align::Center);
    more.set_visible(false);
    let status = gtk::Label::new(None);
    status.set_wrap(true);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.append(&read_all);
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
        let on_open = on_open.clone();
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
                    Ok(client) => NotificationApi::new(&client)
                        .all(page)
                        .await
                        .map_err(|error| error.to_string()),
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
                let on_open = on_open.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(response)) => {
                            current_page.set(page);
                            total_pages.set(response.total_page_count);
                            for item in &response.content {
                                list.append(&notification_row(item, &on_open));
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

    read_all.connect_clicked({
        let state = state.clone();
        let status = status.clone();
        let load = load.clone();
        move |_| {
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => NotificationApi::new(&client)
                        .mark_read()
                        .await
                        .map(|_| ())
                        .map_err(|error| error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let status = status.clone();
                let load = load.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(())) => load(0),
                        Ok(Err(message)) => status.set_text(&message),
                        Err(_) => {}
                    }
                }
            });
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
