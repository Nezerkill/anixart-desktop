use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::{NotificationApi, ProfileApi};
use anixart_api::store::FileTokenStore;
use libadwaita as adw;

use crate::state::AppState;
use crate::ui::episodes::PlaySink;
use crate::ui::{
    article, bookmarks, channels, collections, downloads, feed, home, login, notifications,
    player_page, profile, release, search, settings, style,
};
use crate::{images, runtime};

type CallbackSlot = Rc<std::cell::RefCell<Option<Rc<dyn Fn()>>>>;

struct ShellHandles {
    split: adw::NavigationSplitView,
    nav: adw::NavigationView,
    search_button: gtk::MenuButton,
    refresh_profile: Rc<dyn Fn()>,
    on_session_reset: Rc<dyn Fn()>,
}

const SECTIONS: [(&str, &str, &str); 7] = [
    ("home", "Главная", "go-home-symbolic"),
    ("bookmarks", "Закладки", "user-bookmarks-symbolic"),
    ("collections", "Коллекции", "folder-symbolic"),
    ("channels", "Каналы", "system-users-symbolic"),
    ("feed", "Лента", "view-list-symbolic"),
    ("profile", "Профиль", "avatar-default-symbolic"),
    ("settings", "Настройки", "emblem-system-symbolic"),
];

/// Главное окно: стек «вход / приложение».
pub fn build(
    app: &adw::Application,
    state: AppState,
    store: FileTokenStore,
) -> adw::ApplicationWindow {
    style::install();

    let root = gtk::Stack::new();
    root.set_transition_type(gtk::StackTransitionType::Crossfade);
    root.set_transition_duration(160);

    let player = player_page::PlayerPage::new(&state);

    // Негомогенный Stack между оболочкой и плеером: пока открыт плеер (особенно в PiP),
    // фоновый интерфейс не участвует в расчёте min-size окна, и Hyprland может сжать окно до 480×270.
    let window_stack = gtk::Stack::new();
    window_stack.set_hhomogeneous(false);
    window_stack.set_vhomogeneous(false);
    window_stack.add_named(&root, Some("shell"));
    window_stack.add_named(&player.root, Some("player"));
    window_stack.set_visible_child_name("shell");

    player.set_on_opened(Rc::new({
        let window_stack = window_stack.clone();
        move || window_stack.set_visible_child_name("player")
    }));

    let session_reset_slot: CallbackSlot = Rc::new(std::cell::RefCell::new(None));
    let on_logout: Rc<dyn Fn()> = Rc::new({
        let root = root.clone();
        let player = player.clone();
        let session_reset_slot = session_reset_slot.clone();
        move || {
            player.close();
            if let Some(reset) = session_reset_slot.borrow().as_ref() {
                reset();
            }
            root.set_visible_child_name("login");
        }
    });
    let handles = build_shell(&state, &store, &player, &window_stack, on_logout);
    *session_reset_slot.borrow_mut() = Some(handles.on_session_reset.clone());
    root.add_named(&handles.split, Some("app"));

    let login_page = login::page(
        &state,
        store,
        Rc::new({
            let root = root.clone();
            let refresh_profile = handles.refresh_profile.clone();
            move || {
                refresh_profile();
                root.set_visible_child_name("app");
            }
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
        .default_width(1240)
        .default_height(820)
        .build();
    window.set_content(Some(&window_stack));
    window.connect_fullscreened_notify({
        let player = player.clone();
        move |win| player.sync_fullscreen_icon(win.is_fullscreen())
    });

    // Адаптивное сворачивание сайдбара на узком окне (удобно в тайловых WM).
    let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        760.0,
        adw::LengthUnit::Sp,
    ));
    breakpoint.add_setter(&handles.split, "collapsed", Some(&true.to_value()));
    window.add_breakpoint(breakpoint);

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed({
        let player = player.clone();
        let root = root.clone();
        let nav = handles.nav.clone();
        let search_button = handles.search_button.clone();
        move |_, key, _, modifier| {
            if player.handle_key(key, modifier) {
                return glib::Propagation::Stop;
            }
            if root.visible_child_name().as_deref() != Some("app") {
                return glib::Propagation::Proceed;
            }
            if modifier.contains(gtk::gdk::ModifierType::CONTROL_MASK)
                && matches!(
                    key.to_unicode(),
                    Some('f' | 'F' | 'k' | 'K' | 'а' | 'А' | 'л' | 'Л')
                )
            {
                if !search_button.is_mapped() {
                    nav.pop_to_tag("root");
                    let btn = search_button.clone();
                    glib::idle_add_local_once(move || {
                        if btn.is_mapped() {
                            btn.popup();
                        }
                    });
                } else {
                    search_button.popup();
                }
                return glib::Propagation::Stop;
            }
            if modifier.contains(gtk::gdk::ModifierType::ALT_MASK) && key == gtk::gdk::Key::Left {
                nav.pop();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);

    window
}

fn build_shell(
    state: &AppState,
    store: &FileTokenStore,
    player: &player_page::PlayerPage,
    window_stack: &gtk::Stack,
    on_logout: Rc<dyn Fn()>,
) -> ShellHandles {
    let nav = adw::NavigationView::new();

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(140);

    let sink = PlaySink {
        open: Rc::new({
            let player = player.clone();
            move |title| {
                let token = player.show(title);
                player.set_status("Получение видеоссылки…");
                token
            }
        }),
        play: Rc::new({
            let player = player.clone();
            move |parsed, title, episode| player.play(parsed, title, episode)
        }),
        play_local: Rc::new({
            let player = player.clone();
            move |path, title, episode| player.play_local(path, title, episode)
        }),
        fail: Rc::new({
            let player = player.clone();
            move |message| player.set_error(message)
        }),
        playlist: Rc::new({
            let player = player.clone();
            move |release_id, episodes, index| player.set_playlist(release_id, episodes, index)
        }),
        clear_playlist: Rc::new({
            let player = player.clone();
            move || player.clear_playlist()
        }),
        close: Rc::new({
            let player = player.clone();
            move || player.close()
        }),
        is_token_current: Rc::new({
            let player = player.clone();
            move |token| player.is_token_current(token)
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
    let open_article: Rc<dyn Fn(i64)> = Rc::new({
        let state = state.clone();
        let nav = nav.clone();
        move |id| nav.push(&article::page(&state, id))
    });
    stack.add_titled(&feed::page(state, open_article), Some("feed"), "Лента");
    stack.add_titled(
        &profile::page(state, on_open.clone()),
        Some("profile"),
        "Профиль",
    );
    let on_upscale: Rc<dyn Fn(crate::upscale::UpscaleMode)> = Rc::new({
        let player = player.clone();
        move |mode| player.set_upscale(mode)
    });
    let on_deband: Rc<dyn Fn(bool)> = Rc::new({
        let player = player.clone();
        move |enabled| player.set_deband(enabled)
    });
    let on_dev_overlay: Rc<dyn Fn(bool)> = Rc::new({
        let player = player.clone();
        move |enabled| player.set_dev_overlay(enabled)
    });
    stack.add_titled(
        &settings::page(
            state,
            store,
            on_logout,
            on_upscale,
            on_deband,
            on_dev_overlay,
        ),
        Some("settings"),
        "Настройки",
    );

    let list = gtk::ListBox::new();
    list.add_css_class("navigation-sidebar");

    for (_, title, icon_name) in SECTIONS {
        let row = gtk::ListBoxRow::new();
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        line.set_margin_start(8);
        line.set_margin_end(8);
        line.set_margin_top(6);
        line.set_margin_bottom(6);

        let icon = gtk::Image::from_icon_name(icon_name);
        let label = gtk::Label::new(Some(title));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        line.append(&icon);
        line.append(&label);
        row.set_child(Some(&line));
        list.append(&row);
    }

    let content_title = adw::WindowTitle::new("Главная", "");
    let content_header = adw::HeaderBar::new();
    content_header.set_title_widget(Some(&content_title));
    let (notif_button, notif_badge) = notifications::button(state, on_open.clone());
    let downloads_button = downloads::button(state, sink.clone());
    let search_button = search::button(state, on_open.clone());
    content_header.pack_end(&notif_button);
    content_header.pack_end(&downloads_button);
    content_header.pack_end(&search_button);

    let root_toolbar = adw::ToolbarView::new();
    root_toolbar.add_top_bar(&content_header);
    root_toolbar.set_content(Some(&stack));

    let root_page = adw::NavigationPage::builder()
        .title("Главная")
        .tag("root")
        .child(&root_toolbar)
        .build();
    nav.push(&root_page);

    let split = adw::NavigationSplitView::builder()
        .min_sidebar_width(210.0)
        .max_sidebar_width(260.0)
        .show_content(true)
        .build();

    let current_section = Rc::new(std::cell::Cell::new(0usize));
    list.select_row(list.row_at_index(0).as_ref());

    let open_section: Rc<dyn Fn(usize)> = Rc::new({
        let stack = stack.clone();
        let nav = nav.clone();
        let content_title = content_title.clone();
        let root_page = root_page.clone();
        let split = split.clone();
        let current_section = current_section.clone();
        move |idx| {
            current_section.set(idx);
            nav.pop_to_tag("root");
            let (name, title, _) = SECTIONS.get(idx).copied().unwrap_or(SECTIONS[0]);
            stack.set_visible_child_name(name);
            content_title.set_title(title);
            root_page.set_title(title);
            if split.is_collapsed() {
                split.set_show_content(true);
            }
        }
    });

    // Реакция на смену раздела: сбрасываем стек `nav` только если реально перешли в другой раздел,
    // чтобы возврат фокуса / выход из полноэкранного плеера не закрывал открытый релиз.
    list.connect_row_selected({
        let current_section = current_section.clone();
        let open_section = open_section.clone();
        move |_, row| {
            let Some(row) = row else { return };
            let idx = row.index().max(0) as usize;
            if idx == current_section.get() {
                return;
            }
            open_section(idx);
        }
    });

    // Явный клик по уже активному разделу в сайдбаре возвращает на корень раздела.
    list.connect_row_activated({
        let open_section = open_section.clone();
        move |_, row| {
            let idx = row.index().max(0) as usize;
            open_section(idx);
        }
    });

    // После закрытия плеера возвращаемся к оболочке и фокусируем открытую страницу контента,
    // а не сайдбар.
    player.set_on_closed(Rc::new({
        let window_stack = window_stack.clone();
        let nav = nav.clone();
        let split = split.clone();
        move || {
            window_stack.set_visible_child_name("shell");
            split.set_show_content(true);
            if let Some(page) = nav.visible_page() {
                page.grab_focus();
            }
        }
    }));

    let sidebar_header = adw::HeaderBar::new();
    sidebar_header.set_title_widget(Some(&adw::WindowTitle::new("AnixArt", "Desktop")));
    let sidebar_scroller = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();

    // Компактная карточка профиля внизу сайдбара для быстрого перехода в «Профиль».
    let initial_login = state
        .profile()
        .map(|p| p.login)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if state.is_authed() {
                "Мой профиль".to_owned()
            } else {
                "Гость".to_owned()
            }
        });
    let mini_avatar = adw::Avatar::new(34, Some(&initial_login), true);
    let mini_name = gtk::Label::new(Some(&initial_login));
    mini_name.add_css_class("heading");
    mini_name.set_xalign(0.0);
    mini_name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let mini_sub = gtk::Label::new(Some(if state.is_authed() {
        "Открыть профиль"
    } else {
        "Вход не выполнен"
    }));
    mini_sub.add_css_class("caption");
    mini_sub.add_css_class("dim-label");
    mini_sub.set_xalign(0.0);
    let mini_text = gtk::Box::new(gtk::Orientation::Vertical, 1);
    mini_text.set_hexpand(true);
    mini_text.set_valign(gtk::Align::Center);
    mini_text.append(&mini_name);
    mini_text.append(&mini_sub);
    let mini_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    mini_row.append(&mini_avatar);
    mini_row.append(&mini_text);
    let mini_profile_btn = gtk::Button::new();
    mini_profile_btn.add_css_class("flat");
    mini_profile_btn.add_css_class("sidebar-profile-btn");
    mini_profile_btn.set_child(Some(&mini_row));
    mini_profile_btn.connect_clicked({
        let list = list.clone();
        let open_section = open_section.clone();
        move |_| {
            if let Some(row) = list.row_at_index(5) {
                list.select_row(Some(&row));
            }
            open_section(5);
        }
    });

    let refresh_profile: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let mini_avatar = mini_avatar.clone();
        let mini_name = mini_name.clone();
        let mini_sub = mini_sub.clone();
        move || {
            if !state.is_authed() {
                mini_name.set_text("Гость");
                mini_avatar.set_text(Some("Гость"));
                mini_avatar.set_custom_image(gtk::gdk::Paintable::NONE);
                mini_sub.set_text("Вход не выполнен");
                return;
            }
            mini_sub.set_text("Открыть профиль");
            if let Some(prof) = state.profile() {
                if !prof.login.is_empty() {
                    mini_name.set_text(&prof.login);
                    mini_avatar.set_text(Some(&prof.login));
                }
            }
            let Some(profile_id) = state.profile_id() else {
                return;
            };
            let expected_epoch = state.session_epoch();
            let client = state.client();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let res = match client {
                    Ok(c) => ProfileApi::new(&c)
                        .profile(profile_id)
                        .await
                        .ok()
                        .and_then(|r| r.profile),
                    Err(_) => None,
                };
                let _ = sender.send(res).await;
            });
            glib::spawn_future_local({
                let state = state.clone();
                let mini_avatar = mini_avatar.clone();
                let mini_name = mini_name.clone();
                let mini_sub = mini_sub.clone();
                async move {
                    if let Ok(Some(prof)) = receiver.recv().await {
                        if !state.is_authed()
                            || state.profile_id() != Some(profile_id)
                            || state.session_epoch() != expected_epoch
                        {
                            return;
                        }
                        if !prof.login.is_empty() {
                            mini_name.set_text(&prof.login);
                            mini_avatar.set_text(Some(&prof.login));
                        }
                        if prof.watched_episode_count > 0 {
                            mini_sub.set_text(&format!("Серий: {}", prof.watched_episode_count));
                        }
                        if let Some(url) = prof.avatar.as_deref().filter(|s| !s.is_empty()) {
                            let weak = mini_avatar.downgrade();
                            let state_check = state.clone();
                            images::load_texture(url, 68, 68, move |tex| {
                                if state_check.session_epoch() == expected_epoch {
                                    if let Some(av) = weak.upgrade() {
                                        av.set_custom_image(Some(&tex));
                                    }
                                }
                            });
                        }
                        state.set_profile(Some(prof));
                    }
                }
            });
        }
    });
    refresh_profile();

    let sidebar_toolbar = adw::ToolbarView::new();
    sidebar_toolbar.add_top_bar(&sidebar_header);
    sidebar_toolbar.set_content(Some(&sidebar_scroller));
    sidebar_toolbar.add_bottom_bar(&mini_profile_btn);

    let sidebar = adw::NavigationPage::builder()
        .title("AnixArt")
        .child(&sidebar_toolbar)
        .build();
    let content = adw::NavigationPage::builder()
        .title("AnixArt")
        .tag("AnixArt")
        .child(&nav)
        .build();

    // Демо-режим для проверки встроенного плеера: ANIXART_DEMO_VIDEO=<url>.
    if let Ok(url) = std::env::var("ANIXART_DEMO_VIDEO") {
        let player_for_play = player.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            player_for_play.play(
                anixart_parsers::ParsedVideo {
                    streams: vec![anixart_parsers::Stream {
                        quality: "Default".to_owned(),
                        url,
                    }],
                    cookie: None,
                    referer: None,
                },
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

    // Опрос уведомлений: сразу после запуска и далее раз в минуту (при наличии авторизации).
    let last_count = Rc::new(std::cell::Cell::new(-1i64));
    let poll_notifications: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let last_count = last_count.clone();
        let notif_badge = notif_badge.clone();
        move || {
            if !state.is_authed() {
                last_count.set(-1);
                notif_badge.set_visible(false);
                return;
            }
            let expected_epoch = state.session_epoch();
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
                let state = state.clone();
                let last_count = last_count.clone();
                let notif_badge = notif_badge.clone();
                async move {
                    if let Ok(Ok(count)) = receiver.recv().await {
                        if !state.is_authed() || state.session_epoch() != expected_epoch {
                            return;
                        }
                        if count > 0 {
                            notif_badge.set_text(&count.to_string());
                            notif_badge.set_visible(true);
                        } else {
                            notif_badge.set_visible(false);
                        }
                        let previous = last_count.get();
                        if previous >= 0 && count > previous {
                            let _ = std::process::Command::new("notify-send")
                                .args([
                                    "-a",
                                    "AnixArt",
                                    "-i",
                                    crate::APP_ID,
                                    "AnixArt",
                                    &format!("Новых уведомлений: {count}"),
                                ])
                                .spawn();
                        }
                        last_count.set(count);
                    }
                }
            });
        }
    });
    glib::timeout_add_seconds_local_once(1, {
        let poll = poll_notifications.clone();
        move || poll()
    });
    let poll_timer = Rc::new(std::cell::RefCell::new(Some(
        glib::timeout_add_seconds_local(60, {
            let poll = poll_notifications.clone();
            move || {
                poll();
                glib::ControlFlow::Continue
            }
        }),
    )));
    split.connect_destroy({
        let poll_timer = poll_timer.clone();
        move |_| {
            if let Some(id) = poll_timer.borrow_mut().take() {
                id.remove();
            }
        }
    });

    let on_session_reset: Rc<dyn Fn()> = Rc::new({
        let nav = nav.clone();
        let list = list.clone();
        let open_section = open_section.clone();
        let last_count = last_count.clone();
        let notif_badge = notif_badge.clone();
        let refresh_profile = refresh_profile.clone();
        move || {
            last_count.set(-1);
            notif_badge.set_visible(false);
            nav.pop_to_tag("root");
            if let Some(row) = list.row_at_index(0) {
                list.select_row(Some(&row));
            }
            open_section(0);
            refresh_profile();
        }
    });

    split.set_sidebar(Some(&sidebar));
    split.set_content(Some(&content));
    ShellHandles {
        split,
        nav,
        search_button,
        refresh_profile,
        on_session_reset,
    }
}
