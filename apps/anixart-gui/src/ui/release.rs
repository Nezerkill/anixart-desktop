use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::{CatalogApi, FavoriteApi, ProfileListApi};
use libadwaita as adw;

use super::episodes::PlaySink;
use crate::{images, runtime, state::AppState};

const LIST_STATUS_LABELS: [&str; 6] = [
    "Не в списке",
    "Смотрю",
    "В планах",
    "Просмотрено",
    "Отложено",
    "Брошено",
];

fn sync_favorite_button(button: &gtk::Button, is_favorite: bool) {
    if is_favorite {
        button.set_label("В избранном ★");
        button.add_css_class("suggested-action");
    } else {
        button.set_label("В избранное");
        button.remove_css_class("suggested-action");
    }
}

/// Страница релиза: десктопная шапка (постер с рейтингом, теги жанров, закладки, описание),
/// сетка эпизодов и комментарии.
pub fn page(state: &AppState, id: i64, sink: PlaySink) -> adw::NavigationPage {
    let picture = gtk::Picture::new();
    picture.set_size_request(210, 296);
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_overflow(gtk::Overflow::Hidden);
    picture.add_css_class("poster-rounded");

    let rating_badge = gtk::Label::new(None);
    rating_badge.add_css_class("rating-overlay");
    rating_badge.set_halign(gtk::Align::End);
    rating_badge.set_valign(gtk::Align::Start);
    rating_badge.set_margin_top(8);
    rating_badge.set_margin_end(8);
    rating_badge.set_visible(false);

    let poster_overlay = gtk::Overlay::new();
    poster_overlay.set_valign(gtk::Align::Start);
    poster_overlay.set_child(Some(&picture));
    poster_overlay.add_overlay(&rating_badge);

    let title = gtk::Label::new(Some("Загрузка…"));
    title.set_xalign(0.0);
    title.add_css_class("title-1");
    title.set_wrap(true);

    let subtitle_orig = gtk::Label::new(None);
    subtitle_orig.set_xalign(0.0);
    subtitle_orig.add_css_class("dim-label");
    subtitle_orig.add_css_class("caption");
    subtitle_orig.set_wrap(true);
    subtitle_orig.set_visible(false);

    let meta_pills = adw::WrapBox::new();
    meta_pills.set_child_spacing(6);
    meta_pills.set_line_spacing(6);
    let genres_flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(10)
        .row_spacing(6)
        .column_spacing(6)
        .build();
    genres_flow.set_visible(false);

    let description = gtk::Label::new(None);
    description.set_xalign(0.0);
    description.set_wrap(true);
    description.set_selectable(true);

    let is_favorite = Rc::new(Cell::new(false));
    let favorite = gtk::Button::with_label("В избранное");
    favorite.add_css_class("pill");
    favorite.set_sensitive(false);

    let list_status = Rc::new(Cell::new(None::<i32>));
    let updating_list = Rc::new(Cell::new(false));
    let list_dropdown = gtk::DropDown::from_strings(&LIST_STATUS_LABELS);
    list_dropdown.set_sensitive(false);

    let action_status = gtk::Label::new(None);
    action_status.set_xalign(0.0);
    action_status.set_wrap(true);
    action_status.add_css_class("caption");
    action_status.add_css_class("dim-label");
    action_status.set_visible(false);
    let retry_release = gtk::Button::with_label("Повторить");
    retry_release.add_css_class("pill");
    retry_release.set_halign(gtk::Align::Start);
    retry_release.set_visible(false);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_margin_top(4);
    actions.append(&favorite);
    actions.append(&list_dropdown);

    let info_col = gtk::Box::new(gtk::Orientation::Vertical, 8);
    info_col.set_hexpand(true);
    info_col.append(&title);
    info_col.append(&subtitle_orig);
    info_col.append(&meta_pills);
    info_col.append(&genres_flow);
    info_col.append(&actions);
    info_col.append(&action_status);
    info_col.append(&retry_release);
    info_col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    info_col.append(&description);

    let hero = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    hero.add_css_class("card");
    hero.add_css_class("release-hero");
    hero.append(&poster_overlay);
    hero.append(&info_col);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 16);
    content.set_margin_top(16);
    content.set_margin_bottom(24);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.append(&hero);

    favorite.connect_clicked({
        let state = state.clone();
        let button = favorite.clone();
        let status = action_status.clone();
        let is_favorite = is_favorite.clone();
        move |_| {
            let currently_fav = is_favorite.get();
            button.set_sensitive(false);
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => {
                        let api = FavoriteApi::new(&client);
                        let req = if currently_fav {
                            api.delete(id).await
                        } else {
                            api.add(id).await
                        };
                        req.map(|_| !currently_fav)
                            .map_err(|error| error.to_string())
                    }
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let button = button.clone();
                let status = status.clone();
                let is_favorite = is_favorite.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(new_state)) => {
                            is_favorite.set(new_state);
                            sync_favorite_button(&button, new_state);
                            status.set_text(if new_state {
                                "Добавлено в избранное"
                            } else {
                                "Удалено из избранного"
                            });
                            status.set_visible(true);
                        }
                        Ok(Err(message)) => {
                            status.set_text(&message);
                            status.set_visible(true);
                        }
                        Err(_) => {}
                    }
                    button.set_sensitive(true);
                }
            });
        }
    });

    list_dropdown.connect_selected_notify({
        let state = state.clone();
        let status = action_status.clone();
        let list_status = list_status.clone();
        let updating_list = updating_list.clone();
        move |dropdown| {
            if updating_list.get() {
                return;
            }
            let selected = dropdown.selected() as i32;
            let previous = list_status.get();
            let desired = if (1..=5).contains(&selected) {
                Some(selected)
            } else {
                None
            };
            if desired == previous {
                return;
            }
            dropdown.set_sensitive(false);
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => {
                        let api = ProfileListApi::new(&client);
                        let req = match desired {
                            Some(new_status) => api.add(new_status, id).await,
                            None => match previous {
                                Some(old_status) => api.delete(old_status, id).await,
                                None => Ok(anixart_api::models::Response { code: 0 }),
                            },
                        };
                        req.map(|_| ()).map_err(|error| error.to_string())
                    }
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let dropdown = dropdown.clone();
                let status = status.clone();
                let list_status = list_status.clone();
                let updating_list = updating_list.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(())) => {
                            list_status.set(desired);
                            match desired {
                                Some(index) => status.set_text(&format!(
                                    "Статус: {}",
                                    LIST_STATUS_LABELS[index as usize]
                                )),
                                None => status.set_text("Удалено из списка"),
                            }
                            status.set_visible(true);
                        }
                        Ok(Err(message)) => {
                            updating_list.set(true);
                            dropdown.set_selected(previous.unwrap_or(0) as u32);
                            updating_list.set(false);
                            status.add_css_class("error");
                            status.remove_css_class("dim-label");
                            status.set_text(&message);
                            status.set_visible(true);
                        }
                        Err(_) => {
                            updating_list.set(true);
                            dropdown.set_selected(previous.unwrap_or(0) as u32);
                            updating_list.set(false);
                        }
                    }
                    dropdown.set_sensitive(true);
                }
            });
        }
    });

    let release_title = Rc::new(RefCell::new(format!("Релиз #{id}")));
    content.append(&super::episodes::section(
        state,
        id,
        release_title.clone(),
        sink,
    ));
    content.append(&super::comments::section(state, id));

    let page = super::style::detail_page("Релиз", &content);

    let load_release: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let page = page.clone();
        let release_title = release_title.clone();
        let title = title.clone();
        let subtitle_orig = subtitle_orig.clone();
        let rating_badge = rating_badge.clone();
        let meta_pills = meta_pills.clone();
        let genres_flow = genres_flow.clone();
        let description = description.clone();
        let picture = picture.clone();
        let is_favorite = is_favorite.clone();
        let favorite = favorite.clone();
        let list_status = list_status.clone();
        let updating_list = updating_list.clone();
        let list_dropdown = list_dropdown.clone();
        let action_status = action_status.clone();
        let retry_release = retry_release.clone();
        move || {
            title.set_text("Загрузка…");
            action_status.set_visible(false);
            action_status.remove_css_class("error");
            action_status.add_css_class("dim-label");
            retry_release.set_visible(false);
            while let Some(child) = meta_pills.first_child() {
                meta_pills.remove(&child);
            }
            while let Some(child) = genres_flow.first_child() {
                genres_flow.remove(&child);
            }
            genres_flow.set_visible(false);

            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => CatalogApi::new(&client)
                        .release(id, true)
                        .await
                        .map_err(|error| error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let state = state.clone();
                let page = page.clone();
                let release_title = release_title.clone();
                let title = title.clone();
                let subtitle_orig = subtitle_orig.clone();
                let rating_badge = rating_badge.clone();
                let meta_pills = meta_pills.clone();
                let genres_flow = genres_flow.clone();
                let description = description.clone();
                let picture = picture.clone();
                let is_favorite = is_favorite.clone();
                let favorite = favorite.clone();
                let list_status = list_status.clone();
                let updating_list = updating_list.clone();
                let list_dropdown = list_dropdown.clone();
                let action_status = action_status.clone();
                let retry_release = retry_release.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(response)) => {
                            if let Some(release) = response.release {
                                let title_text = if release.title_ru.is_empty() {
                                    release.title_original.as_str()
                                } else {
                                    release.title_ru.as_str()
                                };
                                *release_title.borrow_mut() = title_text.to_owned();
                                title.set_text(title_text);
                                page.set_title(title_text);
                                if !release.title_original.is_empty()
                                    && release.title_original != title_text
                                {
                                    subtitle_orig.set_text(&release.title_original);
                                    subtitle_orig.set_visible(true);
                                }
                                if release.grade > 0.0 {
                                    rating_badge.set_text(&format!("★ {:.2}", release.grade));
                                    rating_badge.set_visible(true);
                                }

                                let add_pill = |text: &str| {
                                    let pill = gtk::Label::new(Some(text));
                                    pill.add_css_class("meta-pill");
                                    pill.add_css_class("dim-label");
                                    meta_pills.append(&pill);
                                };
                                if !release.year.is_empty() {
                                    add_pill(&release.year);
                                }
                                if let Some(st) =
                                    release.status.as_ref().filter(|s| !s.name.is_empty())
                                {
                                    add_pill(&st.name);
                                }
                                if let Some(ep_total) = release.episodes_total.filter(|&n| n > 0) {
                                    add_pill(&format!("{ep_total} эп."));
                                }
                                if !release.studio.trim().is_empty() {
                                    add_pill(release.studio.trim());
                                }
                                if release.vote_count > 0 {
                                    add_pill(&format!("голосов: {}", release.vote_count));
                                }

                                let genres: Vec<&str> = release
                                    .genres
                                    .split(',')
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                if !genres.is_empty() {
                                    for genre in genres {
                                        let chip = gtk::Label::new(Some(genre));
                                        chip.add_css_class("genre-chip");
                                        chip.add_css_class("dim-label");
                                        genres_flow.insert(&chip, -1);
                                    }
                                    genres_flow.set_visible(true);
                                }

                                description.set_text(&release.description);
                                images::load_sized(&release.image, &picture, 320, 450);

                                let authed = state.is_authed();
                                is_favorite.set(release.is_favorite);
                                sync_favorite_button(&favorite, release.is_favorite);
                                favorite.set_sensitive(authed);
                                favorite.set_tooltip_text(if authed {
                                    None
                                } else {
                                    Some("Войдите в аккаунт")
                                });

                                let current_status =
                                    release.profile_list_status.filter(|s| (1..=5).contains(s));
                                list_status.set(current_status);
                                updating_list.set(true);
                                list_dropdown.set_selected(current_status.unwrap_or(0) as u32);
                                updating_list.set(false);
                                list_dropdown.set_sensitive(authed);
                                list_dropdown.set_tooltip_text(if authed {
                                    None
                                } else {
                                    Some("Войдите в аккаунт")
                                });
                            } else {
                                title.set_text("Релиз не найден");
                            }
                        }
                        Ok(Err(message)) => {
                            title.set_text("Не удалось загрузить релиз");
                            action_status.add_css_class("error");
                            action_status.remove_css_class("dim-label");
                            action_status.set_text(&message);
                            action_status.set_visible(true);
                            retry_release.set_visible(true);
                        }
                        Err(_) => {
                            title.set_text("Загрузка отменена");
                            retry_release.set_visible(true);
                        }
                    }
                }
            });
        }
    });

    retry_release.connect_clicked({
        let load_release = load_release.clone();
        move |_| load_release()
    });
    load_release();

    page
}
