use std::rc::Rc;

use adw::prelude::*;
use anixart_api::store::{FileTokenStore, TokenStore};
use libadwaita as adw;

use crate::{config, state::AppState};

/// Настройки: тема, базовый URL, выход.
pub fn page(state: &AppState, store: &FileTokenStore, on_logout: Rc<dyn Fn()>) -> gtk::Widget {
    let page = adw::PreferencesPage::new();

    let appearance = adw::PreferencesGroup::builder()
        .title("Внешний вид")
        .build();
    let theme_row = adw::ComboRow::builder()
        .title("Тема")
        .model(&gtk::StringList::new(&["Системная", "Светлая", "Тёмная"]))
        .build();
    let manager = adw::StyleManager::default();
    theme_row.set_selected(match manager.color_scheme() {
        adw::ColorScheme::ForceDark => 2,
        adw::ColorScheme::ForceLight => 1,
        _ => 0,
    });
    theme_row.connect_selected_notify(move |row| {
        let scheme = match row.selected() {
            1 => adw::ColorScheme::ForceLight,
            2 => adw::ColorScheme::ForceDark,
            _ => adw::ColorScheme::Default,
        };
        adw::StyleManager::default().set_color_scheme(scheme);
    });
    appearance.add(&theme_row);
    page.add(&appearance);

    let network = adw::PreferencesGroup::builder().title("Сеть").build();
    let url_row = adw::EntryRow::builder()
        .title("Базовый URL API")
        .text(state.base_url())
        .build();
    url_row.connect_changed({
        let state = state.clone();
        move |row| {
            let url = row.text().to_string();
            state.set_base_url(&url);
            config::save_base_url(&url);
        }
    });
    network.add(&url_row);
    page.add(&network);

    let account = adw::PreferencesGroup::builder().title("Аккаунт").build();
    let logout_row = adw::ActionRow::builder().title("Выйти").build();
    logout_row.set_subtitle(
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
    logout_row.set_activatable(true);
    logout_row.connect_activated({
        let state = state.clone();
        let store = store.clone();
        let on_logout = on_logout.clone();
        move |_| {
            let _ = store.clear();
            state.set_token(None);
            state.set_profile(None);
            state.set_profile_id(None);
            config::clear_profile_id();
            on_logout();
        }
    });
    account.add(&logout_row);
    page.add(&account);

    page.upcast()
}
