use adw::prelude::*;
use anixart_api::endpoints::ArticleApi;
use anixart_api::models::{Article, ArticleData};
use libadwaita as adw;

use crate::ui::style;
use crate::{images, runtime, state::AppState};

fn article_title(article: &Article) -> String {
    if let Some(payload) = &article.payload {
        for block in &payload.blocks {
            if let ArticleData::Header(header) = block.typed() {
                let cleaned = style::clean_html(&header.text);
                if !cleaned.is_empty() {
                    return cleaned;
                }
            }
        }
    }
    "Статья".to_owned()
}

fn append_plain_paragraph(container: &gtk::Box, text: &str) {
    if text.is_empty() {
        return;
    }
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_selectable(true);
    container.append(&label);
}

fn append_paragraph(container: &gtk::Box, text: &str) {
    let cleaned = style::clean_html(text);
    append_plain_paragraph(container, &cleaned);
}

fn render_payload(container: &gtk::Box, article: &Article) {
    let Some(payload) = &article.payload else {
        return;
    };
    for block in &payload.blocks {
        match block.typed() {
            ArticleData::Header(data) => {
                let cleaned = style::clean_html(&data.text);
                if cleaned.is_empty() {
                    continue;
                }
                let label = gtk::Label::new(Some(&cleaned));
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
                let text = gtk::Label::new(Some(&style::clean_html(&data.text)));
                text.set_xalign(0.0);
                text.set_wrap(true);
                text.set_margin_top(10);
                text.set_margin_bottom(10);
                text.set_margin_start(14);
                text.set_margin_end(14);
                quote.append(&text);
                let caption_clean = style::clean_html(&data.caption);
                if !caption_clean.is_empty() {
                    let caption = gtk::Label::new(Some(&caption_clean));
                    caption.add_css_class("dim-label");
                    caption.set_xalign(0.0);
                    caption.set_margin_start(14);
                    caption.set_margin_bottom(10);
                    quote.append(&caption);
                }
                container.append(&quote);
            }
            ArticleData::Delimiter => {
                container.append(&gtk::Separator::new(gtk::Orientation::Horizontal))
            }
            ArticleData::List(data) => {
                for (index, item) in data.items.iter().enumerate() {
                    let cleaned = style::clean_html(item);
                    let prefix = if data.style == "ordered" {
                        format!("{}. ", index + 1)
                    } else {
                        "• ".to_owned()
                    };
                    append_plain_paragraph(container, &format!("{prefix}{cleaned}"));
                }
            }
            ArticleData::Media(data) => {
                for media in data.items {
                    if media.url.is_empty() {
                        continue;
                    }
                    let picture = gtk::Picture::new();
                    picture.set_content_fit(gtk::ContentFit::Contain);
                    picture.set_size_request(-1, 320);
                    picture.set_overflow(gtk::Overflow::Hidden);
                    picture.add_css_class("feed-media");
                    images::load(&media.url, &picture);
                    container.append(&picture);
                }
            }
            ArticleData::Embed(data) => {
                if let Ok(parsed) = url::Url::parse(data.url.trim()) {
                    if matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some() {
                        let safe_url = parsed.to_string();
                        let label_text = if data.title.trim().is_empty() {
                            safe_url.clone()
                        } else {
                            style::clean_html(&data.title)
                        };
                        let label = gtk::Label::new(Some(&label_text));
                        label.set_xalign(0.0);
                        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                        let btn = gtk::Button::new();
                        btn.add_css_class("flat");
                        btn.add_css_class("accent");
                        btn.set_halign(gtk::Align::Start);
                        btn.set_tooltip_text(Some(&safe_url));
                        btn.set_child(Some(&label));
                        btn.connect_clicked(move |_| {
                            let _ = style::open_http_url(&safe_url);
                        });
                        container.append(&btn);
                    }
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

    let error_label = gtk::Label::new(None);
    error_label.add_css_class("error");
    error_label.set_xalign(0.0);
    error_label.set_wrap(true);
    error_label.set_visible(false);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.append(&heading);
    content.append(&meta);
    content.append(&error_label);

    let page = super::style::detail_page("Статья", &content);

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
    glib::spawn_future_local({
        let page = page.clone();
        async move {
            match receiver.recv().await {
                Ok(Ok(response)) => match response.article {
                    Some(article) => {
                        let title_text = article_title(&article);
                        heading.set_text(&title_text);
                        page.set_title(&title_text);
                        meta.set_text(&format!(
                            "♥ {} · 💬 {}",
                            article.vote_count, article.comment_count
                        ));
                        render_payload(&content, &article);
                    }
                    None => heading.set_text("Статья недоступна"),
                },
                Ok(Err(message)) => {
                    heading.set_text("Не удалось загрузить статью");
                    error_label.set_text(&message);
                    error_label.set_visible(true);
                }
                Err(_) => heading.set_text("Загрузка отменена"),
            }
        }
    });

    page
}
