use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::models::Release;
use libadwaita as adw;

use crate::{images, runtime, state::AppState};

fn short_description(release: &Release) -> String {
    let raw = if !release.description.trim().is_empty() {
        release.description.as_str()
    } else {
        release.genres.as_str()
    };
    let collapsed: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= 140 {
        collapsed
    } else {
        let mut out: String = collapsed.chars().take(140).collect();
        out.push('…');
        out
    }
}

fn result_row(release: &Release) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.set_margin_top(8);
    line.set_margin_bottom(8);
    line.set_margin_start(10);
    line.set_margin_end(10);

    let poster = gtk::Picture::new();
    poster.set_size_request(52, 74);
    poster.set_content_fit(gtk::ContentFit::Cover);
    poster.set_overflow(gtk::Overflow::Hidden);
    poster.add_css_class("poster-rounded");
    poster.set_valign(gtk::Align::Start);
    images::load_sized(&release.image, &poster, 52, 74);

    let title_text = if release.title_ru.is_empty() {
        release.title_original.as_str()
    } else {
        release.title_ru.as_str()
    };
    let title = gtk::Label::new(Some(title_text));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);

    let meta_text = match (release.year.is_empty(), release.grade > 0.0) {
        (false, true) => format!("{} · ★ {:.1}", release.year, release.grade),
        (false, false) => release.year.clone(),
        (true, true) => format!("★ {:.1}", release.grade),
        (true, false) => String::new(),
    };
    let top_line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    top_line.append(&title);
    if !meta_text.is_empty() {
        let meta = gtk::Label::new(Some(&meta_text));
        meta.add_css_class("caption");
        meta.add_css_class("dim-label");
        meta.set_valign(gtk::Align::Center);
        top_line.append(&meta);
    }

    let text_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    text_col.set_hexpand(true);
    text_col.set_valign(gtk::Align::Center);
    text_col.append(&top_line);

    let desc_text = short_description(release);
    if !desc_text.is_empty() {
        let desc = gtk::Label::new(Some(&desc_text));
        desc.add_css_class("caption");
        desc.add_css_class("dim-label");
        desc.set_xalign(0.0);
        desc.set_wrap(true);
        desc.set_lines(2);
        desc.set_ellipsize(gtk::pango::EllipsizeMode::End);
        text_col.append(&desc);
    }

    line.append(&poster);
    line.append(&text_col);
    row.set_child(Some(&line));
    row.set_widget_name(&release.id.to_string());
    row
}

/// Кнопка поиска в шапке окна: открывает всплывающий выпадающий список поверх контента
/// с постером, названием и кратким описанием каждого релиза.
pub fn button(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::MenuButton {
    let entry = gtk::SearchEntry::new();
    entry.set_placeholder_text(Some("Поиск аниме…"));
    entry.set_hexpand(true);

    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_visible(false);

    let more = gtk::Button::with_label("Показать ещё");
    more.add_css_class("pill");
    more.set_halign(gtk::Align::Center);
    more.set_margin_top(6);
    more.set_visible(false);

    let status = gtk::Label::new(Some("Введите название (от 2 символов)"));
    status.add_css_class("dim-label");
    status.add_css_class("caption");
    status.set_wrap(true);
    status.set_margin_top(6);
    status.set_margin_bottom(4);

    let results_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    results_box.append(&list);
    results_box.append(&more);
    results_box.append(&status);

    let scroller = gtk::ScrolledWindow::builder()
        .child(&results_box)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(460)
        .build();

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_width_request(420);
    body.set_margin_top(8);
    body.set_margin_bottom(8);
    body.set_margin_start(8);
    body.set_margin_end(8);
    body.append(&entry);
    body.append(&scroller);

    let popover = gtk::Popover::builder()
        .child(&body)
        .autohide(true)
        .has_arrow(true)
        .build();

    popover.connect_show({
        let entry = entry.clone();
        move |_| {
            entry.grab_focus();
            entry.select_region(0, -1);
        }
    });

    list.connect_row_activated({
        let on_open = on_open.clone();
        let popover = popover.clone();
        move |_, row| {
            if let Ok(id) = row.widget_name().parse() {
                popover.popdown();
                on_open(id);
            }
        }
    });

    let generation = Rc::new(Cell::new(0u64));
    let active_query = Rc::new(RefCell::new(String::new()));
    let next_page = Rc::new(Cell::new(0u32));

    let run_search = {
        let state = state.clone();
        let list = list.clone();
        let more = more.clone();
        let status = status.clone();
        let generation = generation.clone();
        let next_page = next_page.clone();
        Rc::new(move |query: String, page_num: u32, expected_gen: u64| {
            let client = match state.client() {
                Ok(client) => client,
                Err(error) => {
                    status.set_text(&error.to_string());
                    status.set_visible(true);
                    return;
                }
            };
            more.set_sensitive(false);
            if page_num == 0 {
                status.set_text("Поиск…");
                status.set_visible(true);
            }
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = anixart_api::endpoints::CatalogApi::new(&client)
                    .search_releases(&query, page_num)
                    .await
                    .map_err(|error| error.to_string());
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let list = list.clone();
                let more = more.clone();
                let status = status.clone();
                let generation = generation.clone();
                let next_page = next_page.clone();
                async move {
                    let received = receiver.recv().await;
                    if generation.get() != expected_gen {
                        return;
                    }
                    more.set_sensitive(true);
                    match received {
                        Ok(Ok(response)) => {
                            if page_num == 0 {
                                while let Some(child) = list.first_child() {
                                    list.remove(&child);
                                }
                            }
                            if response.releases.is_empty() {
                                more.set_visible(false);
                                if page_num == 0 {
                                    list.set_visible(false);
                                    status.set_text("Ничего не найдено");
                                    status.set_visible(true);
                                }
                                return;
                            }
                            for release in &response.releases {
                                list.append(&result_row(release));
                            }
                            list.set_visible(true);
                            next_page.set(page_num + 1);
                            more.set_visible(true);
                            status.set_visible(false);
                        }
                        Ok(Err(message)) => {
                            status.set_text(&message);
                            status.set_visible(true);
                        }
                        Err(_) => {}
                    }
                }
            });
        })
    };

    entry.connect_search_changed({
        let list = list.clone();
        let more = more.clone();
        let status = status.clone();
        let generation = generation.clone();
        let active_query = active_query.clone();
        let next_page = next_page.clone();
        let run_search = run_search.clone();
        move |entry| {
            let query = entry.text().trim().to_owned();
            let current = generation.get().wrapping_add(1);
            generation.set(current);
            // Сразу прячем кнопку пагинации, чтобы клик в 280ms окне debounce
            // не подмешал следующую страницу старого запроса.
            more.set_visible(false);
            more.set_sensitive(false);
            if query.chars().count() < 2 {
                while let Some(child) = list.first_child() {
                    list.remove(&child);
                }
                list.set_visible(false);
                next_page.set(0);
                active_query.borrow_mut().clear();
                status.set_text("Введите название (от 2 символов)");
                status.set_visible(true);
                return;
            }
            let generation = generation.clone();
            let active_query = active_query.clone();
            let next_page = next_page.clone();
            let run_search = run_search.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(280), move || {
                if generation.get() != current {
                    return;
                }
                *active_query.borrow_mut() = query.clone();
                next_page.set(0);
                run_search(query, 0, current);
            });
        }
    });

    entry.connect_activate({
        let generation = generation.clone();
        let active_query = active_query.clone();
        let next_page = next_page.clone();
        let run_search = run_search.clone();
        move |entry| {
            let query = entry.text().trim().to_owned();
            if query.chars().count() < 2 {
                return;
            }
            let current = generation.get().wrapping_add(1);
            generation.set(current);
            *active_query.borrow_mut() = query.clone();
            next_page.set(0);
            run_search(query, 0, current);
        }
    });

    more.connect_clicked({
        let active_query = active_query.clone();
        let next_page = next_page.clone();
        let generation = generation.clone();
        let run_search = run_search.clone();
        move |_| {
            let query = active_query.borrow().clone();
            if query.is_empty() {
                return;
            }
            run_search(query, next_page.get(), generation.get());
        }
    });

    gtk::MenuButton::builder()
        .icon_name("system-search-symbolic")
        .tooltip_text("Поиск (Ctrl+F)")
        .popover(&popover)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_description_collapses_whitespace_and_falls_back_to_genres() {
        let mut r = Release {
            description: "Первая строка\n\n   вторая   строка".to_owned(),
            ..Release::default()
        };
        assert_eq!(short_description(&r), "Первая строка вторая строка");

        r.description.clear();
        r.genres = "драма, экшен".to_owned();
        assert_eq!(short_description(&r), "драма, экшен");
    }
}
