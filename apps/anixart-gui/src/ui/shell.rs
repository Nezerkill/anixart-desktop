use std::rc::Rc;

use adw::prelude::*;
use anixart_api::store::FileTokenStore;
use libadwaita as adw;

use crate::runtime;
use crate::state::AppState;
use crate::ui::episodes::PlaySink;
use crate::ui::{
    article, bookmarks, channels, collections, feed, home, login, notifications, player_page,
    profile, release, search, settings,
};
use anixart_api::endpoints::NotificationApi;

/// Главное окно: стек «вход / приложение».
pub fn build(
    app: &adw::Application,
    state: AppState,
    store: FileTokenStore,
) -> adw::ApplicationWindow {
    let root = gtk::Stack::new();
    let window_overlay = gtk::Overlay::new();
    window_overlay.set_child(Some(&root));
    let on_logout: Rc<dyn Fn()> = Rc::new({
        let root = root.clone();
        move || root.set_visible_child_name("login")
    });
    root.add_named(
        &build_shell(&state, &store, &window_overlay, on_logout),
        Some("app"),
    );

    let login_page = login::page(
        &state,
        store,
        Rc::new({
            let root = root.clone();
            move || root.set_visible_child_name("app")
        }),
    );
    root.add_named(&login_page, Some("login"));
    let demo = std::env::var("ANIXART_DEMO_VIDEO").is_ok();
    root.set_visible_child_name(if demo || state.is_authed() {
        "app"
    } else {
        "login"
    });

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("AnixArt")
        .default_width(1200)
        .default_height(800)
        .build();
    window.set_content(Some(&window_overlay));
    window
}

fn build_shell(
    state: &AppState,
    store: &FileTokenStore,
    window_overlay: &gtk::Overlay,
    on_logout: Rc<dyn Fn()>,
) -> adw::NavigationSplitView {
    let nav = adw::NavigationView::new();

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);

    let player = player_page::PlayerPage::new(state);
    window_overlay.add_overlay(&player.root);
    let sink = PlaySink {
        open: Rc::new({
            let player = player.clone();
            move |title| {
                player.show(title);
                player.set_status("Получение видеоссылки…");
            }
        }),
        play: Rc::new({
            let player = player.clone();
            move |streams, title, episode| player.play(streams, title, episode)
        }),
        fail: Rc::new({
            let player = player.clone();
            move |message| player.set_status(message)
        }),
        playlist: Rc::new({
            let player = player.clone();
            move |release_id, episodes, index| player.set_playlist(release_id, episodes, index)
        }),
    };

    let on_open: Rc<dyn Fn(i64)> = Rc::new({
        let state = state.clone();
        let nav = nav.clone();
        let sink = sink.clone();
        move |id| nav.push(&release::page(&state, id, sink.clone()))
    });
    stack.add_titled(&home::page(state, on_open.clone()), Some("home"), "Главная");
    stack.add_titled(
        &bookmarks::page(state, on_open.clone()),
        Some("bookmarks"),
        "Закладки",
    );
    let open_collection: Rc<dyn Fn(i64)> = Rc::new({
        let state = state.clone();
        let nav = nav.clone();
        let on_open = on_open.clone();
        move |id| nav.push(&collections::detail(&state, id, on_open.clone()))
    });
    stack.add_titled(
        &collections::page(state, open_collection),
        Some("collections"),
        "Коллекции",
    );
    let open_channel: Rc<dyn Fn(i64)> = Rc::new({
        let state = state.clone();
        let nav = nav.clone();
        move |id| nav.push(&channels::detail(&state, id))
    });
    stack.add_titled(
        &channels::page(state, open_channel),
        Some("channels"),
        "Каналы",
    );
    stack.add_titled(
        &search::page(state, on_open.clone()),
        Some("search"),
        "Поиск",
    );
    let open_article: Rc<dyn Fn(i64)> = Rc::new({
        let state = state.clone();
        let nav = nav.clone();
        move |id| nav.push(&article::page(&state, id))
    });
    stack.add_titled(&feed::page(state, open_article), Some("feed"), "Лента");
    stack.add_titled(
        &notifications::page(state, on_open.clone()),
        Some("notifications"),
        "Уведомления",
    );
    stack.add_titled(&profile::page(state), Some("profile"), "Профиль");
    stack.add_titled(
        &settings::page(state, store, on_logout),
        Some("settings"),
        "Настройки",
    );

    let list = gtk::ListBox::new();
    list.add_css_class("navigation-sidebar");
    for title in [
        "Главная",
        "Закладки",
        "Коллекции",
        "Каналы",
        "Поиск",
        "Лента",
        "Уведомления",
        "Профиль",
        "Настройки",
    ] {
        let row = gtk::ListBoxRow::new();
        let label = gtk::Label::new(Some(title));
        label.set_xalign(0.0);
        label.set_margin_start(12);
        label.set_margin_end(12);
        label.set_margin_top(8);
        label.set_margin_bottom(8);
        row.set_child(Some(&label));
        list.append(&row);
    }
    list.select_row(list.row_at_index(0).as_ref());
    list.connect_row_selected({
        let stack = stack.clone();
        let nav = nav.clone();
        move |_, row| {
            let Some(row) = row else { return };
            // Сначала закрываем открытые поверх страницы (релиз, коллекция, канал…),
            // иначе они остаются на экране при смене раздела.
            nav.pop_to_tag("root");
            let name = match row.index() {
                1 => "bookmarks",
                2 => "collections",
                3 => "channels",
                4 => "search",
                5 => "feed",
                6 => "notifications",
                7 => "profile",
                8 => "settings",
                _ => "home",
            };
            stack.set_visible_child_name(name);
        }
    });

    let sidebar = adw::NavigationPage::builder()
        .title("AnixArt")
        .child(&list)
        .build();
    let content = adw::NavigationPage::builder()
        .title("AnixArt")
        .tag("AnixArt")
        .child(&nav)
        .build();
    nav.push(
        &adw::NavigationPage::builder()
            .title("AnixArt")
            .tag("root")
            .child(&stack)
            .build(),
    );

    // Демо-режим для проверки встроенного плеера: ANIXART_DEMO_VIDEO=<url>.
    if let Ok(url) = std::env::var("ANIXART_DEMO_VIDEO") {
        let stack = stack.clone();
        let player_for_play = player.clone();
        // После map: иначе выбор строки сайдбара переключит стек обратно.
        glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            stack.set_visible_child_name("player");
            player_for_play.play(
                vec![anixart_parsers::Stream {
                    quality: "Default".to_owned(),
                    url,
                }],
                "Демо-видео",
                None,
            );
        });
        let player = player.clone();
        glib::timeout_add_seconds_local_once(6, move || {
            eprintln!("DEMO {}", player.debug_properties());
            std::process::exit(0);
        });
    }

    // Опрос уведомлений: раз в минуту, системное уведомление при росте счётчика.
    let last_count = Rc::new(std::cell::Cell::new(-1i64));
    glib::timeout_add_seconds_local(60, {
        let state = state.clone();
        let last_count = last_count.clone();
        move || {
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => NotificationApi::new(&client)
                        .count()
                        .await
                        .map(|response| response.count)
                        .map_err(|error| error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let last_count = last_count.clone();
                async move {
                    if let Ok(Ok(count)) = receiver.recv().await {
                        let previous = last_count.get();
                        if previous >= 0 && count > previous {
                            let _ = std::process::Command::new("notify-send")
                                .arg("AnixArt")
                                .arg(format!("Новых уведомлений: {count}"))
                                .spawn();
                        }
                        last_count.set(count);
                    }
                }
            });
            glib::ControlFlow::Continue
        }
    });

    let split = adw::NavigationSplitView::builder().build();
    split.set_sidebar(Some(&sidebar));
    split.set_content(Some(&content));
    split
}
