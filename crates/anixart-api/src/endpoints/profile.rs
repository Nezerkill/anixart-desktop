use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{ProfileInfoResponse, ProfileResponse};

/// Профиль текущего пользователя и чужие профили.
pub struct ProfileApi<'a> {
    client: &'a ApiClient,
}

impl<'a> ProfileApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn info(&self) -> Result<ProfileInfoResponse, ApiError> {
        self.client.get_authed("profile/info", &[]).await
    }

    pub async fn profile(&self, id: i64) -> Result<ProfileResponse, ApiError> {
        self.client.get_authed(&format!("profile/{id}"), &[]).await
    }
}
