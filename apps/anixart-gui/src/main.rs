use adw::prelude::*;
use anixart_api::store::{default_token_path, FileTokenStore, TokenStore};
use libadwaita as adw;

mod api;
mod config;
mod google_oauth;
mod images;
mod mpv;
mod runtime;
mod state;
mod ui;

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id("com.swiftsoft.anixartd.desktop")
        .build();
    app.connect_activate(build_ui);
    app.run()
}

fn build_ui(app: &adw::Application) {
    let state = state::AppState::default();
    if let Some(url) = config::load_base_url() {
        state.set_base_url(url);
    }
    if let Some(id) = config::load_profile_id() {
        state.set_profile_id(Some(id));
    }
    let store = FileTokenStore::new(
        default_token_path().unwrap_or_else(|| std::path::PathBuf::from("anixart-token")),
    );
    if let Ok(Some(token)) = store.load() {
        state.set_token(Some(token));
    }

    let window = ui::shell::build(app, state, store);
    window.present();
}
