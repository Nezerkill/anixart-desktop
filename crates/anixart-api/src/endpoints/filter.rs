use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{PageableResponse, Release};

/// Каталог с фильтрацией (`POST filter/{page}`).
pub struct FilterApi<'a> {
    client: &'a ApiClient,
}

impl<'a> FilterApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    /// Запрос страницы каталога. Тело — JSON `FilterRequest`
    /// (передаётся как значение: полей много и все опциональны).
    pub async fn filter(
        &self,
        page: u32,
        request: &serde_json::Value,
    ) -> Result<PageableResponse<Release>, ApiError> {
        let path = format!("filter/{page}");
        if self.client.token().is_some() {
            self.client.post_json_authed(&path, request).await
        } else {
            self.client.post_json(&path, request).await
        }
    }
}
