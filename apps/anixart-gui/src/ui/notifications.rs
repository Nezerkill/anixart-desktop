use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::NotificationApi;
use anixart_api::models::NotificationItem;
use libadwaita as adw;

use crate::{runtime, state::AppState};

fn formatted_time(timestamp: i64) -> String {
    if timestamp <= 0 {
        return String::new();
    }
    glib::DateTime::from_unix_local(timestamp)
        .ok()
        .and_then(|date| date.format("%d.%m.%Y %H:%M").ok())
        .map(|text| text.to_string())
        .unwrap_or_default()
}

fn notification_row(
    item: &NotificationItem,
    popover: &gtk::Popover,
    on_open: &Rc<dyn Fn(i64)>,
) -> gtk::Widget {
    let row = gtk::ListBoxRow::new();
    let release_id = item.release_id();
    row.set_activatable(release_id.is_some());

    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.set_margin_top(9);
    content.set_margin_bottom(9);
    content.set_margin_start(12);
    content.set_margin_end(12);

    if item.is_new {
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.add_css_class("stat-dot");
        dot.add_css_class("dot-watching");
        dot.set_valign(gtk::Align::Center);
        content.append(&dot);
    }

    let text = gtk::Box::new(gtk::Orientation::Vertical, 3);
    text.set_hexpand(true);
    let title = gtk::Label::new(Some(item.title()));
    title.set_xalign(0.0);
    title.set_wrap(true);
    if item.is_new {
        title.add_css_class("heading");
    }
    text.append(&title);

    let time_str = formatted_time(item.timestamp);
    if !time_str.is_empty() {
        let time = gtk::Label::new(Some(&time_str));
        time.add_css_class("caption");
        time.add_css_class("dim-label");
        time.set_xalign(0.0);
        text.append(&time);
    }
    content.append(&text);

    if let Some(rid) = release_id {
        let open = gtk::Button::builder()
            .icon_name("go-next-symbolic")
            .tooltip_text("Открыть релиз")
            .valign(gtk::Align::Center)
            .build();
        open.add_css_class("flat");
        open.connect_clicked({
            let on_open = on_open.clone();
            let popover = popover.clone();
            move |_| {
                popover.popdown();
                on_open(rid);
            }
        });
        content.append(&open);
        row.set_widget_name(&rid.to_string());
    }

    row.set_child(Some(&content));
    row.upcast()
}

/// Кнопка уведомлений в шапке окна: открывает выпадающий поповер поверх контента.
/// Возвращает виджет кнопки (с бейджем) и сам `Label` бейджа для обновления из фонового опроса.
pub fn button(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> (gtk::Widget, gtk::Label) {
    let header_title = gtk::Label::new(Some("Уведомления"));
    header_title.add_css_class("heading");
    header_title.set_xalign(0.0);
    header_title.set_hexpand(true);

    let read_all = gtk::Button::with_label("Прочитать все");
    read_all.add_css_class("flat");
    read_all.add_css_class("caption");
    read_all.set_visible(false);

    let top_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    top_bar.append(&header_title);
    top_bar.append(&read_all);

    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_visible(false);

    let more = gtk::Button::with_label("Показать ещё");
    more.add_css_class("pill");
    more.set_halign(gtk::Align::Center);
    more.set_margin_top(6);
    more.set_visible(false);

    let empty_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    empty_box.set_margin_top(24);
    empty_box.set_margin_bottom(24);
    empty_box.set_halign(gtk::Align::Center);
    let empty_icon = gtk::Image::from_icon_name("alarm-symbolic");
    empty_icon.set_pixel_size(32);
    empty_icon.add_css_class("dim-label");
    let status = gtk::Label::new(Some("Новых уведомлений нет"));
    status.add_css_class("dim-label");
    status.set_wrap(true);
    empty_box.append(&empty_icon);
    empty_box.append(&status);

    let err_label = gtk::Label::new(None);
    err_label.add_css_class("error");
    err_label.add_css_class("caption");
    err_label.set_wrap(true);
    err_label.set_visible(false);

    let inner = gtk::Box::new(gtk::Orientation::Vertical, 8);
    inner.append(&list);
    inner.append(&more);
    inner.append(&err_label);
    inner.append(&empty_box);

    let scroller = gtk::ScrolledWindow::builder()
        .child(&inner)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(420)
        .build();

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_width_request(380);
    body.set_margin_top(8);
    body.set_margin_bottom(8);
    body.set_margin_start(8);
    body.set_margin_end(8);
    body.append(&top_bar);
    body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    body.append(&scroller);

    let popover = gtk::Popover::builder()
        .child(&body)
        .autohide(true)
        .has_arrow(true)
        .build();

    list.connect_row_activated({
        let on_open = on_open.clone();
        let popover = popover.clone();
        move |_, row| {
            if let Ok(id) = row.widget_name().parse::<i64>() {
                popover.popdown();
                on_open(id);
            }
        }
    });

    let badge = gtk::Label::new(None);
    badge.add_css_class("notif-badge");
    badge.set_halign(gtk::Align::End);
    badge.set_valign(gtk::Align::Start);
    badge.set_can_target(false);
    badge.set_visible(false);

    let current_page = Rc::new(Cell::new(0u32));
    let total_pages = Rc::new(Cell::new(0i32));
    let loading = Rc::new(Cell::new(false));
    let load_gen = Rc::new(Cell::new(0u64));

    let load: Rc<dyn Fn(u32)> = {
        let state = state.clone();
        let list = list.clone();
        let more = more.clone();
        let read_all = read_all.clone();
        let err_label = err_label.clone();
        let empty_box = empty_box.clone();
        let status = status.clone();
        let current_page = current_page.clone();
        let total_pages = total_pages.clone();
        let loading = loading.clone();
        let load_gen = load_gen.clone();
        let popover = popover.clone();
        let on_open = on_open.clone();
        Rc::new(move |page: u32| {
            if !state.is_authed() {
                load_gen.set(load_gen.get().wrapping_add(1));
                while let Some(child) = list.first_child() {
                    list.remove(&child);
                }
                list.set_visible(false);
                more.set_visible(false);
                read_all.set_visible(false);
                err_label.set_visible(false);
                status.set_text("Войдите в аккаунт, чтобы видеть уведомления");
                empty_box.set_visible(true);
                loading.set(false);
                return;
            }
            if page != 0 && loading.get() {
                return;
            }
            let expected_gen = if page == 0 {
                let next = load_gen.get().wrapping_add(1);
                load_gen.set(next);
                while let Some(child) = list.first_child() {
                    list.remove(&child);
                }
                list.set_visible(false);
                more.set_visible(false);
                read_all.set_visible(false);
                status.set_text("Загрузка…");
                empty_box.set_visible(true);
                next
            } else {
                load_gen.get()
            };
            let epoch = state.session_epoch();
            err_label.set_visible(false);
            loading.set(true);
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
                let state = state.clone();
                let list = list.clone();
                let more = more.clone();
                let read_all = read_all.clone();
                let err_label = err_label.clone();
                let empty_box = empty_box.clone();
                let status = status.clone();
                let current_page = current_page.clone();
                let total_pages = total_pages.clone();
                let loading = loading.clone();
                let load_gen = load_gen.clone();
                let popover = popover.clone();
                let on_open = on_open.clone();
                async move {
                    let received = receiver.recv().await;
                    if load_gen.get() != expected_gen || state.session_epoch() != epoch {
                        return;
                    }
                    loading.set(false);
                    match received {
                        Ok(Ok(response)) => {
                            current_page.set(page);
                            total_pages.set(response.total_page_count);
                            for item in &response.content {
                                list.append(&notification_row(item, &popover, &on_open));
                            }
                            let has_items = list.first_child().is_some();
                            list.set_visible(has_items);
                            read_all.set_visible(has_items);
                            empty_box.set_visible(!has_items);
                            if !has_items {
                                status.set_text("Уведомлений пока нет");
                            }
                            more.set_visible(i64::from(page) + 1 < i64::from(total_pages.get()));
                            more.set_sensitive(true);
                        }
                        Ok(Err(message)) => {
                            if page == 0 {
                                status.set_text(&message);
                                empty_box.set_visible(true);
                            } else {
                                err_label.set_text(&message);
                                err_label.set_visible(true);
                            }
                            more.set_sensitive(true);
                        }
                        Err(_) => {
                            more.set_sensitive(true);
                        }
                    }
                }
            });
        })
    };

    read_all.connect_clicked({
        let state = state.clone();
        let err_label = err_label.clone();
        let badge = badge.clone();
        let load = load.clone();
        move |btn| {
            if !state.is_authed() {
                return;
            }
            btn.set_sensitive(false);
            err_label.set_visible(false);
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
                let btn = btn.clone();
                let err_label = err_label.clone();
                let badge = badge.clone();
                let load = load.clone();
                async move {
                    btn.set_sensitive(true);
                    match receiver.recv().await {
                        Ok(Ok(())) => {
                            badge.set_visible(false);
                            load(0);
                        }
                        Ok(Err(message)) => {
                            err_label.set_text(&message);
                            err_label.set_visible(true);
                        }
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

    popover.connect_show(move |_| load(0));

    let menu_btn = gtk::MenuButton::builder()
        .icon_name("alarm-symbolic")
        .tooltip_text("Уведомления")
        .popover(&popover)
        .build();

    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&menu_btn));
    overlay.add_overlay(&badge);
    (overlay.upcast(), badge)
}
