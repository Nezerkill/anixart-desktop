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

fn main() -> glib::ExitCode {
    // GTK 4.16+ на AMD/Wayland по умолчанию выбирает GSK_RENDERER=vulkan (RADV),
    // из-за чего GtkGLArea + libmpv (radeonsi OpenGL) мерцает при междрайверном обмене FBO.
    // Принудительный OpenGL-рендерер GSK (если пользователь не задал свой) держит UI и видео
    // в одном OpenGL-конвейере без рассинхрона кадров.
    if std::env::var_os("GSK_RENDERER").is_none() {
        std::env::set_var("GSK_RENDERER", "gl");
    }

    let app = adw::Application::builder()
        .application_id("com.swiftsoft.anixartd.desktop")
        .build();
    app.connect_activate(build_ui);
    app.run()
}

fn build_ui(app: &adw::Application) {
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }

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
    let store = FileTokenStore::new(
        default_token_path().unwrap_or_else(|| std::path::PathBuf::from("anixart-token")),
    );
    if let Ok(Some(token)) = store.load() {
        state.set_token(Some(token));
    }

    let window = ui::shell::build(app, state, store);
    window.present();
}
