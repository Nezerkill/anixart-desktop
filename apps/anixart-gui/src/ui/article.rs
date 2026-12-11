use adw::prelude::*;
use anixart_api::endpoints::ArticleApi;
use anixart_api::models::{Article, ArticleData};
use libadwaita as adw;

use crate::{images, runtime, state::AppState};

fn article_title(article: &Article) -> String {
    if let Some(payload) = &article.payload {
        for block in &payload.blocks {
            if let ArticleData::Header(header) = block.typed() {
                if !header.text.is_empty() {
                    return header.text;
                }
            }
        }
    }
    "Статья".to_owned()
}

fn append_paragraph(container: &gtk::Box, text: &str) {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_selectable(true);
    container.append(&label);
}

fn render_payload(container: &gtk::Box, article: &Article) {
    let Some(payload) = &article.payload else {
        return;
    };
    for block in &payload.blocks {
        match block.typed() {
            ArticleData::Header(data) => {
                let label = gtk::Label::new(Some(&data.text));
                label.set_xalign(0.0);
                label.set_wrap(true);
                label.add_css_class(match data.level {
                    1 => "title-1",
                    2 => "title-2",
                    _ => "title-3",
                });
                container.append(&label);
            }
            ArticleData::Paragraph(data) => append_paragraph(container, &data.text),
            ArticleData::Quote(data) => {
                let quote = gtk::Box::new(gtk::Orientation::Vertical, 4);
                quote.add_css_class("card");
                quote.set_margin_top(4);
                quote.set_margin_bottom(4);
                let text = gtk::Label::new(Some(&data.text));
                text.set_xalign(0.0);
                text.set_wrap(true);
                text.set_margin_top(8);
                text.set_margin_bottom(8);
                text.set_margin_start(12);
                text.set_margin_end(12);
                quote.append(&text);
                if !data.caption.is_empty() {
                    let caption = gtk::Label::new(Some(&data.caption));
                    caption.add_css_class("dim-label");
                    caption.set_xalign(0.0);
                    caption.set_margin_start(12);
                    caption.set_margin_bottom(8);
                    quote.append(&caption);
                }
                container.append(&quote);
            }
            ArticleData::Delimiter => {
                container.append(&gtk::Separator::new(gtk::Orientation::Horizontal))
            }
            ArticleData::List(data) => {
                for (index, item) in data.items.iter().enumerate() {
                    let prefix = if data.style == "ordered" {
                        format!("{}. ", index + 1)
                    } else {
                        "• ".to_owned()
                    };
                    append_paragraph(container, &format!("{prefix}{item}"));
                }
            }
            ArticleData::Media(data) => {
                for media in data.items {
                    if media.url.is_empty() {
                        continue;
                    }
                    let picture = gtk::Picture::new();
                    picture.set_content_fit(gtk::ContentFit::Contain);
                    picture.set_size_request(-1, 300);
                    images::load(&media.url, &picture);
                    container.append(&picture);
                }
            }
            ArticleData::Embed(data) => {
                if !data.url.is_empty() {
                    let label = if data.title.is_empty() {
                        data.url.clone()
                    } else {
                        data.title.clone()
                    };
                    container.append(&gtk::LinkButton::with_label(&data.url, &label));
                }
            }
            ArticleData::Unsupported => {}
        }
    }
}

/// Страница чтения статьи с рендером всех поддерживаемых блоков.
pub fn page(state: &AppState, id: i64) -> adw::NavigationPage {
    let heading = gtk::Label::new(Some("Загрузка…"));
    heading.add_css_class("title-1");
    heading.set_xalign(0.0);
    heading.set_wrap(true);
    let meta = gtk::Label::new(None);
    meta.add_css_class("dim-label");
    meta.set_xalign(0.0);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.append(&heading);
    content.append(&meta);

    let scroller = gtk::ScrolledWindow::builder()
        .child(&content)
        .vexpand(true)
        .build();
    let page = adw::NavigationPage::builder()
        .title("Статья")
        .child(&scroller)
        .build();

    let client = state.client();
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let result = match client {
            Ok(client) => ArticleApi::new(&client)
                .article(id)
                .await
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    glib::spawn_future_local(async move {
        match receiver.recv().await {
            Ok(Ok(response)) => match response.article {
                Some(article) => {
                    heading.set_text(&article_title(&article));
                    meta.set_text(&format!(
                        "♥ {} · 💬 {}",
                        article.vote_count, article.comment_count
                    ));
                    render_payload(&content, &article);
                }
                None => heading.set_text("Статья недоступна"),
            },
            Ok(Err(message)) => heading.set_text(&message),
            Err(_) => {}
        }
    });

    page
}
