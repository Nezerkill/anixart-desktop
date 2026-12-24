use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::FeedApi;
use anixart_api::models::{Article, ArticleData, PageableResponse};
use anixart_api::ApiClient;
use libadwaita as adw;

use crate::ui::style;
use crate::{images, runtime, state::AppState};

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

fn first_media_url(article: &Article) -> Option<String> {
    let payload = article.payload.as_ref()?;
    for block in &payload.blocks {
        if let ArticleData::Media(media) = block.typed() {
            if let Some(item) = media.items.into_iter().find(|m| !m.url.is_empty()) {
                return Some(item.url);
            }
        }
    }
    None
}

fn format_post_date(epoch: i64) -> String {
    if epoch <= 0 {
        return String::new();
    }
    glib::DateTime::from_unix_local(epoch)
        .ok()
        .and_then(|dt| dt.format("%d.%m.%Y %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(limit).collect();
    out.push('…');
    out
}

fn article_card(article: &Article, on_open: &Rc<dyn Fn(i64)>) -> gtk::Widget {
    let channel_title = article
        .channel
        .as_ref()
        .map(|c| c.title.trim())
        .filter(|s| !s.is_empty());
    let author_login = article
        .author
        .as_ref()
        .map(|a| a.login.trim())
        .filter(|s| !s.is_empty());

    let primary_name = channel_title
        .or(author_login)
        .unwrap_or("Запись")
        .to_owned();
    let date_text = format_post_date(article.creation_date);
    let secondary = match (channel_title, author_login, date_text.is_empty()) {
        (Some(_), Some(author), false) => format!("@{author} · {date_text}"),
        (Some(_), Some(author), true) => format!("@{author}"),
        (_, _, false) => date_text,
        _ => String::new(),
    };

    let avatar_url = article
        .channel
        .as_ref()
        .map(|c| c.avatar.as_str())
        .filter(|u| !u.is_empty())
        .or_else(|| {
            article
                .author
                .as_ref()
                .map(|a| a.avatar.as_str())
                .filter(|u| !u.is_empty())
        });

    let avatar = adw::Avatar::new(38, Some(&primary_name), true);
    if let Some(url) = avatar_url {
        let weak = avatar.downgrade();
        images::load_texture(url, 76, 76, move |texture| {
            if let Some(av) = weak.upgrade() {
                av.set_custom_image(Some(&texture));
            }
        });
    }

    let name_label = gtk::Label::new(Some(&primary_name));
    name_label.add_css_class("heading");
    name_label.set_xalign(0.0);
    name_label.set_ellipsize(gtk::pango::EllipsizeMode::End);

    let header_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    header_text.set_hexpand(true);
    header_text.set_valign(gtk::Align::Center);
    header_text.append(&name_label);
    if !secondary.is_empty() {
        let sub = gtk::Label::new(Some(&secondary));
        sub.add_css_class("caption");
        sub.add_css_class("dim-label");
        sub.set_xalign(0.0);
        sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
        header_text.append(&sub);
    }

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    header.append(&avatar);
    header.append(&header_text);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("card");
    card.add_css_class("feed-card");
    card.append(&header);

    let raw_text = article
        .payload
        .as_ref()
        .map(|payload| payload.text())
        .unwrap_or_default();
    let cleaned = style::clean_html(&raw_text);
    let preview = truncate_chars(&cleaned, 460);
    if !preview.is_empty() {
        let body = gtk::Label::new(Some(&preview));
        body.set_wrap(true);
        body.set_xalign(0.0);
        body.set_selectable(true);
        card.append(&body);
    }

    if let Some(url) = first_media_url(article) {
        let pic = gtk::Picture::new();
        pic.set_size_request(-1, 260);
        pic.set_content_fit(gtk::ContentFit::Cover);
        pic.set_overflow(gtk::Overflow::Hidden);
        pic.add_css_class("feed-media");
        images::load(&url, &pic);
        let media_btn = gtk::Button::new();
        media_btn.add_css_class("flat");
        media_btn.set_child(Some(&pic));
        media_btn.connect_clicked({
            let on_open = on_open.clone();
            let id = article.id;
            move |_| on_open(id)
        });
        card.append(&media_btn);
    }

    let stats_box = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    stats_box.set_hexpand(true);
    stats_box.set_valign(gtk::Align::Center);
    for (icon_name, value, tooltip) in [
        ("emblem-favorite-symbolic", i64::from(article.vote_count), "Нравится"),
        ("mail-reply-sender-symbolic", article.comment_count, "Комментарии"),
        ("media-playlist-repeat-symbolic", article.repost_count, "Репосты"),
    ] {
        let item = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        item.set_tooltip_text(Some(tooltip));
        let icon = gtk::Image::from_icon_name(icon_name);
        icon.set_pixel_size(14);
        icon.add_css_class("dim-label");
        let num = gtk::Label::new(Some(&value.to_string()));
        num.add_css_class("caption");
        num.add_css_class("dim-label");
        item.append(&icon);
        item.append(&num);
        stats_box.append(&item);
    }

    let read_btn = gtk::Button::with_label("Открыть");
    read_btn.add_css_class("flat");
    read_btn.add_css_class("caption");
    read_btn.add_css_class("accent");
    read_btn.connect_clicked({
        let on_open = on_open.clone();
        let id = article.id;
        move |_| on_open(id)
    });

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.append(&stats_box);
    footer.append(&read_btn);
    card.append(&footer);

    card.upcast()
}

fn tab(state: &AppState, kind: Kind, on_open: Rc<dyn Fn(i64)>) -> (gtk::Widget, Rc<dyn Fn()>) {
    let cards = gtk::Box::new(gtk::Orientation::Vertical, 12);
    cards.set_margin_start(16);
    cards.set_margin_end(16);
    cards.set_margin_top(6);

    let more = gtk::Button::with_label("Показать ещё");
    more.add_css_class("pill");
    more.set_halign(gtk::Align::Center);
    more.set_margin_top(6);
    more.set_visible(false);

    let status = gtk::Label::new(None);
    status.add_css_class("dim-label");
    status.set_wrap(true);
    status.set_margin_top(12);

    let retry = gtk::Button::with_label("Повторить");
    retry.add_css_class("pill");
    retry.set_halign(gtk::Align::Center);
    retry.set_visible(false);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_bottom(24);
    content.append(&cards);
    content.append(&more);
    content.append(&status);
    content.append(&retry);

    let clamp = adw::Clamp::builder()
        .maximum_size(760)
        .tightening_threshold(540)
        .child(&content)
        .build();
    let scroller = gtk::ScrolledWindow::builder()
        .child(&clamp)
        .vexpand(true)
        .build();

    let current_page = Rc::new(Cell::new(0u32));
    let total_pages = Rc::new(Cell::new(0i32));
    let loading = Rc::new(Cell::new(false));
    let load_gen = Rc::new(Cell::new(0u64));
    let loaded_epoch: Rc<Cell<Option<u64>>> = Rc::new(Cell::new(None));

    let load: Rc<dyn Fn(u32)> = {
        let state = state.clone();
        let cards = cards.clone();
        let more = more.clone();
        let status = status.clone();
        let retry = retry.clone();
        let current_page = current_page.clone();
        let total_pages = total_pages.clone();
        let loading = loading.clone();
        let load_gen = load_gen.clone();
        let loaded_epoch = loaded_epoch.clone();
        let on_open = on_open.clone();
        Rc::new(move |page: u32| {
            if matches!(kind, Kind::My) && !state.is_authed() {
                load_gen.set(load_gen.get().wrapping_add(1));
                while let Some(child) = cards.first_child() {
                    cards.remove(&child);
                }
                more.set_visible(false);
                retry.set_visible(false);
                status.remove_css_class("error");
                status.add_css_class("dim-label");
                status.set_text("Войдите в аккаунт, чтобы видеть персональную ленту");
                loading.set(false);
                loaded_epoch.set(Some(state.session_epoch()));
                return;
            }
            if page != 0 && loading.get() {
                return;
            }
            let expected_gen = if page == 0 {
                let next = load_gen.get().wrapping_add(1);
                load_gen.set(next);
                while let Some(child) = cards.first_child() {
                    cards.remove(&child);
                }
                more.set_visible(false);
                retry.set_visible(false);
                status.remove_css_class("error");
                status.add_css_class("dim-label");
                status.set_text("Загрузка…");
                next
            } else {
                load_gen.get()
            };
            let epoch = state.session_epoch();
            loading.set(true);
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
                let state = state.clone();
                let cards = cards.clone();
                let more = more.clone();
                let status = status.clone();
                let retry = retry.clone();
                let current_page = current_page.clone();
                let total_pages = total_pages.clone();
                let loading = loading.clone();
                let load_gen = load_gen.clone();
                let loaded_epoch = loaded_epoch.clone();
                let on_open = on_open.clone();
                async move {
                    let received = receiver.recv().await;
                    if load_gen.get() != expected_gen || state.session_epoch() != epoch {
                        return;
                    }
                    loading.set(false);
                    match received {
                        Ok(Ok(response)) => {
                            loaded_epoch.set(Some(epoch));
                            current_page.set(page);
                            total_pages.set(response.total_page_count);
                            for article in &response.content {
                                cards.append(&article_card(article, &on_open));
                            }
                            let has_more = i64::from(page) + 1 < i64::from(total_pages.get());
                            more.set_visible(has_more);
                            more.set_sensitive(true);
                            retry.set_visible(false);
                            if page == 0 && response.content.is_empty() {
                                status.set_text("Записей пока нет");
                            } else {
                                status.set_text("");
                            }
                        }
                        Ok(Err(message)) => {
                            if page == 0 {
                                loaded_epoch.set(None);
                            }
                            status.add_css_class("error");
                            status.remove_css_class("dim-label");
                            status.set_text(&message);
                            retry.set_visible(page == 0);
                            more.set_sensitive(true);
                        }
                        Err(_) => {
                            if page == 0 {
                                loaded_epoch.set(None);
                                retry.set_visible(true);
                            }
                            more.set_sensitive(true);
                        }
                    }
                }
            });
        })
    };

    retry.connect_clicked({
        let load = load.clone();
        move |_| load(0)
    });
    more.connect_clicked({
        let load = load.clone();
        let current_page = current_page.clone();
        move |_| load(current_page.get() + 1)
    });
    scroller.connect_map({
        let state = state.clone();
        let load = load.clone();
        let loaded_epoch = loaded_epoch.clone();
        move |_| {
            let epoch = state.session_epoch();
            if loaded_epoch.get() != Some(epoch) {
                load(0);
            }
        }
    });

    let reload: Rc<dyn Fn()> = Rc::new(move || load(0));
    (scroller.upcast(), reload)
}

/// Вкладка «Лента»: персональная и глобальная лента статей.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(140);
    let (my_w, reload_my) = tab(state, Kind::My, on_open.clone());
    let (latest_w, reload_latest) = tab(state, Kind::Latest, on_open);
    stack.add_named(&my_w, Some("my"));
    stack.add_named(&latest_w, Some("latest"));

    let switcher = style::segmented_switcher(&stack, &[("my", "Моя лента"), ("latest", "Последнее")]);
    let refresh = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Обновить ленту")
        .valign(gtk::Align::Center)
        .build();
    refresh.connect_clicked({
        let stack = stack.clone();
        move |_| match stack.visible_child_name().as_deref() {
            Some("latest") => reload_latest(),
            _ => reload_my(),
        }
    });

    let top_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    top_bar.set_halign(gtk::Align::Center);
    top_bar.set_margin_top(12);
    top_bar.set_margin_bottom(8);
    top_bar.append(&switcher);
    top_bar.append(&refresh);

    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    container.append(&top_bar);
    container.append(&stack);
    container.upcast()
}
