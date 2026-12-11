use adw::prelude::*;
use anixart_api::endpoints::{CatalogApi, FavoriteApi, ProfileListApi};
use libadwaita as adw;

use super::episodes::PlaySink;
use crate::{images, runtime, state::AppState};

/// Страница релиза: постер, название, метаданные и описание.
pub fn page(state: &AppState, id: i64, sink: PlaySink) -> adw::NavigationPage {
    let picture = gtk::Picture::new();
    picture.set_size_request(180, 250);
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_halign(gtk::Align::Start);

    let title = gtk::Label::new(Some("Загрузка…"));
    title.set_xalign(0.0);
    title.add_css_class("title-1");
    title.set_wrap(true);

    let meta = gtk::Label::new(None);
    meta.set_xalign(0.0);
    meta.add_css_class("dim-label");

    let description = gtk::Label::new(None);
    description.set_xalign(0.0);
    description.set_wrap(true);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.append(&picture);
    content.append(&title);
    content.append(&meta);
    content.append(&description);

    let favorite = gtk::Button::with_label("В избранное");
    favorite.add_css_class("pill");
    let watching = gtk::Button::with_label("Смотрю");
    watching.add_css_class("pill");
    let action_status = gtk::Label::new(None);
    action_status.set_xalign(0.0);
    action_status.add_css_class("dim-label");
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.append(&favorite);
    actions.append(&watching);
    content.append(&actions);
    content.append(&action_status);

    favorite.connect_clicked({
        let state = state.clone();
        let button = favorite.clone();
        let status = action_status.clone();
        move |_| {
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => FavoriteApi::new(&client)
                        .add(id)
                        .await
                        .map(|_| ())
                        .map_err(|error| error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let button = button.clone();
                let status = status.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(())) => {
                            button.set_label("В избранном");
                            status.set_text("Добавлено в избранное");
                        }
                        Ok(Err(message)) => status.set_text(&message),
                        Err(_) => {}
                    }
                }
            });
        }
    });

    watching.connect_clicked({
        let state = state.clone();
        let button = watching.clone();
        let status = action_status.clone();
        move |_| {
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => ProfileListApi::new(&client)
                        .add(1, id)
                        .await
                        .map(|_| ())
                        .map_err(|error| error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let button = button.clone();
                let status = status.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(())) => {
                            button.set_label("Смотрю ✓");
                            status.set_text("Добавлено в список «Смотрю»");
                        }
                        Ok(Err(message)) => status.set_text(&message),
                        Err(_) => {}
                    }
                }
            });
        }
    });

    content.append(&super::episodes::section(state, id, sink));
    content.append(&super::comments::section(state, id));

    let scroller = gtk::ScrolledWindow::builder()
        .child(&content)
        .vexpand(true)
        .build();
    let page = adw::NavigationPage::builder()
        .title("Релиз")
        .child(&scroller)
        .build();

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
    glib::spawn_future_local(async move {
        match receiver.recv().await {
            Ok(Ok(response)) => {
                if let Some(release) = response.release {
                    title.set_text(if release.title_ru.is_empty() {
                        &release.title_original
                    } else {
                        &release.title_ru
                    });
                    meta.set_text(&format!(
                        "{} · {:.2} · голосов {} · {}",
                        release.year, release.grade, release.vote_count, release.genres
                    ));
                    description.set_text(&release.description);
                    images::load_sized(&release.image, &picture, 180, 250);
                } else {
                    title.set_text("Релиз не найден");
                }
            }
            Ok(Err(message)) => title.set_text(&message),
            Err(_) => title.set_text("Загрузка отменена"),
        }
    });

    page
}
