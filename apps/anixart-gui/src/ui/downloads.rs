use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use libadwaita as adw;

use crate::downloads::{format_bytes, format_duration, DownloadItem, DownloadStatus};
use crate::state::AppState;
use crate::ui::episodes::PlaySink;
use crate::ui::style;

fn open_file_parent(path: &std::path::Path) {
    let dir = path.parent().unwrap_or(path);
    let _ = style::open_local_dir(dir);
}

fn play_local_file(state: &AppState, sink: &PlaySink, item: &DownloadItem, path: PathBuf) {
    if !path.is_file() {
        state.downloads().remove(item.id, false);
        return;
    }
    let title = format!("{} — {}", item.release_title, item.episode_name);
    (sink.clear_playlist)();
    (sink.play_local)(
        path,
        &title,
        Some((item.key.release_id, item.key.source_id, item.key.position)),
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusPhase {
    Queued,
    Resolving,
    Downloading,
    Completed,
    Failed,
    Cancelled,
}

fn phase_of(status: &DownloadStatus) -> StatusPhase {
    match status {
        DownloadStatus::Queued => StatusPhase::Queued,
        DownloadStatus::Resolving => StatusPhase::Resolving,
        DownloadStatus::Downloading { .. } => StatusPhase::Downloading,
        DownloadStatus::Completed { .. } => StatusPhase::Completed,
        DownloadStatus::Failed { .. } => StatusPhase::Failed,
        DownloadStatus::Cancelled => StatusPhase::Cancelled,
    }
}

struct ProgressWidgets {
    bar: gtk::ProgressBar,
    label: gtk::Label,
}

fn format_downloading_status(
    progress: Option<f64>,
    bytes_done: u64,
    bytes_total: Option<u64>,
    time_secs: Option<f64>,
) -> String {
    let mut parts = Vec::new();
    if let Some(p) = progress {
        parts.push(format!("{}%", (p * 100.0).round() as i32));
    } else {
        parts.push("Скачивание…".to_owned());
    }
    if let Some(t) = time_secs {
        parts.push(format_duration(t));
    }
    match bytes_total {
        Some(total) if total > 0 => {
            parts.push(format!(
                "{} / {}",
                format_bytes(bytes_done),
                format_bytes(total)
            ));
        }
        _ if bytes_done > 0 => {
            parts.push(format_bytes(bytes_done));
        }
        _ => {}
    }
    parts.join(" · ")
}

fn download_row(
    state: &AppState,
    item: &DownloadItem,
    popover: &gtk::Popover,
    sink: &PlaySink,
    progress_map: &mut HashMap<u64, ProgressWidgets>,
) -> gtk::Widget {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.set_margin_top(10);
    root.set_margin_bottom(10);
    root.set_margin_start(12);
    root.set_margin_end(12);

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);

    let info = gtk::Box::new(gtk::Orientation::Vertical, 2);
    info.set_hexpand(true);

    let title = gtk::Label::new(Some(&item.release_title));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);

    let mut sub_parts = vec![item.episode_name.clone()];
    if !item.voice_name.is_empty() {
        sub_parts.push(item.voice_name.clone());
    }
    if !item.quality_label.is_empty() {
        sub_parts.push(item.quality_label.clone());
    }
    let subtitle = gtk::Label::new(Some(&sub_parts.join(" · ")));
    subtitle.add_css_class("caption");
    subtitle.add_css_class("dim-label");
    subtitle.set_xalign(0.0);
    subtitle.set_ellipsize(gtk::pango::EllipsizeMode::End);

    info.append(&title);
    info.append(&subtitle);
    top.append(&info);

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    actions.set_valign(gtk::Align::Center);

    let item_id = item.id;
    let downloads = state.downloads();

    match &item.status {
        DownloadStatus::Queued
        | DownloadStatus::Resolving
        | DownloadStatus::Downloading { .. } => {
            let cancel_btn = gtk::Button::builder()
                .icon_name("process-stop-symbolic")
                .tooltip_text("Отменить загрузку")
                .build();
            cancel_btn.add_css_class("flat");
            cancel_btn.connect_clicked({
                let downloads = downloads.clone();
                move |_| downloads.cancel(item_id)
            });
            actions.append(&cancel_btn);
        }
        DownloadStatus::Completed { path, .. } => {
            let play_btn = gtk::Button::builder()
                .icon_name("media-playback-start-symbolic")
                .tooltip_text("Смотреть локальный файл")
                .build();
            play_btn.add_css_class("flat");
            play_btn.connect_clicked({
                let state = state.clone();
                let sink = sink.clone();
                let item = item.clone();
                let path = path.clone();
                let popover = popover.clone();
                move |_| {
                    popover.popdown();
                    play_local_file(&state, &sink, &item, path.clone());
                }
            });

            let folder_btn = gtk::Button::builder()
                .icon_name("folder-open-symbolic")
                .tooltip_text("Открыть папку с файлом")
                .build();
            folder_btn.add_css_class("flat");
            folder_btn.connect_clicked({
                let path = path.clone();
                move |_| open_file_parent(&path)
            });

            let delete_btn = gtk::Button::builder()
                .icon_name("user-trash-symbolic")
                .tooltip_text("Удалить файл с диска")
                .build();
            delete_btn.add_css_class("flat");
            delete_btn.connect_clicked({
                let downloads = downloads.clone();
                let popover = popover.clone();
                let ep_title = format!("{} — {}", item.release_title, item.episode_name);
                move |btn| {
                    popover.popdown();
                    let downloads = downloads.clone();
                    style::confirm_destructive(
                        btn,
                        "Удалить скачанную серию?",
                        &format!("Файл «{ep_title}» будет безвозвратно удалён с диска."),
                        "Удалить",
                        true,
                        move || downloads.remove(item_id, true),
                    );
                }
            });

            actions.append(&play_btn);
            actions.append(&folder_btn);
            actions.append(&delete_btn);
        }
        DownloadStatus::Failed { .. } | DownloadStatus::Cancelled => {
            if item.request.is_some() {
                let retry_btn = gtk::Button::builder()
                    .icon_name("view-refresh-symbolic")
                    .tooltip_text("Повторить загрузку")
                    .build();
                retry_btn.add_css_class("flat");
                retry_btn.connect_clicked({
                    let state = state.clone();
                    let downloads = downloads.clone();
                    move |_| {
                        if let Ok(client) = state.client() {
                            downloads.retry(item_id, client);
                        }
                    }
                });
                actions.append(&retry_btn);
            }
            let remove_btn = gtk::Button::builder()
                .icon_name("window-close-symbolic")
                .tooltip_text("Убрать из списка")
                .build();
            remove_btn.add_css_class("flat");
            remove_btn.connect_clicked({
                let downloads = downloads.clone();
                move |_| downloads.remove(item_id, false)
            });
            actions.append(&remove_btn);
        }
    }

    top.append(&actions);
    root.append(&top);

    match &item.status {
        DownloadStatus::Queued => {
            let status_lbl = gtk::Label::new(Some("В очереди…"));
            status_lbl.add_css_class("caption");
            status_lbl.add_css_class("dim-label");
            status_lbl.set_xalign(0.0);
            root.append(&status_lbl);
        }
        DownloadStatus::Resolving => {
            let bar = gtk::ProgressBar::new();
            bar.set_fraction(0.08);
            let status_lbl = gtk::Label::new(Some("Получение видеоссылки…"));
            status_lbl.add_css_class("caption");
            status_lbl.add_css_class("dim-label");
            status_lbl.set_xalign(0.0);
            root.append(&bar);
            root.append(&status_lbl);
        }
        DownloadStatus::Downloading {
            progress,
            bytes_done,
            bytes_total,
            time_secs,
        } => {
            let bar = gtk::ProgressBar::new();
            if let Some(p) = progress {
                bar.set_fraction(p.clamp(0.0, 1.0));
            } else {
                bar.set_pulse_step(0.25);
                bar.pulse();
            }
            let text = format_downloading_status(*progress, *bytes_done, *bytes_total, *time_secs);
            let status_lbl = gtk::Label::new(Some(&text));
            status_lbl.add_css_class("caption");
            status_lbl.add_css_class("dim-label");
            status_lbl.set_xalign(0.0);
            root.append(&bar);
            root.append(&status_lbl);
            progress_map.insert(
                item_id,
                ProgressWidgets {
                    bar,
                    label: status_lbl,
                },
            );
        }
        DownloadStatus::Completed { size_bytes, .. } => {
            let status_lbl = gtk::Label::new(Some(&format!(
                "Скачано · {}",
                format_bytes(*size_bytes)
            )));
            status_lbl.add_css_class("caption");
            status_lbl.add_css_class("download-done-label");
            status_lbl.set_xalign(0.0);
            root.append(&status_lbl);
        }
        DownloadStatus::Failed { message } => {
            let status_lbl = gtk::Label::new(Some(&format!("Ошибка: {message}")));
            status_lbl.add_css_class("caption");
            status_lbl.add_css_class("error");
            status_lbl.set_wrap(true);
            status_lbl.set_xalign(0.0);
            root.append(&status_lbl);
        }
        DownloadStatus::Cancelled => {
            let status_lbl = gtk::Label::new(Some("Отменено"));
            status_lbl.add_css_class("caption");
            status_lbl.add_css_class("dim-label");
            status_lbl.set_xalign(0.0);
            root.append(&status_lbl);
        }
    }

    row.set_child(Some(&root));
    row.upcast()
}

/// Кнопка «Загрузки» в шапке окна с бейджем активных загрузок и выпадающим менеджером.
pub fn button(state: &AppState, sink: PlaySink) -> gtk::Widget {
    let header_title = gtk::Label::new(Some("Загрузки"));
    header_title.add_css_class("heading");
    header_title.set_xalign(0.0);
    header_title.set_hexpand(true);

    let open_dir_btn = gtk::Button::builder()
        .icon_name("folder-open-symbolic")
        .tooltip_text("Открыть папку загрузок")
        .build();
    open_dir_btn.add_css_class("flat");
    open_dir_btn.connect_clicked({
        let state = state.clone();
        move |_| {
            let _ = style::open_local_dir(&state.download_dir());
        }
    });

    let clear_btn = gtk::Button::with_label("Очистить ошибки");
    clear_btn.add_css_class("flat");
    clear_btn.add_css_class("caption");
    clear_btn.set_visible(false);
    clear_btn.connect_clicked({
        let state = state.clone();
        move |_| state.downloads().clear_failed()
    });

    let top_bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    top_bar.append(&header_title);
    top_bar.append(&clear_btn);
    top_bar.append(&open_dir_btn);

    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_visible(false);

    let empty_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    empty_box.set_margin_top(24);
    empty_box.set_margin_bottom(24);
    empty_box.set_halign(gtk::Align::Center);
    let empty_icon = gtk::Image::from_icon_name("folder-download-symbolic");
    empty_icon.set_pixel_size(32);
    empty_icon.add_css_class("dim-label");
    let empty_label = gtk::Label::new(Some(
        "Загрузок пока нет.\nНажмите иконку загрузки на любой серии.",
    ));
    empty_label.add_css_class("dim-label");
    empty_label.set_justify(gtk::Justification::Center);
    empty_label.set_wrap(true);
    empty_box.append(&empty_icon);
    empty_box.append(&empty_label);

    let inner = gtk::Box::new(gtk::Orientation::Vertical, 8);
    inner.append(&list);
    inner.append(&empty_box);

    let scroller = gtk::ScrolledWindow::builder()
        .child(&inner)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(460)
        .build();

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_width_request(380);
    body.set_margin_top(8);
    body.set_margin_bottom(8);
    body.set_margin_start(8);
    body.set_margin_end(8);
    body.append(&top_bar);
    body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    body.append(&scroller);

    let popover = gtk::Popover::builder()
        .child(&body)
        .autohide(true)
        .has_arrow(true)
        .build();

    let badge = gtk::Label::new(None);
    badge.add_css_class("notif-badge");
    badge.set_halign(gtk::Align::End);
    badge.set_valign(gtk::Align::Start);
    badge.set_can_target(false);
    badge.set_visible(false);

    let rendered_signature: Rc<RefCell<Vec<(u64, StatusPhase, String)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let progress_widgets: Rc<RefCell<HashMap<u64, ProgressWidgets>>> =
        Rc::new(RefCell::new(HashMap::new()));

    let refresh_list: Rc<dyn Fn(bool)> = {
        let state = state.clone();
        let list = list.clone();
        let empty_box = empty_box.clone();
        let clear_btn = clear_btn.clone();
        let popover = popover.clone();
        let sink = sink.clone();
        let rendered_signature = rendered_signature.clone();
        let progress_widgets = progress_widgets.clone();
        Rc::new(move |force_rebuild: bool| {
            let items = state.downloads().items();
            let next_sig: Vec<(u64, StatusPhase, String)> = items
                .iter()
                .map(|i| (i.id, phase_of(&i.status), i.quality_label.clone()))
                .collect();

            // Если структура и фазы задач не изменились — обновляем только прогресс-бары in-place,
            // чтобы не сбрасывать фокус/hover и не терять клики по кнопкам отмены.
            if !force_rebuild && *rendered_signature.borrow() == next_sig {
                let widgets = progress_widgets.borrow();
                for item in &items {
                    if let DownloadStatus::Downloading {
                        progress,
                        bytes_done,
                        bytes_total,
                        time_secs,
                    } = &item.status
                    {
                        if let Some(w) = widgets.get(&item.id) {
                            if let Some(p) = progress {
                                w.bar.set_fraction(p.clamp(0.0, 1.0));
                            } else {
                                w.bar.set_pulse_step(0.25);
                                w.bar.pulse();
                            }
                            w.label.set_text(&format_downloading_status(
                                *progress,
                                *bytes_done,
                                *bytes_total,
                                *time_secs,
                            ));
                        }
                    }
                }
                return;
            }

            *rendered_signature.borrow_mut() = next_sig;
            let mut new_widgets = HashMap::new();
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let has_failed = items.iter().any(|item| {
                matches!(
                    item.status,
                    DownloadStatus::Failed { .. } | DownloadStatus::Cancelled
                )
            });
            clear_btn.set_visible(has_failed);
            let has_items = !items.is_empty();
            list.set_visible(has_items);
            empty_box.set_visible(!has_items);
            for item in &items {
                list.append(&download_row(
                    &state,
                    item,
                    &popover,
                    &sink,
                    &mut new_widgets,
                ));
            }
            *progress_widgets.borrow_mut() = new_widgets;
        })
    };

    let sync_badge: Rc<dyn Fn()> = {
        let state = state.clone();
        let badge = badge.clone();
        Rc::new(move || {
            let active = state.downloads().active_count();
            if active > 0 {
                badge.set_text(&active.to_string());
                badge.set_visible(true);
            } else {
                badge.set_visible(false);
            }
        })
    };

    popover.connect_show({
        let refresh_list = refresh_list.clone();
        move |_| refresh_list(true)
    });

    let token = state.downloads().subscribe(Rc::new({
        let sync_badge = sync_badge.clone();
        let refresh_list = refresh_list.clone();
        let popover = popover.clone();
        move || {
            sync_badge();
            if popover.is_visible() {
                refresh_list(false);
            }
        }
    }));
    sync_badge();

    let menu_btn = gtk::MenuButton::builder()
        .icon_name("folder-download-symbolic")
        .tooltip_text("Загрузки")
        .popover(&popover)
        .build();

    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&menu_btn));
    overlay.add_overlay(&badge);
    overlay.connect_destroy({
        let downloads = state.downloads();
        move |_| downloads.unsubscribe(token)
    });
    overlay.upcast()
}
