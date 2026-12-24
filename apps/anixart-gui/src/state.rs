use std::cell::RefCell;
use std::fmt;
use std::path::PathBuf;
use std::rc::Rc;

use anixart_api::models::Profile;
use anixart_api::{ApiClient, ApiError};

use crate::config;
use crate::downloads::{DownloadManager, DownloadQuality};
use crate::upscale::UpscaleMode;

#[derive(Default)]
struct AppData {
    base_url: String,
    token: Option<String>,
    profile_id: Option<i64>,
    profile: Option<Profile>,
    client: Option<ApiClient>,
    upscale: UpscaleMode,
    deband: bool,
    dev_overlay: bool,
    download_dir: PathBuf,
    download_quality: DownloadQuality,
    downloads: DownloadManager,
    session_epoch: u64,
}

impl fmt::Debug for AppData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppData")
            .field("base_url", &self.base_url)
            .field("has_token", &self.token.is_some())
            .field("profile_id", &self.profile_id)
            .field("upscale", &self.upscale)
            .field("deband", &self.deband)
            .field("dev_overlay", &self.dev_overlay)
            .field("download_dir", &self.download_dir)
            .field("download_quality", &self.download_quality)
            .finish()
    }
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
            download_dir: config::default_download_dir(),
            ..AppData::default()
        };
        Self(Rc::new(RefCell::new(data)))
    }

    pub fn base_url(&self) -> String {
        self.0.borrow().base_url.clone()
    }

    pub fn set_base_url(&self, url: impl Into<String>) {
        let mut data = self.0.borrow_mut();
        data.base_url = url.into();
        data.client = None;
    }

    pub fn set_token(&self, token: Option<String>) {
        let mut data = self.0.borrow_mut();
        if data.token != token {
            data.session_epoch = data.session_epoch.wrapping_add(1);
        }
        data.token = token;
        data.client = None;
    }

    /// Монотонно растущий счётчик смены аккаунта/сессии для сброса кеша UI-вкладок.
    pub fn session_epoch(&self) -> u64 {
        self.0.borrow().session_epoch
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

    pub fn upscale(&self) -> UpscaleMode {
        self.0.borrow().upscale
    }

    pub fn set_upscale(&self, mode: UpscaleMode) {
        self.0.borrow_mut().upscale = mode;
    }

    pub fn deband(&self) -> bool {
        self.0.borrow().deband
    }

    pub fn set_deband(&self, enabled: bool) {
        self.0.borrow_mut().deband = enabled;
    }

    pub fn dev_overlay(&self) -> bool {
        self.0.borrow().dev_overlay
    }

    pub fn set_dev_overlay(&self, enabled: bool) {
        self.0.borrow_mut().dev_overlay = enabled;
    }

    pub fn download_dir(&self) -> PathBuf {
        self.0.borrow().download_dir.clone()
    }

    pub fn set_download_dir(&self, path: PathBuf) {
        self.0.borrow_mut().download_dir = path;
    }

    pub fn download_quality(&self) -> DownloadQuality {
        self.0.borrow().download_quality
    }

    pub fn set_download_quality(&self, quality: DownloadQuality) {
        self.0.borrow_mut().download_quality = quality;
    }

    pub fn downloads(&self) -> DownloadManager {
        self.0.borrow().downloads.clone()
    }

    /// Клиент API с текущим базовым URL и токеном (переиспользует общий пул соединений).
    pub fn client(&self) -> Result<ApiClient, ApiError> {
        let mut data = self.0.borrow_mut();
        if let Some(client) = &data.client {
            return Ok(client.clone());
        }
        let client = ApiClient::new(&data.base_url)?;
        let client = match &data.token {
            Some(token) => client.with_token(token.clone()),
            None => client,
        };
        data.client = Some(client.clone());
        Ok(client)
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

    #[test]
    fn updating_base_url_or_token_invalidates_cached_client() {
        let state = AppState::new("https://a.example");
        let first = state.client().unwrap();
        assert_eq!(first.base_url().as_str(), "https://a.example/");
        assert_eq!(first.token(), None);

        state.set_token(Some("tok".into()));
        assert_eq!(state.client().unwrap().token(), Some("tok"));

        state.set_base_url("https://b.example");
        let second = state.client().unwrap();
        assert_eq!(second.base_url().as_str(), "https://b.example/");
        assert_eq!(second.token(), Some("tok"));
    }
}
