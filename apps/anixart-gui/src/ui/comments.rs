use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::ReleaseCommentApi;
use anixart_api::models::{CommentAddRequest, ReleaseComment};
use libadwaita as adw;

use crate::{runtime, state::AppState};

#[derive(Clone)]
struct ReplyTarget {
    comment_id: i64,
    profile_id: i64,
}

#[derive(Clone)]
struct RowContext {
    state: AppState,
    reply_target: Rc<RefCell<Option<ReplyTarget>>>,
    status: gtk::Label,
    reply_label: gtk::Label,
    cancel_reply: gtk::Button,
}

fn vote(comment_id: i64, value: i32, likes: gtk::Label, context: &RowContext) {
    let client = context.state.client();
    let likes_text = likes.text().to_string();
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let result = match client {
            Ok(client) => ReleaseCommentApi::new(&client)
                .vote(comment_id, value)
                .await
                .map(|_| ())
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    glib::spawn_future_local({
        let status = context.status.clone();
        async move {
            match receiver.recv().await {
                Ok(Ok(())) => {
                    let mark = if value > 0 { "▲" } else { "▼" };
                    likes.set_text(&format!("{likes_text} {mark}"));
                }
                Ok(Err(message)) => status.set_text(&message),
                Err(_) => {}
            }
        }
    });
}

fn comment_row(comment: &ReleaseComment, context: &RowContext) -> gtk::Widget {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
    content.set_margin_top(8);
    content.set_margin_bottom(8);
    content.set_margin_start(12);
    content.set_margin_end(12);

    let author = gtk::Label::new(Some(&format!(
        "@{}",
        comment
            .profile
            .as_ref()
            .map(|profile| profile.login.as_str())
            .unwrap_or("удалён")
    )));
    author.add_css_class("caption-heading");
    author.set_xalign(0.0);

    let message = gtk::Label::new(Some(if comment.is_deleted {
        "Комментарий удалён"
    } else {
        &comment.message
    }));
    message.set_wrap(true);
    message.set_xalign(0.0);

    let likes = gtk::Label::new(Some(&format!(
        "♥ {} · голосов {}",
        comment.likes_count, comment.vote_count
    )));
    likes.add_css_class("caption");
    likes.set_xalign(0.0);

    let like = gtk::Button::with_label("👍");
    like.add_css_class("flat");
    like.connect_clicked({
        let context = context.clone();
        let likes = likes.clone();
        let comment_id = comment.id;
        move |_| vote(comment_id, 1, likes.clone(), &context)
    });
    let dislike = gtk::Button::with_label("👎");
    dislike.add_css_class("flat");
    dislike.connect_clicked({
        let context = context.clone();
        let likes = likes.clone();
        let comment_id = comment.id;
        move |_| vote(comment_id, -1, likes.clone(), &context)
    });
    let reply = gtk::Button::with_label("Ответить");
    reply.add_css_class("flat");
    reply.connect_clicked({
        let context = context.clone();
        let comment_id = comment.id;
        let profile_id = comment
            .profile
            .as_ref()
            .map(|profile| profile.id)
            .unwrap_or(0);
        let login = comment
            .profile
            .as_ref()
            .map(|profile| profile.login.clone())
            .unwrap_or_default();
        move |_| {
            *context.reply_target.borrow_mut() = Some(ReplyTarget {
                comment_id,
                profile_id,
            });
            context.reply_label.set_text(&format!("Ответ @{login}"));
            context.reply_label.set_visible(true);
            context.cancel_reply.set_visible(true);
        }
    });

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    actions.append(&like);
    actions.append(&dislike);
    actions.append(&reply);
    actions.append(&likes);

    content.append(&author);
    content.append(&message);
    content.append(&actions);
    row.set_child(Some(&content));
    row.upcast()
}

/// Секция комментариев к релизу: список, догрузка, отправка, ответы и голоса.
pub fn section(state: &AppState, release_id: i64) -> gtk::Widget {
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Написать комментарий…"));
    let send = gtk::Button::with_label("Отправить");
    send.add_css_class("suggested-action");
    let input = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    input.append(&entry);
    input.append(&send);

    let reply_target: Rc<RefCell<Option<ReplyTarget>>> = Rc::new(RefCell::new(None));
    let reply_label = gtk::Label::new(None);
    reply_label.set_visible(false);
    reply_label.set_xalign(0.0);
    let cancel_reply = gtk::Button::with_label("Отмена");
    cancel_reply.add_css_class("flat");
    cancel_reply.set_visible(false);
    let reply_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    reply_box.append(&reply_label);
    reply_box.append(&cancel_reply);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    let more = gtk::Button::with_label("Показать ещё");
    more.add_css_class("pill");
    more.set_halign(gtk::Align::Center);
    more.set_visible(false);
    let status = gtk::Label::new(None);
    status.set_wrap(true);
    status.set_xalign(0.0);
    status.add_css_class("error");

    let title = gtk::Label::new(Some("Комментарии"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);

    let container = gtk::Box::new(gtk::Orientation::Vertical, 8);
    container.set_margin_top(16);
    container.append(&title);
    container.append(&input);
    container.append(&reply_box);
    container.append(&list);
    container.append(&more);
    container.append(&status);

    cancel_reply.connect_clicked({
        let reply_target = reply_target.clone();
        let reply_label = reply_label.clone();
        let cancel_reply = cancel_reply.clone();
        move |_| {
            *reply_target.borrow_mut() = None;
            reply_label.set_visible(false);
            cancel_reply.set_visible(false);
        }
    });

    let context = RowContext {
        state: state.clone(),
        reply_target: reply_target.clone(),
        status: status.clone(),
        reply_label: reply_label.clone(),
        cancel_reply: cancel_reply.clone(),
    };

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
        let context = context.clone();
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
                    Ok(client) => ReleaseCommentApi::new(&client)
                        .comments(release_id, page, 0)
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
                let context = context.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(response)) => {
                            current_page.set(page);
                            total_pages.set(response.total_page_count);
                            for comment in &response.content {
                                list.append(&comment_row(comment, &context));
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
    container.connect_map({
        let load = load.clone();
        move |_| load(0)
    });

    send.connect_clicked({
        let state = state.clone();
        let entry = entry.clone();
        let status = status.clone();
        let load = load.clone();
        let reply_target = reply_target.clone();
        let reply_label = reply_label.clone();
        let cancel_reply = cancel_reply.clone();
        move |_| {
            let message = entry.text().to_string();
            if message.trim().is_empty() {
                return;
            }
            let mut request = CommentAddRequest::new(message);
            if let Some(target) = reply_target.borrow().clone() {
                request.parent_comment_id = Some(target.comment_id);
                request.reply_to_profile_id = Some(target.profile_id);
            }
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => ReleaseCommentApi::new(&client)
                        .add(release_id, &request)
                        .await
                        .map(|_| ())
                        .map_err(|error| error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let entry = entry.clone();
                let status = status.clone();
                let load = load.clone();
                let reply_target = reply_target.clone();
                let reply_label = reply_label.clone();
                let cancel_reply = cancel_reply.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(())) => {
                            entry.set_text("");
                            status.set_text("");
                            *reply_target.borrow_mut() = None;
                            reply_label.set_visible(false);
                            cancel_reply.set_visible(false);
                            load(0);
                        }
                        Ok(Err(message)) => status.set_text(&message),
                        Err(_) => {}
                    }
                }
            });
        }
    });

    container.upcast()
}
