use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::FilterApi;
use anixart_api::models::Release;
use libadwaita as adw;

use crate::{images, runtime, state::AppState};

/// Домашняя страница: сетка релизов из `POST filter/{page}`.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let flow = gtk::FlowBox::builder()
        .max_children_per_line(8)
        .min_children_per_line(2)
        .selection_mode(gtk::SelectionMode::None)
        .row_spacing(12)
        .column_spacing(12)
        .homogeneous(true)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();

    let status = adw::StatusPage::builder()
        .title("Загрузка…")
        .icon_name("content-loading-symbolic")
        .build();

    let stack = gtk::Stack::new();
    stack.add_named(&flow, Some("grid"));
    stack.add_named(&status, Some("status"));
    let scroller = gtk::ScrolledWindow::builder()
        .child(&stack)
        .vexpand(true)
        .build();

    let loaded = Rc::new(Cell::new(false));
    scroller.connect_map({
        let state = state.clone();
        let flow = flow.clone();
        let status = status.clone();
        let stack = stack.clone();
        let loaded = loaded.clone();
        move |_| {
            if loaded.replace(true) {
                return;
            }
            fetch(
                state.clone(),
                flow.clone(),
                status.clone(),
                stack.clone(),
                on_open.clone(),
                0,
            );
        }
    });

    scroller.upcast()
}

fn fetch(
    state: AppState,
    flow: gtk::FlowBox,
    status: adw::StatusPage,
    stack: gtk::Stack,
    on_open: Rc<dyn Fn(i64)>,
    page: u32,
) {
    let client = match state.client() {
        Ok(client) => client,
        Err(error) => {
            status.set_title(&error.to_string());
            stack.set_visible_child_name("status");
            return;
        }
    };
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let result = FilterApi::new(&client)
            .filter(page, &serde_json::json!({}))
            .await
            .map_err(|error| error.to_string());
        let _ = sender.send(result).await;
    });
    glib::spawn_future_local(async move {
        match receiver.recv().await {
            Ok(Ok(response)) => {
                for release in &response.content {
                    flow.insert(&card(release, &on_open), -1);
                }
                stack.set_visible_child_name("grid");
            }
            Ok(Err(message)) => {
                status.set_title(&message);
                stack.set_visible_child_name("status");
            }
            Err(_) => {}
        }
    });
}

fn card(release: &Release, on_open: &Rc<dyn Fn(i64)>) -> gtk::Widget {
    let picture = gtk::Picture::new();
    picture.set_size_request(150, 210);
    picture.set_content_fit(gtk::ContentFit::Cover);
    images::load_sized(&release.image, &picture, 150, 210);

    let title_text = if release.title_ru.is_empty() {
        release.title_original.as_str()
    } else {
        release.title_ru.as_str()
    };
    let title = gtk::Label::new(Some(title_text));
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_max_width_chars(18);
    title.set_xalign(0.0);

    let meta = gtk::Label::new(Some(&format!("{} · {:.1}", release.year, release.grade)));
    meta.add_css_class("caption");
    meta.set_xalign(0.0);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
    content.append(&picture);
    content.append(&title);
    content.append(&meta);

    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.set_child(Some(&content));
    button.connect_clicked({
        let on_open = on_open.clone();
        let id = release.id;
        move |_| on_open(id)
    });
    button.upcast()
}
