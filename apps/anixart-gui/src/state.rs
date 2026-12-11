use std::cell::RefCell;
use std::rc::Rc;

use anixart_api::models::Profile;
use anixart_api::{ApiClient, ApiError};

#[derive(Debug, Default)]
struct AppData {
    base_url: String,
    token: Option<String>,
    profile_id: Option<i64>,
    profile: Option<Profile>,
}

/// Состояние GUI-приложения (один поток GTK, поэтому `Rc<RefCell>`).
#[derive(Clone, Debug)]
pub struct AppState(Rc<RefCell<AppData>>);

impl Default for AppState {
    fn default() -> Self {
        Self::new(anixart_api::DEFAULT_BASE_URL)
    }
}

impl AppState {
    pub fn new(base_url: impl Into<String>) -> Self {
        let data = AppData {
            base_url: base_url.into(),
            ..AppData::default()
        };
        Self(Rc::new(RefCell::new(data)))
    }

    pub fn base_url(&self) -> String {
        self.0.borrow().base_url.clone()
    }

    pub fn set_base_url(&self, url: impl Into<String>) {
        self.0.borrow_mut().base_url = url.into();
    }

    pub fn set_token(&self, token: Option<String>) {
        self.0.borrow_mut().token = token;
    }

    pub fn profile_id(&self) -> Option<i64> {
        self.0.borrow().profile_id
    }

    pub fn set_profile_id(&self, id: Option<i64>) {
        self.0.borrow_mut().profile_id = id;
    }

    pub fn profile(&self) -> Option<Profile> {
        self.0.borrow().profile.clone()
    }

    pub fn set_profile(&self, profile: Option<Profile>) {
        self.0.borrow_mut().profile = profile;
    }

    pub fn is_authed(&self) -> bool {
        self.0.borrow().token.is_some()
    }

    /// Клиент API с текущим базовым URL и токеном (если он есть).
    pub fn client(&self) -> Result<ApiClient, ApiError> {
        let data = self.0.borrow();
        let client = ApiClient::new(&data.base_url)?;
        Ok(match &data.token {
            Some(token) => client.with_token(token.clone()),
            None => client,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_uses_state_base_url_and_token() {
        let state = AppState::new("https://example.com");
        state.set_token(Some("abc".into()));
        let client = state.client().unwrap();
        assert_eq!(client.base_url().as_str(), "https://example.com/");
        assert_eq!(client.token(), Some("abc"));
        assert!(state.is_authed());
    }

    #[test]
    fn anonymous_client_has_no_token() {
        let state = AppState::default();
        assert!(!state.is_authed());
        assert_eq!(state.client().unwrap().token(), None);
    }
}
