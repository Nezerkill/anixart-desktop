use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{Article, PageableResponse};

/// Лента статей.
pub struct FeedApi<'a> {
    client: &'a ApiClient,
}

impl<'a> FeedApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    /// Персональная лента. `date` — курсор/дата, `channel_id` фильтрует по каналу.
    pub async fn feed(
        &self,
        page: u32,
        channel_id: Option<i64>,
        date: i32,
    ) -> Result<PageableResponse<Article>, ApiError> {
        let channel = channel_id.map(|value| value.to_string());
        let date = date.to_string();
        let mut query: Vec<(&str, &str)> = vec![("date", &date)];
        if let Some(channel) = &channel {
            query.push(("channel_id", channel));
        }
        self.client
            .get_optional_authed(&format!("feed/all/{page}"), &query)
            .await
    }

    /// Глобальная лента последних статей.
    pub async fn latest_articles(&self, page: u32) -> Result<PageableResponse<Article>, ApiError> {
        self.client
            .get_optional_authed(&format!("feed/latest/all/{page}"), &[])
            .await
    }
}
