use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use anixart_api::store::{default_token_path, FileTokenStore, TokenStore};
use libadwaita as adw;

mod api;
mod config;
mod downloads;
mod google_oauth;
mod images;
mod mpv;
mod runtime;
mod state;
mod theme;
mod ui;
mod upscale;

pub const APP_ID: &str = "com.swiftsoft.anixartd";

extern "C" {
    fn gtk_disable_setlocale();
}

fn main() -> glib::ExitCode {
    // Выставляем системную локаль с LC_NUMERIC=C ДО инициализации GTK и запуска любых потоков:
    // libmpv требует LC_NUMERIC=C, а вызов setlocale() после старта рабочих потоков небезопасен.
    unsafe {
        gtk_disable_setlocale();
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
        libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
    }

    // GTK 4.16+ на AMD/Wayland по умолчанию выбирает GSK_RENDERER=vulkan (RADV),
    // из-за чего GtkGLArea + libmpv (radeonsi OpenGL) мерцает при междрайверном обмене FBO.
    // Принудительный OpenGL-рендерер GSK (если пользователь не задал свой) держит UI и видео
    // в одном OpenGL-конвейере без рассинхрона кадров.
    if std::env::var_os("GSK_RENDERER").is_none() {
        std::env::set_var("GSK_RENDERER", "gl");
    }

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .build();
    let active_downloads: Rc<RefCell<Option<downloads::DownloadManager>>> =
        Rc::new(RefCell::new(None));
    app.connect_activate({
        let active_downloads = active_downloads.clone();
        move |app| build_ui(app, &active_downloads)
    });
    app.connect_shutdown(move |_| {
        if let Some(dm) = active_downloads.borrow().as_ref() {
            dm.cancel_all();
        }
    });
    app.run()
}

fn build_ui(
    app: &adw::Application,
    active_downloads: &Rc<RefCell<Option<downloads::DownloadManager>>>,
) {
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }

    gtk::Window::set_default_icon_name(APP_ID);

    let saved_theme = config::load_theme()
        .as_deref()
        .map(theme::AppTheme::from_key)
        .unwrap_or(theme::AppTheme::System);
    theme::apply(saved_theme);

    let state = state::AppState::default();
    if let Some(url) = config::load_base_url() {
        state.set_base_url(url);
    }
    if let Some(id) = config::load_profile_id() {
        state.set_profile_id(Some(id));
    }
    if let Some(mode) = config::load_upscale() {
        state.set_upscale(upscale::UpscaleMode::from_key(&mode));
    }
    if let Some(deband) = config::load_deband() {
        state.set_deband(deband);
    }
    if let Some(dev_overlay) = config::load_dev_overlay() {
        state.set_dev_overlay(dev_overlay);
    }
    if let Some(dir) = config::load_download_dir() {
        state.set_download_dir(dir);
    }
    if let Some(quality) = config::load_download_quality() {
        state.set_download_quality(downloads::DownloadQuality::from_key(&quality));
    }
    state.downloads().load_saved();
    *active_downloads.borrow_mut() = Some(state.downloads());
    images::prune_cache_async();

    let token_path = default_token_path().unwrap_or_else(|| {
        std::env::temp_dir().join(format!("anixart-token-{}", unsafe { libc::getuid() }))
    });
    let store = FileTokenStore::new(token_path);
    if let Ok(Some(token)) = store.load() {
        state.set_token(Some(token));
    }

    let window = ui::shell::build(app, state, store);
    window.present();
}
