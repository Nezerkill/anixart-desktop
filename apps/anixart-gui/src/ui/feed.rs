use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::FeedApi;
use anixart_api::models::{Article, PageableResponse};
use anixart_api::ApiClient;
use libadwaita as adw;

use crate::{runtime, state::AppState};

#[derive(Clone, Copy)]
enum Kind {
    My,
    Latest,
}

async fn fetch(
    kind: Kind,
    client: &ApiClient,
    page: u32,
) -> Result<PageableResponse<Article>, String> {
    let result = match kind {
        Kind::My => FeedApi::new(client).feed(page, None, 0).await,
        Kind::Latest => FeedApi::new(client).latest_articles(page).await,
    };
    result.map_err(|error| error.to_string())
}

fn article_row(article: &Article, on_open: &Rc<dyn Fn(i64)>) -> gtk::Widget {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_top(10);
    content.set_margin_bottom(10);
    content.set_margin_start(12);
    content.set_margin_end(12);

    let author = article
        .author
        .as_ref()
        .map(|author| author.login.as_str())
        .unwrap_or("неизвестно");
    let channel = article
        .channel
        .as_ref()
        .map(|channel| channel.title.as_str())
        .unwrap_or("");
    let header_text = if channel.is_empty() {
        format!("@{author}")
    } else {
        format!("@{author} · {channel}")
    };
    let header = gtk::Label::new(Some(&header_text));
    header.add_css_class("caption-heading");
    header.set_xalign(0.0);

    let text = article
        .payload
        .as_ref()
        .map(|payload| payload.preview(600))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "Без текста".to_owned());
    let body = gtk::Label::new(Some(&text));
    body.set_wrap(true);
    body.set_xalign(0.0);
    body.set_selectable(true);

    let meta = gtk::Label::new(Some(&format!(
        "♥ {} · 💬 {} · репостов {}",
        article.vote_count, article.comment_count, article.repost_count
    )));
    meta.add_css_class("caption");
    meta.set_xalign(0.0);

    content.append(&header);
    content.append(&body);
    content.append(&meta);
    row.set_child(Some(&content));
    row.set_widget_name(&article.id.to_string());
    row.set_activatable(true);
    row.connect_activate({
        let on_open = on_open.clone();
        let id = article.id;
        move |_| on_open(id)
    });
    row.upcast()
}

fn tab(state: &AppState, kind: Kind, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_margin_start(12);
    list.set_margin_end(12);
    list.set_margin_bottom(12);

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
                    Ok(client) => fetch(kind, &client, page).await,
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
                            for article in &response.content {
                                list.append(&article_row(article, &on_open));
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

/// Вкладка «Лента»: персональная и глобальная лента статей.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let stack = gtk::Stack::new();
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    switcher.set_margin_top(8);
    switcher.set_margin_bottom(8);
    stack.add_titled(
        &tab(state, Kind::My, on_open.clone()),
        Some("my"),
        "Моя лента",
    );
    stack.add_titled(
        &tab(state, Kind::Latest, on_open),
        Some("latest"),
        "Последнее",
    );

    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    container.append(&switcher);
    container.append(&stack);
    container.upcast()
}
