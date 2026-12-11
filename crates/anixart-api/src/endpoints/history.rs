use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{PageableResponse, Release, Response};

/// История просмотров.
pub struct HistoryApi<'a> {
    client: &'a ApiClient,
}

impl<'a> HistoryApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn add(
        &self,
        release_id: i64,
        source_id: i64,
        position: i32,
    ) -> Result<Response, ApiError> {
        self.client
            .get_authed(
                &format!("history/add/{release_id}/{source_id}/{position}"),
                &[],
            )
            .await
    }

    pub async fn delete(&self, release_id: i64) -> Result<Response, ApiError> {
        self.client
            .get_authed(&format!("history/delete/{release_id}"), &[])
            .await
    }

    pub async fn history(&self, page: u32) -> Result<PageableResponse<Release>, ApiError> {
        self.client
            .get_authed(&format!("history/{page}"), &[])
            .await
    }
}
