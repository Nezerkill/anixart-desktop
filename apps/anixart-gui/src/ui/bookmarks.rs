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
    for (name, _, kind) in tabs {
        stack.add_named(&tab(state, kind, on_open.clone()), Some(name));
    }

    let tab_defs: Vec<(&str, &str)> = tabs.iter().map(|(n, t, _)| (*n, *t)).collect();
    let switcher = style::segmented_switcher(&stack, &tab_defs);
    switcher.set_margin_top(12);
    switcher.set_margin_bottom(8);
    switcher.set_margin_start(12);
    switcher.set_margin_end(12);
    let switcher_scroller = gtk::ScrolledWindow::builder()
        .child(&switcher)
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .build();

    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    container.append(&switcher_scroller);
    container.append(&stack);
    container.upcast()
}

fn tab(state: &AppState, kind: Kind, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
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

    let load = {
        let state = state.clone();
        let grid = grid.clone();
        let more = more.clone();
        let err_label = err_label.clone();
        let status_page = status_page.clone();
        let view_stack = view_stack.clone();
        let current_page = current_page.clone();
        let total_pages = total_pages.clone();
        let loading = loading.clone();
        let on_open = on_open.clone();
        move |page: u32| {
            if loading.replace(true) {
                return;
            }
            if page == 0 {
                while let Some(child) = grid.first_child() {
                    grid.remove(&child);
                }
                status_page.set_icon_name(Some("content-loading-symbolic"));
                status_page.set_title("Загрузка…");
                status_page.set_description(None);
                view_stack.set_visible_child_name("status");
                more.set_visible(false);
            }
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
                let grid = grid.clone();
                let more = more.clone();
                let err_label = err_label.clone();
                let status_page = status_page.clone();
                let view_stack = view_stack.clone();
                let current_page = current_page.clone();
                let total_pages = total_pages.clone();
                let loading = loading.clone();
                let on_open = on_open.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(response)) => {
                            current_page.set(page);
                            total_pages.set(response.total_page_count);
                            if page == 0 && response.content.is_empty() {
                                status_page.set_icon_name(Some("user-bookmarks-symbolic"));
                                status_page.set_title("Список пуст");
                                status_page.set_description(Some(
                                    "Добавьте аниме в этот раздел со страницы релиза",
                                ));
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
                                status_page.set_icon_name(Some("dialog-error-symbolic"));
                                status_page.set_title("Не удалось загрузить");
                                status_page.set_description(Some(&message));
                                view_stack.set_visible_child_name("status");
                            } else {
                                err_label.set_text(&message);
                                err_label.set_visible(true);
                            }
                            more.set_sensitive(true);
                        }
                        Err(_) => {}
                    }
                    loading.set(false);
                }
            });
        }
    };

    more.connect_clicked({
        let load = load.clone();
        let current_page = current_page.clone();
        move |_| load(current_page.get() + 1)
    });
    let loaded_once = Rc::new(Cell::new(false));
    scroller.connect_map({
        let load = load.clone();
        let loaded_once = loaded_once.clone();
        move |_| {
            if !loaded_once.replace(true) {
                load(0);
            }
        }
    });

    scroller.upcast()
}
