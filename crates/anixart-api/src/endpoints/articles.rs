use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{ArticleResponse, Response};

/// Статьи.
pub struct ArticleApi<'a> {
    client: &'a ApiClient,
}

impl<'a> ArticleApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn article(&self, id: i64) -> Result<ArticleResponse, ApiError> {
        self.client
            .get_optional_authed(&format!("article/{id}"), &[])
            .await
    }

    pub async fn vote(&self, id: i64, vote: i32) -> Result<Response, ApiError> {
        self.client
            .get_authed(&format!("article/vote/{id}/{vote}"), &[])
            .await
    }
}
