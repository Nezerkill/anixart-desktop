use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;

use crate::{runtime, state::AppState};

/// Поиск релизов с дебаунсом 300 мс.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let entry = gtk::SearchEntry::new();
    entry.set_placeholder_text(Some("Поиск релизов"));
    entry.set_margin_top(12);
    entry.set_margin_start(12);
    entry.set_margin_end(12);

    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_margin_start(12);
    list.set_margin_end(12);
    list.set_margin_bottom(12);

    let scroller = gtk::ScrolledWindow::builder()
        .child(&list)
        .vexpand(true)
        .build();
    let container = gtk::Box::new(gtk::Orientation::Vertical, 8);
    container.append(&entry);
    container.append(&scroller);

    list.connect_row_activated({
        let on_open = on_open.clone();
        move |_, row| {
            if let Ok(id) = row.widget_name().parse() {
                on_open(id);
            }
        }
    });

    let generation = Rc::new(Cell::new(0u64));
    entry.connect_search_changed({
        let state = state.clone();
        let list = list.clone();
        let generation = generation.clone();
        move |entry| {
            let query = entry.text().to_string();
            let current = generation.get() + 1;
            generation.set(current);
            if query.trim().len() < 3 {
                return;
            }
            let state = state.clone();
            let list = list.clone();
            let generation = generation.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                if generation.get() != current {
                    return;
                }
                let client = match state.client() {
                    Ok(client) => client,
                    Err(_) => return,
                };
                let (sender, receiver) = async_channel::bounded(1);
                runtime::spawn(async move {
                    let result = anixart_api::endpoints::CatalogApi::new(&client)
                        .search_releases(&query, 0)
                        .await
                        .map_err(|error| error.to_string());
                    let _ = sender.send(result).await;
                });
                glib::spawn_future_local(async move {
                    if let Ok(Ok(response)) = receiver.recv().await {
                        while let Some(child) = list.first_child() {
                            list.remove(&child);
                        }
                        for release in response.releases {
                            let row = gtk::ListBoxRow::new();
                            let label = gtk::Label::new(Some(&format!(
                                "{} ({})",
                                release.title_ru, release.year
                            )));
                            label.set_xalign(0.0);
                            label.set_margin_top(8);
                            label.set_margin_bottom(8);
                            label.set_margin_start(12);
                            label.set_margin_end(12);
                            row.set_child(Some(&label));
                            row.set_widget_name(&release.id.to_string());
                            list.append(&row);
                        }
                    }
                });
            });
        }
    });

    container.upcast()
}
