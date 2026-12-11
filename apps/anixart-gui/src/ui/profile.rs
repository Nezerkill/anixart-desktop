use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::ProfileApi;
use anixart_api::models::{Profile, ProfileInfoResponse};
use libadwaita as adw;

use crate::{images, runtime, state::AppState};

fn add_row(group: &adw::PreferencesGroup, title: &str, subtitle: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(subtitle)
        .build();
    group.add(&row);
    row
}

fn format_watch_time(seconds: i64) -> String {
    let hours = seconds / 3600;
    if hours > 0 {
        format!("{hours} ч")
    } else {
        format!("{} мин", seconds / 60)
    }
}

fn format_date(epoch: i64) -> String {
    if epoch <= 0 {
        return String::new();
    }
    glib::DateTime::from_unix_local(epoch)
        .ok()
        .and_then(|date| date.format("%d.%m.%Y").ok())
        .map(|text| text.to_string())
        .unwrap_or_default()
}

/// Вкладка «Профиль»: аватар, ник, статус, статистика, привязки и друзья.
pub fn page(state: &AppState) -> gtk::Widget {
    let avatar = adw::Avatar::new(96, Some("A"), true);
    let name = gtk::Label::new(Some("Профиль"));
    name.add_css_class("title-1");
    let subtitle = gtk::Label::new(Some(if state.is_authed() {
        "Выполнен вход"
    } else {
        "Гость"
    }));
    subtitle.add_css_class("dim-label");

    let details = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let refresh = gtk::Button::with_label("Обновить");
    refresh.add_css_class("pill");
    refresh.set_halign(gtk::Align::Center);
    let status = gtk::Label::new(None);
    status.add_css_class("error");
    status.set_wrap(true);

    let header = gtk::Box::new(gtk::Orientation::Vertical, 8);
    header.set_halign(gtk::Align::Center);
    header.set_margin_top(24);
    header.append(&avatar);
    header.append(&name);
    header.append(&subtitle);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.set_margin_bottom(16);
    content.append(&header);
    content.append(&details);
    content.append(&refresh);
    content.append(&status);
    let scroller = gtk::ScrolledWindow::builder()
        .child(&content)
        .vexpand(true)
        .build();

    let render: Rc<dyn Fn(Option<Profile>, Option<ProfileInfoResponse>)> = Rc::new({
        let avatar = avatar.clone();
        let name = name.clone();
        let subtitle = subtitle.clone();
        let details = details.clone();
        move |profile, info| {
            while let Some(child) = details.first_child() {
                details.remove(&child);
            }
            if let Some(profile) = &profile {
                name.set_text(&profile.login);
                avatar.set_text(Some(&profile.login));
                if let Some(url) = profile.avatar.clone() {
                    let avatar = avatar.clone();
                    images::load_texture(&url, 96, 96, move |texture| {
                        avatar.set_custom_image(Some(&texture));
                    });
                }
                let status_text = profile.status.clone().unwrap_or_default();
                subtitle.set_text(&if status_text.is_empty() {
                    format!("ID {}", profile.id)
                } else {
                    status_text
                });
            }

            let account = adw::PreferencesGroup::builder().title("Аккаунт").build();
            if let Some(profile) = &profile {
                add_row(
                    &account,
                    "Уровень привилегий",
                    &profile.privilege_level.to_string(),
                );
                add_row(&account, "Рейтинг", &format!("{:.0}", profile.rating_score));
                add_row(
                    &account,
                    "Спонсор",
                    if profile.is_sponsor { "да" } else { "нет" },
                );
                add_row(
                    &account,
                    "Онлайн",
                    if profile.is_online { "да" } else { "нет" },
                );
                add_row(&account, "Регистрация", &format_date(profile.register_date));
                if let Some(reason) = profile
                    .ban_reason
                    .as_deref()
                    .filter(|text| !text.is_empty())
                {
                    add_row(&account, "Бан", reason);
                }
            } else if let Some(info) = &info {
                add_row(
                    &account,
                    "Уровень привилегий",
                    &info.privilege_level.to_string(),
                );
                add_row(&account, "Рейтинг", &info.rating_score.to_string());
                add_row(
                    &account,
                    "Спонсор",
                    if info.is_sponsor { "да" } else { "нет" },
                );
                add_row(&account, "ID канала", &info.channel_id.to_string());
            }
            details.append(&account);

            if let Some(profile) = &profile {
                let stats = adw::PreferencesGroup::builder().title("Статистика").build();
                add_row(&stats, "Смотрю", &profile.watching_count.to_string());
                add_row(&stats, "В планах", &profile.plan_count.to_string());
                add_row(&stats, "Просмотрено", &profile.completed_count.to_string());
                add_row(&stats, "Отложено", &profile.hold_on_count.to_string());
                add_row(&stats, "Брошено", &profile.dropped_count.to_string());
                add_row(&stats, "Избранное", &profile.favorite_count.to_string());
                add_row(&stats, "Комментарии", &profile.comment_count.to_string());
                add_row(&stats, "Коллекции", &profile.collection_count.to_string());
                add_row(&stats, "Друзья", &profile.friend_count.to_string());
                add_row(
                    &stats,
                    "Просмотрено эпизодов",
                    &profile.watched_episode_count.to_string(),
                );
                add_row(
                    &stats,
                    "Время просмотра",
                    &format_watch_time(profile.watched_time),
                );
                details.append(&stats);

                let binds = adw::PreferencesGroup::builder().title("Привязки").build();
                add_row(
                    &binds,
                    "Google",
                    if profile.is_google_bound {
                        "да"
                    } else {
                        "нет"
                    },
                );
                add_row(
                    &binds,
                    "VK",
                    if profile.is_vk_bound {
                        "да"
                    } else {
                        "нет"
                    },
                );
                add_row(
                    &binds,
                    "Telegram",
                    if profile.is_telegram_bound {
                        "да"
                    } else {
                        "нет"
                    },
                );
                add_row(
                    &binds,
                    "Yandex",
                    if profile.is_yandex_bound {
                        "да"
                    } else {
                        "нет"
                    },
                );
                details.append(&binds);

                let friends = adw::PreferencesGroup::builder().title("Друзья").build();
                if profile.friends_preview.is_empty() {
                    add_row(&friends, "Пока никого", "");
                } else {
                    for friend in &profile.friends_preview {
                        add_row(&friends, &friend.login, "");
                    }
                }
                details.append(&friends);
            }
        }
    });

    let load: Rc<dyn Fn()> = {
        let state = state.clone();
        let status = status.clone();
        let render = render.clone();
        Rc::new(move || {
            let client = state.client();
            let profile_id = state.profile_id();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => {
                        let api = ProfileApi::new(&client);
                        match profile_id {
                            Some(id) => api
                                .profile(id)
                                .await
                                .map(|response| (response.profile, None))
                                .map_err(|error| error.to_string()),
                            None => api
                                .info()
                                .await
                                .map(|info| (None, Some(info)))
                                .map_err(|error| error.to_string()),
                        }
                    }
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let state = state.clone();
                let status = status.clone();
                let render = render.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok((profile, info))) => {
                            if let Some(profile) = &profile {
                                state.set_profile(Some(profile.clone()));
                            }
                            status.set_text("");
                            render(profile, info);
                        }
                        Ok(Err(message)) => status.set_text(&message),
                        Err(_) => {}
                    }
                }
            });
        })
    };

    refresh.connect_clicked({
        let load = load.clone();
        move |_| load()
    });
    scroller.connect_map(move |_| load());

    scroller.upcast()
}
