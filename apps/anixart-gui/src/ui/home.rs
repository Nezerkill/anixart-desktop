use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::FilterApi;
use libadwaita as adw;

use crate::ui::style;
use crate::{runtime, state::AppState};

#[derive(Clone, Copy)]
struct HomeTab {
    title: &'static str,
    country: Option<&'static str>,
    status_id: Option<i64>,
    category_id: Option<i64>,
}

const TABS: [HomeTab; 8] = [
    HomeTab {
        title: "Аниме",
        country: Some("Япония"),
        status_id: None,
        category_id: None,
    },
    HomeTab {
        title: "Дунхуа",
        country: Some("Китай"),
        status_id: None,
        category_id: None,
    },
    HomeTab {
        title: "Последнее",
        country: None,
        status_id: None,
        category_id: None,
    },
    HomeTab {
        title: "Онгоинги",
        country: None,
        status_id: Some(2),
        category_id: None,
    },
    HomeTab {
        title: "Анонсы",
        country: None,
        status_id: Some(3),
        category_id: None,
    },
    HomeTab {
        title: "Завершённые",
        country: None,
        status_id: Some(1),
        category_id: None,
    },
    HomeTab {
        title: "Фильмы",
        country: None,
        status_id: None,
        category_id: Some(2),
    },
    HomeTab {
        title: "OVA",
        country: None,
        status_id: None,
        category_id: Some(3),
    },
];

const SORTS: [(&str, i64); 4] = [
    ("По обновлению", 0),
    ("По рейтингу", 1),
    ("По популярности", 3),
    ("По году", 2),
];

fn build_filter_payload(tab: HomeTab, sort: i64) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    if let Some(country) = tab.country {
        map.insert("country".to_owned(), serde_json::json!(country));
    }
    if let Some(status_id) = tab.status_id {
        map.insert("status_id".to_owned(), serde_json::json!(status_id));
    }
    if let Some(category_id) = tab.category_id {
        map.insert("category_id".to_owned(), serde_json::json!(category_id));
    }
    if sort != 0 {
        map.insert("sort".to_owned(), serde_json::json!(sort));
    }
    serde_json::Value::Object(map)
}

/// Домашняя страница: разделы каталога (Аниме, Дунхуа, Последнее, Онгоинги, Анонсы, …),
/// сортировка, пагинация и обновление.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let active_tab = Rc::new(Cell::new(0usize));
    let active_sort = Rc::new(Cell::new(0i64));

    let tabs_bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    tabs_bar.add_css_class("segmented-bar");
    let mut tab_buttons: Vec<gtk::Button> = Vec::with_capacity(TABS.len());
    for (index, tab) in TABS.iter().enumerate() {
        let btn = gtk::Button::with_label(tab.title);
        btn.add_css_class("flat");
        btn.add_css_class("segmented-btn");
        if index == 0 {
            btn.add_css_class("segmented-btn-active");
        }
        tabs_bar.append(&btn);
        tab_buttons.push(btn);
    }

    let tabs_scroller = gtk::ScrolledWindow::builder()
        .child(&tabs_bar)
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .hexpand(true)
        .build();

    let sort_labels: Vec<&str> = SORTS.iter().map(|(label, _)| *label).collect();
    let sort_dropdown = gtk::DropDown::from_strings(&sort_labels);
    sort_dropdown.set_valign(gtk::Align::Center);
    sort_dropdown.set_tooltip_text(Some("Сортировка"));

    let refresh = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Обновить раздел")
        .valign(gtk::Align::Center)
        .build();

    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    toolbar.set_margin_top(12);
    toolbar.set_margin_bottom(4);
    toolbar.set_margin_start(12);
    toolbar.set_margin_end(12);
    toolbar.append(&tabs_scroller);
    toolbar.append(&sort_dropdown);
    toolbar.append(&refresh);

    let flow = gtk::FlowBox::builder()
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

    let load_error = gtk::Label::new(None);
    load_error.add_css_class("error");
    load_error.set_wrap(true);
    load_error.set_margin_bottom(12);
    load_error.set_visible(false);

    let grid_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    grid_box.append(&flow);
    grid_box.append(&more);
    grid_box.append(&load_error);

    let retry_btn = gtk::Button::with_label("Повторить");
    retry_btn.add_css_class("pill");
    retry_btn.set_halign(gtk::Align::Center);

    let status = adw::StatusPage::builder()
        .title("Загрузка…")
        .icon_name("content-loading-symbolic")
        .build();

    let stack = gtk::Stack::new();
    stack.add_named(&grid_box, Some("grid"));
    stack.add_named(&status, Some("status"));
    stack.set_visible_child_name("status");

    let scroller = gtk::ScrolledWindow::builder()
        .child(&stack)
        .vexpand(true)
        .build();

    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    container.append(&toolbar);
    container.append(&scroller);

    let loaded = Rc::new(Cell::new(false));
    let next_page = Rc::new(Cell::new(0u32));
    let loading = Rc::new(Cell::new(false));
    let generation = Rc::new(Cell::new(0u64));

    let load_page = {
        let state = state.clone();
        let flow = flow.clone();
        let status = status.clone();
        let retry_btn = retry_btn.clone();
        let stack = stack.clone();
        let more = more.clone();
        let load_error = load_error.clone();
        let next_page = next_page.clone();
        let loading = loading.clone();
        let generation = generation.clone();
        let active_tab = active_tab.clone();
        let active_sort = active_sort.clone();
        let scroller = scroller.clone();
        let on_open = on_open.clone();
        Rc::new(move |reset: bool| {
            if !reset && loading.get() {
                return;
            }
            let current_gen = if reset {
                let next = generation.get().wrapping_add(1);
                generation.set(next);
                next_page.set(0);
                while let Some(child) = flow.first_child() {
                    flow.remove(&child);
                }
                scroller.vadjustment().set_value(0.0);
                status.set_icon_name(Some("content-loading-symbolic"));
                status.set_title("Загрузка…");
                status.set_description(None);
                status.set_child(gtk::Widget::NONE);
                stack.set_visible_child_name("status");
                more.set_visible(false);
                next
            } else {
                generation.get()
            };
            let page_num = next_page.get();
            let tab = TABS.get(active_tab.get()).copied().unwrap_or(TABS[0]);
            let payload = build_filter_payload(tab, active_sort.get());
            loading.set(true);
            more.set_sensitive(false);
            load_error.set_visible(false);
            fetch(
                state.clone(),
                flow.clone(),
                status.clone(),
                retry_btn.clone(),
                stack.clone(),
                more.clone(),
                load_error.clone(),
                next_page.clone(),
                loading.clone(),
                generation.clone(),
                current_gen,
                on_open.clone(),
                page_num,
                payload,
            );
        })
    };

    retry_btn.connect_clicked({
        let load_page = load_page.clone();
        move |_| load_page(true)
    });

    for (index, btn) in tab_buttons.iter().enumerate() {
        let all = tab_buttons.clone();
        let active_tab = active_tab.clone();
        let load_page = load_page.clone();
        let clicked_btn = btn.clone();
        btn.connect_clicked(move |_| {
            if active_tab.get() == index {
                return;
            }
            active_tab.set(index);
            for b in &all {
                b.remove_css_class("segmented-btn-active");
            }
            clicked_btn.add_css_class("segmented-btn-active");
            load_page(true);
        });
    }

    sort_dropdown.connect_selected_notify({
        let active_sort = active_sort.clone();
        let loaded = loaded.clone();
        let load_page = load_page.clone();
        move |dropdown| {
            let sort = SORTS
                .get(dropdown.selected() as usize)
                .map(|(_, code)| *code)
                .unwrap_or(0);
            if active_sort.replace(sort) != sort && loaded.get() {
                load_page(true);
            }
        }
    });

    scroller.connect_map({
        let loaded = loaded.clone();
        let load_page = load_page.clone();
        move |_| {
            if loaded.replace(true) {
                return;
            }
            load_page(true);
        }
    });

    refresh.connect_clicked({
        let load_page = load_page.clone();
        move |_| load_page(true)
    });

    more.connect_clicked({
        let load_page = load_page.clone();
        move |_| load_page(false)
    });

    container.upcast()
}

#[allow(clippy::too_many_arguments)]
fn fetch(
    state: AppState,
    flow: gtk::FlowBox,
    status: adw::StatusPage,
    retry_btn: gtk::Button,
    stack: gtk::Stack,
    more: gtk::Button,
    load_error: gtk::Label,
    next_page: Rc<Cell<u32>>,
    loading: Rc<Cell<bool>>,
    generation: Rc<Cell<u64>>,
    expected_gen: u64,
    on_open: Rc<dyn Fn(i64)>,
    page: u32,
    payload: serde_json::Value,
) {
    let client = match state.client() {
        Ok(client) => client,
        Err(error) => {
            loading.set(false);
            more.set_sensitive(true);
            if page == 0 {
                status.set_icon_name(Some("dialog-error-symbolic"));
                status.set_title("Не удалось загрузить");
                status.set_description(Some(&error.to_string()));
                status.set_child(Some(&retry_btn));
                stack.set_visible_child_name("status");
            } else {
                load_error.set_text(&error.to_string());
                load_error.set_visible(true);
            }
            return;
        }
    };
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let result = FilterApi::new(&client)
            .filter(page, &payload)
            .await
            .map_err(|error| error.to_string());
        let _ = sender.send(result).await;
    });
    glib::spawn_future_local(async move {
        let received = receiver.recv().await;
        if generation.get() != expected_gen {
            return;
        }
        loading.set(false);
        more.set_sensitive(true);
        match received {
            Ok(Ok(response)) => {
                if response.content.is_empty() {
                    more.set_visible(false);
                    if page == 0 {
                        status.set_icon_name(Some("edit-find-symbolic"));
                        status.set_title("Релизов нет");
                        status.set_description(Some("В этом разделе пока ничего нет"));
                        status.set_child(gtk::Widget::NONE);
                        stack.set_visible_child_name("status");
                    }
                    return;
                }
                for release in &response.content {
                    flow.insert(&style::release_poster_card(release, &on_open), -1);
                }
                next_page.set(page + 1);
                let has_more = if response.total_page_count > 0 {
                    i64::from(page) + 1 < i64::from(response.total_page_count)
                } else {
                    !response.content.is_empty()
                };
                more.set_visible(has_more);
                stack.set_visible_child_name("grid");
            }
            Ok(Err(message)) => {
                if page == 0 {
                    status.set_icon_name(Some("dialog-error-symbolic"));
                    status.set_title("Не удалось загрузить");
                    status.set_description(Some(&message));
                    status.set_child(Some(&retry_btn));
                    stack.set_visible_child_name("status");
                } else {
                    load_error.set_text(&message);
                    load_error.set_visible(true);
                }
            }
            Err(_) => {
                if page == 0 {
                    status.set_icon_name(Some("dialog-error-symbolic"));
                    status.set_title("Загрузка прервана");
                    status.set_description(None);
                    status.set_child(Some(&retry_btn));
                    stack.set_visible_child_name("status");
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_expected_filter_payloads() {
        assert_eq!(
            build_filter_payload(TABS[0], 0),
            serde_json::json!({"country": "Япония"})
        );
        assert_eq!(
            build_filter_payload(TABS[1], 1),
            serde_json::json!({"country": "Китай", "sort": 1})
        );
        assert_eq!(build_filter_payload(TABS[2], 0), serde_json::json!({}));
        assert_eq!(
            build_filter_payload(TABS[3], 3),
            serde_json::json!({"status_id": 2, "sort": 3})
        );
        assert_eq!(
            build_filter_payload(TABS[6], 0),
            serde_json::json!({"category_id": 2})
        );
    }
}
