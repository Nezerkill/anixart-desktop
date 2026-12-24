use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::store::{FileTokenStore, TokenStore};
use libadwaita as adw;

use crate::downloads::DownloadQuality;
use crate::theme::{self, AppTheme, MATUGEN_SCHEMES};
use crate::ui::style;
use crate::upscale::UpscaleMode;
use crate::{config, runtime, state::AppState};

fn short_filename(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Настройки: темы + генератор Matugen из обоев, видео/апскейлинг (AMD GPU), режим разработчика, сеть, аккаунт.
pub fn page(
    state: &AppState,
    store: &FileTokenStore,
    on_logout: Rc<dyn Fn()>,
    on_upscale: Rc<dyn Fn(UpscaleMode)>,
    on_deband: Rc<dyn Fn(bool)>,
    on_dev_overlay: Rc<dyn Fn(bool)>,
) -> gtk::Widget {
    let page = adw::PreferencesPage::new();

    // ── Внешний вид и темы ───────────────────────────────────────────────────
    let appearance = adw::PreferencesGroup::builder()
        .title("Внешний вид")
        .description("Встроенные светлые и тёмные темы, а также генерация палитры из обоев через Matugen")
        .build();

    let theme_labels: Vec<&str> = AppTheme::ALL.iter().map(|t| t.label()).collect();
    let theme_row = adw::ComboRow::builder()
        .title("Тема оформления")
        .subtitle("Светлые и встроенные темы работают поверх системного gtk.css")
        .model(&gtk::StringList::new(&theme_labels))
        .build();

    let current_theme = config::load_theme()
        .as_deref()
        .map(AppTheme::from_key)
        .unwrap_or(AppTheme::System);
    let syncing_theme = Rc::new(Cell::new(false));
    theme_row.set_selected(current_theme.as_index());
    theme_row.connect_selected_notify({
        let syncing = syncing_theme.clone();
        move |row| {
            if syncing.get() {
                return;
            }
            let selected = AppTheme::from_index(row.selected());
            theme::apply(selected);
            config::save_theme(selected.as_key());
        }
    });
    appearance.add(&theme_row);

    // ── Генератор тем через Matugen ──────────────────────────────────────────
    let saved_bundle = theme::load_matugen_bundle();
    let manual_wallpaper = Rc::new(Cell::new(false));
    let selected_wallpaper: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(
        saved_bundle
            .as_ref()
            .map(|b| PathBuf::from(&b.wallpaper))
            .filter(|p| p.is_file()),
    ));

    let wallpaper_subtitle = selected_wallpaper
        .borrow()
        .as_ref()
        .map(|p| format!("Текущие обои: {}", short_filename(p)))
        .unwrap_or_else(|| "Поиск текущих обоев…".to_owned());

    let matugen_row = adw::ActionRow::builder()
        .title("Тема из текущих обоев (Matugen)")
        .subtitle(&wallpaper_subtitle)
        .use_markup(false)
        .build();

    // Асинхронно определяем текущие обои, чтобы не блокировать поток GTK при открытии настроек.
    {
        let (tx, rx) = async_channel::bounded(1);
        runtime::spawn(async move {
            let detected = tokio::task::spawn_blocking(theme::detect_current_wallpaper)
                .await
                .ok()
                .flatten();
            let _ = tx.send(detected).await;
        });
        let selected_wallpaper = selected_wallpaper.clone();
        let manual_wallpaper = manual_wallpaper.clone();
        let matugen_row = matugen_row.clone();
        glib::spawn_future_local(async move {
            if let Ok(detected) = rx.recv().await {
                if manual_wallpaper.get() {
                    return;
                }
                if let Some(path) = detected {
                    matugen_row.set_subtitle(&format!("Текущие обои: {}", short_filename(&path)));
                    *selected_wallpaper.borrow_mut() = Some(path);
                } else if selected_wallpaper.borrow().is_none() {
                    matugen_row.set_subtitle(
                        "Обои не обнаружены автоматически — выберите файл вручную",
                    );
                }
            }
        });
    }

    let pick_btn = gtk::Button::builder()
        .icon_name("folder-pictures-symbolic")
        .tooltip_text("Выбрать изображение вручную")
        .valign(gtk::Align::Center)
        .build();
    pick_btn.add_css_class("flat");

    let gen_btn = gtk::Button::with_label("Сгенерировать");
    gen_btn.add_css_class("suggested-action");
    gen_btn.add_css_class("pill");
    gen_btn.set_valign(gtk::Align::Center);

    matugen_row.add_suffix(&pick_btn);
    matugen_row.add_suffix(&gen_btn);

    let scheme_labels: Vec<&str> = MATUGEN_SCHEMES.iter().map(|(_, label)| *label).collect();
    let scheme_row = adw::ComboRow::builder()
        .title("Схема Matugen")
        .model(&gtk::StringList::new(&scheme_labels))
        .build();
    let saved_scheme = config::load_matugen_scheme()
        .or_else(|| saved_bundle.as_ref().map(|b| b.scheme.clone()))
        .unwrap_or_else(|| MATUGEN_SCHEMES[0].0.to_owned());
    let scheme_idx = MATUGEN_SCHEMES
        .iter()
        .position(|(k, _)| *k == saved_scheme)
        .unwrap_or(0) as u32;
    scheme_row.set_selected(scheme_idx);
    scheme_row.connect_selected_notify(|row| {
        let idx = (row.selected() as usize).min(MATUGEN_SCHEMES.len() - 1);
        config::save_matugen_scheme(MATUGEN_SCHEMES[idx].0);
    });

    pick_btn.connect_clicked({
        let selected_wallpaper = selected_wallpaper.clone();
        let manual_wallpaper = manual_wallpaper.clone();
        let matugen_row = matugen_row.clone();
        move |btn| {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("Изображения"));
            filter.add_mime_type("image/*");
            let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);

            let dialog = gtk::FileDialog::builder()
                .title("Выберите обои для Matugen")
                .filters(&filters)
                .build();
            let window = btn.root().and_downcast::<gtk::Window>();
            let selected_wallpaper = selected_wallpaper.clone();
            let manual_wallpaper = manual_wallpaper.clone();
            let matugen_row = matugen_row.clone();
            dialog.open(window.as_ref(), gtk::gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        matugen_row.set_subtitle(&format!("Выбрано: {}", short_filename(&path)));
                        manual_wallpaper.set(true);
                        *selected_wallpaper.borrow_mut() = Some(path);
                    }
                }
            });
        }
    });

    gen_btn.connect_clicked({
        let selected_wallpaper = selected_wallpaper.clone();
        let manual_wallpaper = manual_wallpaper.clone();
        let matugen_row = matugen_row.clone();
        let scheme_row = scheme_row.clone();
        let theme_row = theme_row.clone();
        let syncing_theme = syncing_theme.clone();
        move |btn| {
            let manual = manual_wallpaper.get();
            let cached = selected_wallpaper.borrow().clone();
            let scheme_idx = (scheme_row.selected() as usize).min(MATUGEN_SCHEMES.len() - 1);
            let scheme = MATUGEN_SCHEMES[scheme_idx].0.to_owned();
            let prefer_light = AppTheme::from_index(theme_row.selected()).is_light_preference();

            btn.set_sensitive(false);
            matugen_row.set_subtitle("Определение обоев и генерация палитры…");

            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let res = tokio::task::spawn_blocking(move || {
                    let wallpaper = if manual {
                        cached
                            .filter(|p| p.is_file())
                            .or_else(theme::detect_current_wallpaper)
                    } else {
                        theme::detect_current_wallpaper()
                            .or_else(|| cached.filter(|p| p.is_file()))
                    };
                    let Some(wallpaper) = wallpaper else {
                        return Err(
                            "Не удалось найти обои — нажмите на иконку папки слева".to_owned(),
                        );
                    };
                    theme::generate_with_matugen(&wallpaper, &scheme).map(|b| (wallpaper, b))
                })
                .await
                .map_err(|e| format!("ошибка фоновой задачи: {e}"))
                .and_then(|inner| inner);
                let _ = sender.send(res).await;
            });

            glib::spawn_future_local({
                let btn = btn.clone();
                let matugen_row = matugen_row.clone();
                let theme_row = theme_row.clone();
                let syncing_theme = syncing_theme.clone();
                let selected_wallpaper = selected_wallpaper.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok((wallpaper, bundle))) => {
                            *selected_wallpaper.borrow_mut() = Some(wallpaper);
                            let target = if prefer_light {
                                AppTheme::MatugenLight
                            } else {
                                AppTheme::MatugenDark
                            };
                            theme::apply(target);
                            config::save_theme(target.as_key());
                            syncing_theme.set(true);
                            theme_row.set_selected(target.as_index());
                            syncing_theme.set(false);
                            let name = short_filename(std::path::Path::new(&bundle.wallpaper));
                            matugen_row.set_subtitle(&format!(
                                "Готово ({name}) · акцент {}",
                                if prefer_light {
                                    &bundle.light.accent_bg
                                } else {
                                    &bundle.dark.accent_bg
                                }
                            ));
                        }
                        Ok(Err(err)) => {
                            matugen_row.set_subtitle(&format!("Ошибка: {err}"));
                        }
                        Err(_) => {}
                    }
                    btn.set_sensitive(true);
                }
            });
        }
    });

    appearance.add(&matugen_row);
    appearance.add(&scheme_row);
    page.add(&appearance);

    // ── Видео и апскейлинг ───────────────────────────────────────────────────
    let video_desc = if crate::upscale::has_anime4k() {
        "Нейросетевые шейдеры Anime4K v4 CNN + AMD FSR/CAS для libmpv в реальном времени (клавиша U — сравнение До/После)"
    } else {
        "GLSL-пайплайн реального времени для libmpv (Anime4K v4 не найден — используется встроенный AMD FSR + CAS)"
    };
    let video = adw::PreferencesGroup::builder()
        .title("Видео и апскейлинг (AMD / GPU)")
        .description(video_desc)
        .build();
    let upscale_labels: Vec<&str> = UpscaleMode::ALL.iter().map(|m| m.label()).collect();
    let upscale_row = adw::ComboRow::builder()
        .title("Апскейлинг аниме")
        .subtitle("Работает на лету с дисковым кешем шейдеров; Mode A+A (Качество) даёт лучший баланс линий и деталей")
        .model(&gtk::StringList::new(&upscale_labels))
        .build();
    let syncing_upscale = Rc::new(Cell::new(false));
    upscale_row.set_selected(state.upscale().as_index());
    upscale_row.connect_selected_notify({
        let state = state.clone();
        let on_upscale = on_upscale.clone();
        let syncing = syncing_upscale.clone();
        move |row| {
            if syncing.get() {
                return;
            }
            let mode = UpscaleMode::from_index(row.selected());
            state.set_upscale(mode);
            config::save_upscale(mode.as_key());
            on_upscale(mode);
        }
    });

    let deband_row = adw::SwitchRow::builder()
        .title("Удаление бандинга (Deband)")
        .subtitle("Сглаживает цветовые ступеньки на тёмных сценах и градиентах")
        .active(state.deband())
        .build();
    deband_row.connect_active_notify({
        let state = state.clone();
        let on_deband = on_deband.clone();
        move |row| {
            let enabled = row.is_active();
            state.set_deband(enabled);
            config::save_deband(enabled);
            on_deband(enabled);
        }
    });

    // ── Для разработчиков ────────────────────────────────────────────────────
    let dev_group = adw::PreferencesGroup::builder()
        .title("Для разработчиков")
        .build();
    let dev_overlay_row = adw::SwitchRow::builder()
        .title("Оверлей статистики в плеере")
        .subtitle(
            "Показывает загрузку GPU, VRAM, температуру, FPS, декодер и буфер поверх видео (клавиша I)",
        )
        .active(state.dev_overlay())
        .build();
    let syncing_dev = Rc::new(Cell::new(false));
    dev_overlay_row.connect_active_notify({
        let state = state.clone();
        let on_dev_overlay = on_dev_overlay.clone();
        let syncing = syncing_dev.clone();
        move |row| {
            if syncing.get() {
                return;
            }
            let enabled = row.is_active();
            state.set_dev_overlay(enabled);
            config::save_dev_overlay(enabled);
            on_dev_overlay(enabled);
        }
    });
    dev_group.add(&dev_overlay_row);

    video.add(&upscale_row);
    video.add(&deband_row);
    page.add(&video);

    // ── Загрузки ─────────────────────────────────────────────────────────────
    let downloads_group = adw::PreferencesGroup::builder()
        .title("Загрузки")
        .description("Скачивание серий на диск (MP4 напрямую и HLS через ffmpeg без перекодирования)")
        .build();

    let dir_row = adw::ActionRow::builder()
        .title("Папка для сохранения")
        .subtitle(state.download_dir().to_string_lossy())
        .use_markup(false)
        .build();

    let open_dl_btn = gtk::Button::builder()
        .icon_name("folder-open-symbolic")
        .tooltip_text("Открыть папку")
        .valign(gtk::Align::Center)
        .build();
    open_dl_btn.add_css_class("flat");
    open_dl_btn.connect_clicked({
        let state = state.clone();
        move |_| {
            let dir = state.download_dir();
            let _ = std::fs::create_dir_all(&dir);
            let _ = style::open_local_dir(&dir);
        }
    });

    let choose_dir_btn = gtk::Button::with_label("Выбрать…");
    choose_dir_btn.add_css_class("pill");
    choose_dir_btn.set_valign(gtk::Align::Center);
    choose_dir_btn.connect_clicked({
        let state = state.clone();
        let dir_row = dir_row.clone();
        move |btn| {
            let dialog = gtk::FileDialog::builder()
                .title("Выберите папку для скачивания серий")
                .build();
            let window = btn.root().and_downcast::<gtk::Window>();
            let state = state.clone();
            let dir_row = dir_row.clone();
            dialog.select_folder(window.as_ref(), gtk::gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        dir_row.set_subtitle(&path.to_string_lossy());
                        config::save_download_dir(&path);
                        state.set_download_dir(path);
                    }
                }
            });
        }
    });
    dir_row.add_suffix(&open_dl_btn);
    dir_row.add_suffix(&choose_dir_btn);

    let quality_labels: Vec<&str> = DownloadQuality::ALL.iter().map(|q| q.label()).collect();
    let dl_quality_row = adw::ComboRow::builder()
        .title("Качество по умолчанию")
        .subtitle("Если выбранное качество недоступно, берётся ближайшее подходящее")
        .model(&gtk::StringList::new(&quality_labels))
        .build();
    dl_quality_row.set_selected(state.download_quality().as_index());
    dl_quality_row.connect_selected_notify({
        let state = state.clone();
        move |row| {
            let q = DownloadQuality::from_index(row.selected());
            state.set_download_quality(q);
            config::save_download_quality(q.as_key());
        }
    });

    downloads_group.add(&dir_row);
    downloads_group.add(&dl_quality_row);
    page.add(&downloads_group);

    page.add(&dev_group);

    // ── Сеть ─────────────────────────────────────────────────────────────────
    let network = adw::PreferencesGroup::builder().title("Сеть").build();
    let url_row = adw::EntryRow::builder()
        .title("Базовый URL API")
        .text(state.base_url())
        .show_apply_button(true)
        .build();
    url_row.connect_apply({
        let state = state.clone();
        let network = network.clone();
        move |row| {
            let raw = row.text();
            let trimmed = raw.trim();
            match url::Url::parse(trimmed) {
                Ok(parsed)
                    if parsed.host_str().is_some()
                        && (parsed.scheme() == "https"
                            || (parsed.scheme() == "http"
                                && matches!(
                                    parsed.host_str(),
                                    Some("localhost" | "127.0.0.1" | "::1" | "[::1]")
                                ))) =>
                {
                    row.remove_css_class("error");
                    state.set_base_url(trimmed);
                    config::save_base_url(trimmed);
                    network.set_description(Some("Базовый URL сохранён"));
                }
                _ => {
                    row.add_css_class("error");
                    network.set_description(Some(
                        "Требуется https:// URL (http:// допустим только для localhost)",
                    ));
                }
            }
        }
    });
    network.add(&url_row);
    page.add(&network);

    // ── Аккаунт ──────────────────────────────────────────────────────────────
    let account = adw::PreferencesGroup::builder().title("Аккаунт").build();
    let logout_row = adw::ActionRow::builder()
        .title("Выйти")
        .use_markup(false)
        .build();
    let sync_account_subtitle = |state: &AppState, row: &adw::ActionRow| {
        row.set_subtitle(
            &state
                .profile()
                .map(|profile| profile.login)
                .unwrap_or_else(|| {
                    if state.is_authed() {
                        "Выполнен вход".to_owned()
                    } else {
                        "Гость".to_owned()
                    }
                }),
        );
    };
    sync_account_subtitle(state, &logout_row);
    logout_row.set_activatable(true);
    logout_row.connect_activated({
        let state = state.clone();
        let store = store.clone();
        let on_logout = on_logout.clone();
        move |row| {
            let do_logout = {
                let state = state.clone();
                let store = store.clone();
                let on_logout = on_logout.clone();
                move || {
                    let _ = store.clear();
                    state.set_token(None);
                    state.set_profile(None);
                    state.set_profile_id(None);
                    config::clear_profile_id();
                    on_logout();
                }
            };
            if !state.is_authed() {
                do_logout();
                return;
            }
            style::confirm_destructive(
                row,
                "Выйти из аккаунта?",
                "Локальный токен сессии будет удалён. Скачанные серии на диске останутся.",
                "Выйти",
                true,
                do_logout,
            );
        }
    });
    account.add(&logout_row);
    page.add(&account);

    page.connect_map({
        let state = state.clone();
        let upscale_row = upscale_row.clone();
        let syncing = syncing_upscale.clone();
        let dev_overlay_row = dev_overlay_row.clone();
        let syncing_dev = syncing_dev.clone();
        let logout_row = logout_row.clone();
        move |_| {
            let desired = state.upscale().as_index();
            if upscale_row.selected() != desired {
                syncing.set(true);
                upscale_row.set_selected(desired);
                syncing.set(false);
            }
            let desired_dev = state.dev_overlay();
            if dev_overlay_row.is_active() != desired_dev {
                syncing_dev.set(true);
                dev_overlay_row.set_active(desired_dev);
                syncing_dev.set(false);
            }
            sync_account_subtitle(&state, &logout_row);
        }
    });

    page.upcast()
}
