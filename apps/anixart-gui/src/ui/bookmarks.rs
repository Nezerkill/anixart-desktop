use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::endpoints::{FavoriteApi, HistoryApi, ProfileListApi};
use anixart_api::models::{PageableResponse, Release};
use anixart_api::ApiClient;
use libadwaita as adw;

use crate::{images, runtime, state::AppState};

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

/// Вкладка «Закладки»: история, избранное и списки статусов.
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let stack = gtk::Stack::new();
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    switcher.set_margin_top(8);
    switcher.set_margin_bottom(8);
    // Восемь вкладок шире окна: прокрутка не даёт им задавать минимальную ширину всему окну.
    let switcher_scroller = gtk::ScrolledWindow::builder()
        .child(&switcher)
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .build();

    let tabs = [
        ("История", Kind::History),
        ("Избранное", Kind::Favorites),
        ("Смотрю", Kind::Status(1)),
        ("В планах", Kind::Status(2)),
        ("Просмотрено", Kind::Status(3)),
        ("Отложено", Kind::Status(4)),
        ("Брошено", Kind::Status(5)),
    ];
    for (title, kind) in tabs {
        stack.add_titled(&tab(state, kind, on_open.clone()), Some(title), title);
    }

    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    container.append(&switcher_scroller);
    container.append(&stack);
    container.upcast()
}

fn tab(state: &AppState, kind: Kind, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_margin_start(12);
    list.set_margin_end(12);
    list.set_margin_bottom(12);
    list.connect_row_activated({
        let on_open = on_open.clone();
        move |_, row| {
            if let Ok(id) = row.widget_name().parse() {
                on_open(id);
            }
        }
    });

    let more = gtk::Button::with_label("Показать ещё");
    more.add_css_class("pill");
    more.set_halign(gtk::Align::Center);
    more.set_margin_bottom(12);
    more.set_visible(false);

    let status = gtk::Label::new(None);
    status.set_margin_bottom(12);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.append(&list);
    content.append(&more);
    content.append(&status);
    let scroller = gtk::ScrolledWindow::builder()
        .child(&content)
        .vexpand(true)
        .build();

    let current_page = Rc::new(Cell::new(0u32));
    let total_pages = Rc::new(Cell::new(0i32));
    let loading = Rc::new(Cell::new(false));

    let load = {
        let state = state.clone();
        let list = list.clone();
        let more = more.clone();
        let status = status.clone();
        let current_page = current_page.clone();
        let total_pages = total_pages.clone();
        let loading = loading.clone();
        move |page: u32| {
            if loading.replace(true) {
                return;
            }
            if page == 0 {
                while let Some(child) = list.first_child() {
                    list.remove(&child);
                }
            }
            more.set_sensitive(false);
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
                let list = list.clone();
                let more = more.clone();
                let status = status.clone();
                let current_page = current_page.clone();
                let total_pages = total_pages.clone();
                let loading = loading.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(response)) => {
                            current_page.set(page);
                            total_pages.set(response.total_page_count);
                            for release in response.content {
                                let row = gtk::ListBoxRow::new();
                                let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                                line.set_margin_top(6);
                                line.set_margin_bottom(6);
                                line.set_margin_start(12);
                                line.set_margin_end(12);

                                let picture = gtk::Picture::new();
                                picture.set_size_request(56, 80);
                                picture.set_content_fit(gtk::ContentFit::Cover);
                                images::load_sized(&release.image, &picture, 56, 80);

                                let info = gtk::Box::new(gtk::Orientation::Vertical, 4);
                                info.set_valign(gtk::Align::Center);
                                let title = gtk::Label::new(Some(&format!(
                                    "{} ({})",
                                    release.title_ru, release.year
                                )));
                                title.set_xalign(0.0);
                                title.add_css_class("heading");
                                let episodes = release
                                    .episodes_total
                                    .map(|count| count.to_string())
                                    .unwrap_or_else(|| "?".to_owned());
                                let meta = gtk::Label::new(Some(&format!(
                                    "Эпизоды: {episodes} · Рейтинг: {:.2}",
                                    release.grade
                                )));
                                meta.add_css_class("caption");
                                meta.set_xalign(0.0);
                                info.append(&title);
                                info.append(&meta);

                                line.append(&picture);
                                line.append(&info);
                                row.set_child(Some(&line));
                                row.set_widget_name(&release.id.to_string());
                                list.append(&row);
                            }
                            let has_more = i64::from(page) + 1 < i64::from(total_pages.get());
                            more.set_visible(has_more);
                            more.set_sensitive(true);
                            status.set_text("");
                        }
                        Ok(Err(message)) => {
                            status.set_text(&message);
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
    scroller.connect_map({
        let load = load.clone();
        move |_| load(0)
    });

    scroller.upcast()
}
