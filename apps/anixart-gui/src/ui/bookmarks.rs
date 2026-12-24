use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::{FavoriteApi, HistoryApi, ProfileListApi};
use anixart_api::models::{PageableResponse, Release};
use anixart_api::ApiClient;
use libadwaita as adw;

use crate::ui::style;
use crate::{runtime, state::AppState};

#[derive(Clone, Copy)]
enum Kind {
    History,
    Favorites,
    Status(i32),
}

async fn fetch(
    kind: Kind,
    client: &ApiClient,
    page: u32,
) -> Result<PageableResponse<Release>, String> {
    let result = match kind {
        Kind::History => HistoryApi::new(client).history(page).await,
        Kind::Favorites => FavoriteApi::new(client).favorites(page, None).await,
        Kind::Status(status) => ProfileListApi::new(client).profile_list(status, page).await,
    };
    result.map_err(|error| error.to_string())
}

/// Вкладка «Закладки»: история, избранное и списки статусов в виде сетки постер-карточек.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(140);

    let tabs = [
        ("history", "История", Kind::History),
        ("favorites", "Избранное", Kind::Favorites),
        ("watching", "Смотрю", Kind::Status(1)),
        ("plan", "В планах", Kind::Status(2)),
        ("completed", "Просмотрено", Kind::Status(3)),
        ("hold", "Отложено", Kind::Status(4)),
        ("dropped", "Брошено", Kind::Status(5)),
    ];
    type ReloadFn = Rc<dyn Fn()>;
    let mut refreshers: Vec<(&'static str, ReloadFn)> = Vec::with_capacity(tabs.len());
    for (name, _, kind) in tabs {
        let (widget, reload) = tab(state, kind, on_open.clone());
        stack.add_named(&widget, Some(name));
        refreshers.push((name, reload));
    }

    let tab_defs: Vec<(&str, &str)> = tabs.iter().map(|(n, t, _)| (*n, *t)).collect();
    let switcher = style::segmented_switcher(&stack, &tab_defs);
    let switcher_scroller = gtk::ScrolledWindow::builder()
        .child(&switcher)
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .hexpand(true)
        .build();

    let refresh = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Обновить раздел")
        .valign(gtk::Align::Center)
        .build();
    refresh.connect_clicked({
        let stack = stack.clone();
        move |_| {
            if let Some(current) = stack.visible_child_name() {
                if let Some((_, reload)) = refreshers.iter().find(|(n, _)| *n == current.as_str()) {
                    reload();
                }
            }
        }
    });

    let top_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    top_bar.set_margin_top(12);
    top_bar.set_margin_bottom(8);
    top_bar.set_margin_start(12);
    top_bar.set_margin_end(12);
    top_bar.append(&switcher_scroller);
    top_bar.append(&refresh);

    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    container.append(&top_bar);
    container.append(&stack);
    container.upcast()
}

fn tab(state: &AppState, kind: Kind, on_open: Rc<dyn Fn(i64)>) -> (gtk::Widget, Rc<dyn Fn()>) {
    let grid = gtk::FlowBox::builder()
        .max_children_per_line(8)
        .min_children_per_line(2)
        .selection_mode(gtk::SelectionMode::None)
        .row_spacing(12)
        .column_spacing(12)
        .homogeneous(true)
        .margin_top(8)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();

    let more = gtk::Button::with_label("Показать ещё");
    more.add_css_class("pill");
    more.set_halign(gtk::Align::Center);
    more.set_margin_bottom(16);
    more.set_visible(false);

    let err_label = gtk::Label::new(None);
    err_label.add_css_class("error");
    err_label.set_wrap(true);
    err_label.set_visible(false);

    let grid_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    grid_box.append(&grid);
    grid_box.append(&more);
    grid_box.append(&err_label);

    let retry_btn = gtk::Button::with_label("Повторить");
    retry_btn.add_css_class("pill");
    retry_btn.set_halign(gtk::Align::Center);

    let status_page = adw::StatusPage::builder()
        .title("Загрузка…")
        .icon_name("content-loading-symbolic")
        .build();

    let view_stack = gtk::Stack::new();
    view_stack.add_named(&grid_box, Some("grid"));
    view_stack.add_named(&status_page, Some("status"));
    view_stack.set_visible_child_name("status");

    let scroller = gtk::ScrolledWindow::builder()
        .child(&view_stack)
        .vexpand(true)
        .build();

    let current_page = Rc::new(Cell::new(0u32));
    let total_pages = Rc::new(Cell::new(0i32));
    let loading = Rc::new(Cell::new(false));
    let load_gen = Rc::new(Cell::new(0u64));
    let loaded_epoch: Rc<Cell<Option<u64>>> = Rc::new(Cell::new(None));

    let load: Rc<dyn Fn(u32)> = {
        let state = state.clone();
        let grid = grid.clone();
        let more = more.clone();
        let err_label = err_label.clone();
        let status_page = status_page.clone();
        let retry_btn = retry_btn.clone();
        let view_stack = view_stack.clone();
        let current_page = current_page.clone();
        let total_pages = total_pages.clone();
        let loading = loading.clone();
        let load_gen = load_gen.clone();
        let loaded_epoch = loaded_epoch.clone();
        let on_open = on_open.clone();
        Rc::new(move |page: u32| {
            if !state.is_authed() {
                load_gen.set(load_gen.get().wrapping_add(1));
                while let Some(child) = grid.first_child() {
                    grid.remove(&child);
                }
                more.set_visible(false);
                status_page.set_icon_name(Some("avatar-default-symbolic"));
                status_page.set_title("Войдите в аккаунт");
                status_page.set_description(Some(
                    "Закладки, избранное и история доступны после входа",
                ));
                status_page.set_child(gtk::Widget::NONE);
                view_stack.set_visible_child_name("status");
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
                while let Some(child) = grid.first_child() {
                    grid.remove(&child);
                }
                status_page.set_icon_name(Some("content-loading-symbolic"));
                status_page.set_title("Загрузка…");
                status_page.set_description(None);
                status_page.set_child(gtk::Widget::NONE);
                view_stack.set_visible_child_name("status");
                more.set_visible(false);
                next
            } else {
                load_gen.get()
            };
            let epoch = state.session_epoch();
            loading.set(true);
            more.set_sensitive(false);
            err_label.set_visible(false);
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
                let grid = grid.clone();
                let more = more.clone();
                let err_label = err_label.clone();
                let status_page = status_page.clone();
                let retry_btn = retry_btn.clone();
                let view_stack = view_stack.clone();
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
                            if page == 0 && response.content.is_empty() {
                                status_page.set_icon_name(Some("user-bookmarks-symbolic"));
                                status_page.set_title("Список пуст");
                                status_page.set_description(Some(
                                    "Добавьте аниме в этот раздел со страницы релиза",
                                ));
                                status_page.set_child(gtk::Widget::NONE);
                                view_stack.set_visible_child_name("status");
                                more.set_visible(false);
                            } else {
                                for release in &response.content {
                                    grid.insert(&style::release_poster_card(release, &on_open), -1);
                                }
                                view_stack.set_visible_child_name("grid");
                                let has_more =
                                    i64::from(page) + 1 < i64::from(total_pages.get());
                                more.set_visible(has_more);
                            }
                            more.set_sensitive(true);
                        }
                        Ok(Err(message)) => {
                            if page == 0 {
                                loaded_epoch.set(None);
                                status_page.set_icon_name(Some("dialog-error-symbolic"));
                                status_page.set_title("Не удалось загрузить");
                                status_page.set_description(Some(&message));
                                status_page.set_child(Some(&retry_btn));
                                view_stack.set_visible_child_name("status");
                            } else {
                                err_label.set_text(&message);
                                err_label.set_visible(true);
                            }
                            more.set_sensitive(true);
                        }
                        Err(_) => {
                            if page == 0 {
                                loaded_epoch.set(None);
                                status_page.set_icon_name(Some("dialog-error-symbolic"));
                                status_page.set_title("Загрузка прервана");
                                status_page.set_description(None);
                                status_page.set_child(Some(&retry_btn));
                                view_stack.set_visible_child_name("status");
                            }
                            more.set_sensitive(true);
                        }
                    }
                }
            });
        })
    };

    retry_btn.connect_clicked({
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
