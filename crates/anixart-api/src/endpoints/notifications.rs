use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{NotificationCountResponse, NotificationItem, PageableResponse, Response};

/// Уведомления профиля.
pub struct NotificationApi<'a> {
    client: &'a ApiClient,
}

impl<'a> NotificationApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn all(&self, page: u32) -> Result<PageableResponse<NotificationItem>, ApiError> {
        self.client
            .get_authed(&format!("notification/all/{page}"), &[])
            .await
    }

    pub async fn count(&self) -> Result<NotificationCountResponse, ApiError> {
        self.client.get_authed("notification/count", &[]).await
    }

    /// Отметить все уведомления прочитанными.
    pub async fn mark_read(&self) -> Result<Response, ApiError> {
        self.client.get_authed("notification/read", &[]).await
    }

    pub async fn delete_all(&self) -> Result<Response, ApiError> {
        self.client.get_authed("notification/delete/all", &[]).await
    }
}
