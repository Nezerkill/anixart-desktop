use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::ReleaseCommentApi;
use anixart_api::models::{
    CommentAddRequest, ReleaseComment, COMMENT_VOTE_MINUS, COMMENT_VOTE_NONE, COMMENT_VOTE_PLUS,
};
use libadwaita as adw;

use crate::ui::style;
use crate::{images, runtime, state::AppState};

const SORT_LABELS: [&str; 3] = ["Сначала новые", "Популярные", "Сначала старые"];
const SORT_VALUES: [i32; 3] = [1, 3, 2];

const MONTHS_GEN: [&str; 12] = [
    "янв.", "фев.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сен.", "окт.", "нояб.", "дек.",
];

#[derive(Clone)]
struct ReplyTarget {
    comment_id: i64,
    profile_id: i64,
}

#[derive(Clone)]
struct RowContext {
    state: AppState,
    entry: gtk::Entry,
    reply_target: Rc<RefCell<Option<ReplyTarget>>>,
    status: gtk::Label,
    reply_box: gtk::Box,
    reply_label: gtk::Label,
}

fn vote_signed(vote: i32) -> i32 {
    match vote {
        COMMENT_VOTE_PLUS => 1,
        COMMENT_VOTE_MINUS => -1,
        _ => 0,
    }
}

/// Вычисляет целевой голос и изменение счётчика при нажатии кнопки лайка/дизлайка.
fn next_vote_state(current_vote: i32, clicked: i32) -> (i32, i32) {
    let target = if current_vote == clicked {
        COMMENT_VOTE_NONE
    } else {
        clicked
    };
    let delta = vote_signed(target) - vote_signed(current_vote);
    (target, delta)
}

fn format_score(score: i32) -> String {
    if score > 0 {
        format!("+{score}")
    } else {
        score.to_string()
    }
}

fn format_timestamp(epoch: i64) -> String {
    if epoch <= 0 {
        return String::new();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let diff = now - epoch;
    if (0..60).contains(&diff) {
        return "только что".to_owned();
    }
    if (60..3600).contains(&diff) {
        return format!("{} мин назад", diff / 60);
    }
    if (3600..86_400).contains(&diff) {
        return format!("{} ч назад", diff / 3600);
    }
    if let Ok(dt) = glib::DateTime::from_unix_local(epoch) {
        let month = MONTHS_GEN[(dt.month() - 1).clamp(0, 11) as usize];
        let now_year = glib::DateTime::now_local().map(|d| d.year()).unwrap_or(0);
        if dt.year() == now_year {
            return format!(
                "{} {month} {:02}:{:02}",
                dt.day_of_month(),
                dt.hour(),
                dt.minute()
            );
        }
        return format!("{} {month} {}", dt.day_of_month(), dt.year());
    }
    String::new()
}

fn comment_add_error(code: i32) -> &'static str {
    match code {
        5 => "Комментарий слишком короткий",
        6 => "Комментарий слишком длинный",
        7 => "Достигнут лимит отправки комментариев, попробуйте чуть позже",
        8 => "Вы в чёрном списке и не можете оставлять комментарии",
        _ => "Не удалось отправить комментарий",
    }
}

fn sync_vote_ui(
    current_vote: i32,
    score: i32,
    up: &gtk::Button,
    down: &gtk::Button,
    score_label: &gtk::Label,
) {
    if current_vote == COMMENT_VOTE_PLUS {
        up.add_css_class("comment-vote-up-active");
    } else {
        up.remove_css_class("comment-vote-up-active");
    }
    if current_vote == COMMENT_VOTE_MINUS {
        down.add_css_class("comment-vote-down-active");
    } else {
        down.remove_css_class("comment-vote-down-active");
    }
    score_label.set_text(&format_score(score));
}

#[allow(clippy::too_many_arguments)]
fn send_vote(
    comment_id: i64,
    clicked: i32,
    vote_state: &Rc<Cell<i32>>,
    score_state: &Rc<Cell<i32>>,
    voting: &Rc<Cell<bool>>,
    up: &gtk::Button,
    down: &gtk::Button,
    score_label: &gtk::Label,
    context: &RowContext,
) {
    if !context.state.is_authed() {
        context
            .status
            .set_text("Войдите в аккаунт, чтобы оценивать комментарии");
        return;
    }
    if voting.replace(true) {
        return;
    }
    let prev_vote = vote_state.get();
    let prev_score = score_state.get();
    let (next_vote, delta) = next_vote_state(prev_vote, clicked);
    let next_score = prev_score + delta;

    // Оптимистичное обновление с откатом при ошибке сервера.
    vote_state.set(next_vote);
    score_state.set(next_score);
    sync_vote_ui(next_vote, next_score, up, down, score_label);

    let client = context.state.client();
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let result = match client {
            Ok(client) => ReleaseCommentApi::new(&client)
                .vote(comment_id, next_vote)
                .await
                .map(|_| ())
                .map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    glib::spawn_future_local({
        let status = context.status.clone();
        let vote_state = vote_state.clone();
        let score_state = score_state.clone();
        let voting = voting.clone();
        let up = up.clone();
        let down = down.clone();
        let score_label = score_label.clone();
        async move {
            match receiver.recv().await {
                Ok(Ok(())) => status.set_text(""),
                Ok(Err(message)) => {
                    vote_state.set(prev_vote);
                    score_state.set(prev_score);
                    sync_vote_ui(prev_vote, prev_score, &up, &down, &score_label);
                    status.set_text(&message);
                }
                Err(_) => {}
            }
            voting.set(false);
        }
    });
}

fn comment_card(comment: &ReleaseComment, context: &RowContext, is_reply_item: bool) -> gtk::Widget {
    let login = comment
        .profile
        .as_ref()
        .map(|p| p.login.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("удалён");
    let profile_id = comment.profile.as_ref().map(|p| p.id).unwrap_or(0);
    let avatar_url = comment
        .profile
        .as_ref()
        .map(|p| p.avatar.as_str())
        .unwrap_or("");

    let avatar_size = if is_reply_item { 30 } else { 38 };
    let avatar = adw::Avatar::new(avatar_size, Some(login), true);
    avatar.set_valign(gtk::Align::Start);
    if !avatar_url.is_empty() {
        let weak = avatar.downgrade();
        let px = (avatar_size * 2) as u32;
        images::load_texture(avatar_url, px, px, move |texture| {
            if let Some(av) = weak.upgrade() {
                av.set_custom_image(Some(&texture));
            }
        });
    }

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.set_valign(gtk::Align::Center);

    let author = gtk::Label::new(Some(login));
    author.add_css_class("heading");
    author.set_xalign(0.0);
    author.set_ellipsize(gtk::pango::EllipsizeMode::End);
    header.append(&author);

    if comment.profile.as_ref().is_some_and(|p| p.is_verified) {
        let verified = gtk::Image::from_icon_name("emblem-ok-symbolic");
        verified.set_tooltip_text(Some("Подтверждённый профиль"));
        verified.add_css_class("accent");
        header.append(&verified);
    }

    if let Some(ep) = comment.posted_at_episode.filter(|&e| e > 0) {
        let ep_badge = gtk::Label::new(Some(&format!("{ep} серия")));
        ep_badge.add_css_class("meta-pill");
        header.append(&ep_badge);
    }

    let time_str = format_timestamp(comment.timestamp);
    if !time_str.is_empty() {
        let time_label = gtk::Label::new(Some(&time_str));
        time_label.add_css_class("caption");
        time_label.add_css_class("dim-label");
        header.append(&time_label);
    }

    if comment.is_edited && !comment.is_deleted {
        let edited = gtk::Label::new(Some("(изм.)"));
        edited.add_css_class("caption");
        edited.add_css_class("dim-label");
        header.append(&edited);
    }

    // Тело комментария: удалён / спойлер / обычный текст.
    let body_slot = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let message_label = gtk::Label::new(Some(if comment.is_deleted {
        "Комментарий удалён"
    } else {
        comment.message.trim()
    }));
    message_label.set_wrap(true);
    message_label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    message_label.set_xalign(0.0);
    message_label.set_selectable(!comment.is_deleted);
    if comment.is_deleted {
        message_label.add_css_class("dim-label");
    }

    let reveal_btn_opt = if comment.is_spoiler && !comment.is_deleted {
        let reveal_btn = gtk::Button::with_label("Спойлер — нажмите, чтобы показать");
        reveal_btn.add_css_class("flat");
        reveal_btn.add_css_class("comment-spoiler-btn");
        reveal_btn.set_halign(gtk::Align::Start);
        message_label.set_visible(false);
        reveal_btn.connect_clicked({
            let message_label = message_label.clone();
            move |btn| {
                btn.set_visible(false);
                message_label.set_visible(true);
            }
        });
        body_slot.append(&reveal_btn);
        body_slot.append(&message_label);
        Some(reveal_btn)
    } else {
        body_slot.append(&message_label);
        None
    };

    // Панель действий: лайк / счётчик / дизлайк / ответить / ответы / удалить.
    let initial_score = if comment.likes_count != 0 {
        comment.likes_count
    } else {
        comment.vote_count
    };
    let vote_state = Rc::new(Cell::new(comment.vote));
    let score_state = Rc::new(Cell::new(initial_score));
    let voting = Rc::new(Cell::new(false));

    let up_btn = gtk::Button::builder()
        .icon_name("go-up-symbolic")
        .tooltip_text("Нравится")
        .build();
    up_btn.add_css_class("flat");
    up_btn.add_css_class("comment-vote-btn");

    let score_label = gtk::Label::new(Some(&format_score(initial_score)));
    score_label.add_css_class("caption-heading");
    score_label.set_width_chars(2);

    let down_btn = gtk::Button::builder()
        .icon_name("go-down-symbolic")
        .tooltip_text("Не нравится")
        .build();
    down_btn.add_css_class("flat");
    down_btn.add_css_class("comment-vote-btn");

    sync_vote_ui(comment.vote, initial_score, &up_btn, &down_btn, &score_label);

    if comment.is_deleted {
        up_btn.set_sensitive(false);
        down_btn.set_sensitive(false);
    } else {
        up_btn.connect_clicked({
            let context = context.clone();
            let vote_state = vote_state.clone();
            let score_state = score_state.clone();
            let voting = voting.clone();
            let down_btn = down_btn.clone();
            let score_label = score_label.clone();
            let comment_id = comment.id;
            move |up_btn| {
                send_vote(
                    comment_id,
                    COMMENT_VOTE_PLUS,
                    &vote_state,
                    &score_state,
                    &voting,
                    up_btn,
                    &down_btn,
                    &score_label,
                    &context,
                );
            }
        });
        down_btn.connect_clicked({
            let context = context.clone();
            let vote_state = vote_state.clone();
            let score_state = score_state.clone();
            let voting = voting.clone();
            let up_btn = up_btn.clone();
            let score_label = score_label.clone();
            let comment_id = comment.id;
            move |down_btn| {
                send_vote(
                    comment_id,
                    COMMENT_VOTE_MINUS,
                    &vote_state,
                    &score_state,
                    &voting,
                    &up_btn,
                    down_btn,
                    &score_label,
                    &context,
                );
            }
        });
    }

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    actions.set_margin_top(2);
    actions.append(&up_btn);
    actions.append(&score_label);
    actions.append(&down_btn);

    let reply_btn_opt = if !comment.is_deleted {
        let reply_btn = gtk::Button::with_label("Ответить");
        reply_btn.add_css_class("flat");
        reply_btn.add_css_class("caption");
        reply_btn.connect_clicked({
            let context = context.clone();
            let target_comment_id = comment.parent_comment_id.unwrap_or(comment.id);
            let login_owned = login.to_owned();
            move |_| {
                *context.reply_target.borrow_mut() = Some(ReplyTarget {
                    comment_id: target_comment_id,
                    profile_id,
                });
                context
                    .reply_label
                    .set_text(&format!("Ответ пользователю @{login_owned}"));
                context.reply_box.set_visible(true);
                context.entry.grab_focus();
            }
        });
        actions.append(&reply_btn);
        Some(reply_btn)
    } else {
        None
    };

    // Ветка ответов (для корневых комментариев с reply_count > 0).
    let replies_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    replies_box.add_css_class("comment-reply");
    replies_box.set_visible(false);

    if !is_reply_item && comment.reply_count > 0 {
        let reply_count = comment.reply_count;
        let toggle_replies = gtk::Button::with_label(&format!("Ответы ({reply_count})"));
        toggle_replies.add_css_class("flat");
        toggle_replies.add_css_class("caption");
        toggle_replies.add_css_class("accent");

        let replies_loaded = Rc::new(Cell::new(false));
        let replies_loading = Rc::new(Cell::new(false));
        let replies_page = Rc::new(Cell::new(0u32));

        let more_replies = gtk::Button::with_label("Ещё ответы");
        more_replies.add_css_class("flat");
        more_replies.add_css_class("caption");
        more_replies.set_halign(gtk::Align::Start);
        more_replies.set_visible(false);

        let replies_spinner = gtk::Spinner::new();
        replies_spinner.set_halign(gtk::Align::Start);
        replies_spinner.set_visible(false);
        replies_box.append(&replies_spinner);

        let load_replies: Rc<dyn Fn(u32)> = {
            let context = context.clone();
            let replies_box = replies_box.clone();
            let more_replies = more_replies.clone();
            let replies_spinner = replies_spinner.clone();
            let replies_loaded = replies_loaded.clone();
            let replies_loading = replies_loading.clone();
            let replies_page = replies_page.clone();
            let parent_id = comment.id;
            Rc::new(move |page: u32| {
                if replies_loading.replace(true) {
                    return;
                }
                more_replies.set_sensitive(false);
                if page == 0 {
                    replies_spinner.set_visible(true);
                    replies_spinner.start();
                }
                let client = context.state.client();
                let (sender, receiver) = async_channel::bounded(1);
                runtime::spawn(async move {
                    let result = match client {
                        Ok(client) => ReleaseCommentApi::new(&client)
                            .replies(parent_id, page, 2)
                            .await
                            .map_err(|e| e.to_string()),
                        Err(e) => Err(e.to_string()),
                    };
                    let _ = sender.send(result).await;
                });
                glib::spawn_future_local({
                    let context = context.clone();
                    let replies_box = replies_box.clone();
                    let more_replies = more_replies.clone();
                    let replies_spinner = replies_spinner.clone();
                    let replies_loaded = replies_loaded.clone();
                    let replies_loading = replies_loading.clone();
                    let replies_page = replies_page.clone();
                    async move {
                        replies_spinner.stop();
                        replies_spinner.set_visible(false);
                        match receiver.recv().await {
                            Ok(Ok(response)) => {
                                replies_loaded.set(true);
                                replies_page.set(page);
                                if more_replies.parent().is_some() {
                                    replies_box.remove(&more_replies);
                                }
                                for item in &response.content {
                                    replies_box.append(&comment_card(item, &context, true));
                                }
                                let has_more =
                                    i64::from(page) + 1 < i64::from(response.total_page_count);
                                more_replies.set_visible(has_more);
                                more_replies.set_sensitive(true);
                                if has_more {
                                    replies_box.append(&more_replies);
                                }
                            }
                            Ok(Err(message)) => {
                                context.status.set_text(&message);
                                more_replies.set_sensitive(true);
                            }
                            Err(_) => {}
                        }
                        replies_loading.set(false);
                    }
                });
            })
        };

        more_replies.connect_clicked({
            let load_replies = load_replies.clone();
            let replies_page = replies_page.clone();
            move |_| load_replies(replies_page.get() + 1)
        });

        toggle_replies.connect_clicked({
            let replies_box = replies_box.clone();
            let replies_loaded = replies_loaded.clone();
            let load_replies = load_replies.clone();
            move |btn| {
                let show = !replies_box.is_visible();
                replies_box.set_visible(show);
                if show {
                    btn.set_label(&format!("Скрыть ответы ({reply_count})"));
                    if !replies_loaded.get() {
                        load_replies(0);
                    }
                } else {
                    btn.set_label(&format!("Ответы ({reply_count})"));
                }
            }
        });
        actions.append(&toggle_replies);
    }

    // Удаление собственного комментария.
    if !comment.is_deleted
        && profile_id > 0
        && context.state.profile_id() == Some(profile_id)
    {
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        actions.append(&spacer);

        let delete_btn = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text("Удалить комментарий")
            .build();
        delete_btn.add_css_class("flat");
        delete_btn.add_css_class("comment-vote-btn");
        delete_btn.connect_clicked({
            let context = context.clone();
            let message_label = message_label.clone();
            let up_btn = up_btn.clone();
            let down_btn = down_btn.clone();
            let reply_btn_opt = reply_btn_opt.clone();
            let reveal_btn_opt = reveal_btn_opt.clone();
            let comment_id = comment.id;
            move |btn| {
                let btn_for_cb = btn.clone();
                let context = context.clone();
                let message_label = message_label.clone();
                let up_btn = up_btn.clone();
                let down_btn = down_btn.clone();
                let reply_btn_opt = reply_btn_opt.clone();
                let reveal_btn_opt = reveal_btn_opt.clone();
                style::confirm_destructive(
                    btn,
                    "Удалить комментарий?",
                    "Это действие нельзя отменить.",
                    "Удалить",
                    true,
                    move || {
                        let btn = btn_for_cb.clone();
                        btn.set_sensitive(false);
                        let client = context.state.client();
                        let (sender, receiver) = async_channel::bounded(1);
                        runtime::spawn(async move {
                            let result = match client {
                                Ok(client) => ReleaseCommentApi::new(&client)
                                    .delete(comment_id)
                                    .await
                                    .map(|_| ())
                                    .map_err(|e| e.to_string()),
                                Err(e) => Err(e.to_string()),
                            };
                            let _ = sender.send(result).await;
                        });
                        glib::spawn_future_local({
                            let status = context.status.clone();
                            let message_label = message_label.clone();
                            let up_btn = up_btn.clone();
                            let down_btn = down_btn.clone();
                            let reply_btn_opt = reply_btn_opt.clone();
                            let reveal_btn_opt = reveal_btn_opt.clone();
                            let btn = btn.clone();
                            async move {
                                match receiver.recv().await {
                                    Ok(Ok(())) => {
                                        if let Some(rev) = reveal_btn_opt {
                                            rev.set_visible(false);
                                        }
                                        if let Some(rep) = reply_btn_opt {
                                            rep.set_visible(false);
                                        }
                                        message_label.set_text("Комментарий удалён");
                                        message_label.add_css_class("dim-label");
                                        message_label.set_selectable(false);
                                        message_label.set_visible(true);
                                        up_btn.set_sensitive(false);
                                        down_btn.set_sensitive(false);
                                        btn.set_visible(false);
                                    }
                                    Ok(Err(message)) => {
                                        status.set_text(&message);
                                        btn.set_sensitive(true);
                                    }
                                    Err(_) => {}
                                }
                            }
                        });
                    },
                );
            }
        });
        actions.append(&delete_btn);
    }

    let right = gtk::Box::new(gtk::Orientation::Vertical, 4);
    right.set_hexpand(true);
    right.append(&header);
    right.append(&body_slot);
    right.append(&actions);
    if !is_reply_item && comment.reply_count > 0 {
        right.append(&replies_box);
    }

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&avatar);
    row.append(&right);

    if !is_reply_item {
        row.add_css_class("card");
        row.add_css_class("comment-card");
    }

    row.upcast()
}

/// Секция комментариев к релизу: сортировка, аватары, спойлеры, голоса, ответы и отправка.
pub fn section(state: &AppState, release_id: i64) -> gtk::Widget {
    let title = gtk::Label::new(Some("Комментарии"));
    title.add_css_class("title-2");
    title.set_xalign(0.0);

    let count_pill = gtk::Label::new(None);
    count_pill.add_css_class("meta-pill");
    count_pill.set_valign(gtk::Align::Center);
    count_pill.set_visible(false);

    let title_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    title_spacer.set_hexpand(true);

    let sort_dropdown = gtk::DropDown::from_strings(&SORT_LABELS);
    sort_dropdown.set_selected(0);

    let header_bar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    header_bar.append(&title);
    header_bar.append(&count_pill);
    header_bar.append(&title_spacer);
    header_bar.append(&sort_dropdown);

    let entry = gtk::Entry::new();
    entry.set_hexpand(true);
    entry.set_placeholder_text(Some("Написать комментарий…"));

    let spoiler_check = gtk::CheckButton::with_label("Спойлер");
    spoiler_check.set_valign(gtk::Align::Center);

    let send = gtk::Button::with_label("Отправить");
    send.add_css_class("suggested-action");

    let input = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    input.append(&entry);
    input.append(&spoiler_check);
    input.append(&send);

    let reply_target: Rc<RefCell<Option<ReplyTarget>>> = Rc::new(RefCell::new(None));
    let reply_label = gtk::Label::new(None);
    reply_label.set_xalign(0.0);
    reply_label.set_hexpand(true);
    reply_label.add_css_class("caption");

    let cancel_reply = gtk::Button::builder()
        .icon_name("window-close-symbolic")
        .tooltip_text("Отменить ответ")
        .build();
    cancel_reply.add_css_class("flat");
    cancel_reply.add_css_class("comment-vote-btn");

    let reply_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    reply_box.add_css_class("comment-reply-banner");
    reply_box.set_visible(false);
    reply_box.append(&reply_label);
    reply_box.append(&cancel_reply);

    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);

    let empty_label = gtk::Label::new(Some("Комментариев пока нет — станьте первым"));
    empty_label.add_css_class("dim-label");
    empty_label.set_margin_top(12);
    empty_label.set_margin_bottom(12);
    empty_label.set_visible(false);

    let more = gtk::Button::with_label("Показать ещё");
    more.add_css_class("pill");
    more.set_halign(gtk::Align::Center);
    more.set_margin_top(4);
    more.set_visible(false);

    let status = gtk::Label::new(None);
    status.set_wrap(true);
    status.set_xalign(0.0);
    status.add_css_class("error");

    let list_spinner = gtk::Spinner::new();
    list_spinner.set_halign(gtk::Align::Center);
    list_spinner.set_margin_top(12);
    list_spinner.set_margin_bottom(12);
    list_spinner.set_visible(false);

    let retry_btn = gtk::Button::with_label("Повторить");
    retry_btn.add_css_class("pill");
    retry_btn.set_halign(gtk::Align::Start);
    retry_btn.set_visible(false);

    let status_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    status_row.append(&status);
    status_row.append(&retry_btn);

    let container = gtk::Box::new(gtk::Orientation::Vertical, 12);
    container.set_margin_top(16);
    container.append(&header_bar);
    container.append(&reply_box);
    container.append(&input);
    container.append(&status_row);
    container.append(&list_spinner);
    container.append(&list);
    container.append(&empty_label);
    container.append(&more);

    cancel_reply.connect_clicked({
        let reply_target = reply_target.clone();
        let reply_box = reply_box.clone();
        move |_| {
            *reply_target.borrow_mut() = None;
            reply_box.set_visible(false);
        }
    });

    let context = RowContext {
        state: state.clone(),
        entry: entry.clone(),
        reply_target: reply_target.clone(),
        status: status.clone(),
        reply_box: reply_box.clone(),
        reply_label: reply_label.clone(),
    };

    let current_page = Rc::new(Cell::new(0u32));
    let total_pages = Rc::new(Cell::new(0i32));
    let current_sort = Rc::new(Cell::new(SORT_VALUES[0]));
    let loading = Rc::new(Cell::new(false));
    let load_gen = Rc::new(Cell::new(0u64));
    let loaded_once = Rc::new(Cell::new(false));

    let load: Rc<dyn Fn(u32)> = {
        let state = state.clone();
        let list = list.clone();
        let list_spinner = list_spinner.clone();
        let retry_btn = retry_btn.clone();
        let empty_label = empty_label.clone();
        let count_pill = count_pill.clone();
        let more = more.clone();
        let status = status.clone();
        let current_page = current_page.clone();
        let total_pages = total_pages.clone();
        let current_sort = current_sort.clone();
        let loading = loading.clone();
        let load_gen = load_gen.clone();
        let context = context.clone();
        Rc::new(move |page: u32| {
            if page > 0 && loading.get() {
                return;
            }
            let expected_gen = if page == 0 {
                let next = load_gen.get().wrapping_add(1);
                load_gen.set(next);
                while let Some(child) = list.first_child() {
                    list.remove(&child);
                }
                empty_label.set_visible(false);
                more.set_visible(false);
                list_spinner.set_visible(true);
                list_spinner.start();
                next
            } else {
                load_gen.get()
            };
            retry_btn.set_visible(false);
            loading.set(true);
            more.set_sensitive(false);
            let sort = current_sort.get();
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => ReleaseCommentApi::new(&client)
                        .comments(release_id, page, sort)
                        .await
                        .map_err(|error| error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let list = list.clone();
                let list_spinner = list_spinner.clone();
                let retry_btn = retry_btn.clone();
                let empty_label = empty_label.clone();
                let count_pill = count_pill.clone();
                let more = more.clone();
                let status = status.clone();
                let current_page = current_page.clone();
                let total_pages = total_pages.clone();
                let loading = loading.clone();
                let load_gen = load_gen.clone();
                let context = context.clone();
                async move {
                    let received = receiver.recv().await;
                    if load_gen.get() != expected_gen {
                        return;
                    }
                    list_spinner.stop();
                    list_spinner.set_visible(false);
                    match received {
                        Ok(Ok(response)) => {
                            current_page.set(page);
                            total_pages.set(response.total_page_count);
                            if response.total_count > 0 {
                                count_pill.set_text(&response.total_count.to_string());
                                count_pill.set_visible(true);
                            } else {
                                count_pill.set_visible(false);
                            }
                            if page == 0 && response.content.is_empty() {
                                empty_label.set_visible(true);
                            } else {
                                empty_label.set_visible(false);
                                for comment in &response.content {
                                    list.append(&comment_card(comment, &context, false));
                                }
                            }
                            more.set_visible(i64::from(page) + 1 < i64::from(total_pages.get()));
                            more.set_sensitive(true);
                            status.set_text("");
                            retry_btn.set_visible(false);
                        }
                        Ok(Err(message)) => {
                            status.set_text(&message);
                            more.set_sensitive(true);
                            retry_btn.set_visible(page == 0);
                        }
                        Err(_) => {}
                    }
                    loading.set(false);
                }
            });
        })
    };

    retry_btn.connect_clicked({
        let load = load.clone();
        move |_| load(0)
    });

    sort_dropdown.connect_selected_notify({
        let current_sort = current_sort.clone();
        let load = load.clone();
        move |dd| {
            let idx = (dd.selected() as usize).min(SORT_VALUES.len() - 1);
            let next = SORT_VALUES[idx];
            if current_sort.replace(next) != next {
                load(0);
            }
        }
    });

    more.connect_clicked({
        let load = load.clone();
        let current_page = current_page.clone();
        move |_| load(current_page.get() + 1)
    });

    container.connect_map({
        let load = load.clone();
        let loaded_once = loaded_once.clone();
        move |_| {
            if !loaded_once.replace(true) {
                load(0);
            }
        }
    });

    let submitting = Rc::new(Cell::new(false));
    let submit: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let entry = entry.clone();
        let spoiler_check = spoiler_check.clone();
        let send = send.clone();
        let status = status.clone();
        let load = load.clone();
        let reply_target = reply_target.clone();
        let reply_box = reply_box.clone();
        let submitting = submitting.clone();
        move || {
            if submitting.get() {
                return;
            }
            let message = entry.text().to_string();
            if message.trim().is_empty() {
                return;
            }
            if !state.is_authed() {
                status.set_text("Войдите в аккаунт, чтобы оставлять комментарии");
                return;
            }
            submitting.set(true);
            send.set_sensitive(false);
            let mut request = CommentAddRequest::new(message);
            request.spoiler = spoiler_check.is_active();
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
                        .map_err(|error| match error {
                            anixart_api::ApiError::Api { code, .. } => {
                                comment_add_error(code).to_owned()
                            }
                            other => other.to_string(),
                        }),
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let entry = entry.clone();
                let spoiler_check = spoiler_check.clone();
                let send = send.clone();
                let status = status.clone();
                let load = load.clone();
                let reply_target = reply_target.clone();
                let reply_box = reply_box.clone();
                let submitting = submitting.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(response)) if response.code == 0 => {
                            entry.set_text("");
                            spoiler_check.set_active(false);
                            status.set_text("");
                            *reply_target.borrow_mut() = None;
                            reply_box.set_visible(false);
                            load(0);
                        }
                        Ok(Ok(response)) => {
                            status.set_text(comment_add_error(response.code));
                        }
                        Ok(Err(message)) => status.set_text(&message),
                        Err(_) => {}
                    }
                    submitting.set(false);
                    send.set_sensitive(true);
                }
            });
        }
    });

    send.connect_clicked({
        let submit = submit.clone();
        move |_| submit()
    });
    entry.connect_activate({
        let submit = submit;
        move |_| submit()
    });

    container.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vote_transitions_match_anixart_api_constants() {
        assert_eq!(
            next_vote_state(COMMENT_VOTE_NONE, COMMENT_VOTE_PLUS),
            (COMMENT_VOTE_PLUS, 1)
        );
        assert_eq!(
            next_vote_state(COMMENT_VOTE_PLUS, COMMENT_VOTE_PLUS),
            (COMMENT_VOTE_NONE, -1)
        );
        assert_eq!(
            next_vote_state(COMMENT_VOTE_PLUS, COMMENT_VOTE_MINUS),
            (COMMENT_VOTE_MINUS, -2)
        );
        assert_eq!(
            next_vote_state(COMMENT_VOTE_MINUS, COMMENT_VOTE_PLUS),
            (COMMENT_VOTE_PLUS, 2)
        );
        assert_eq!(
            next_vote_state(COMMENT_VOTE_MINUS, COMMENT_VOTE_MINUS),
            (COMMENT_VOTE_NONE, 1)
        );
    }

    #[test]
    fn formats_vote_score_with_sign() {
        assert_eq!(format_score(0), "0");
        assert_eq!(format_score(12), "+12");
        assert_eq!(format_score(-3), "-3");
    }
}
