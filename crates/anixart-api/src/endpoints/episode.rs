use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{
    EpisodeResponse, EpisodeTargetResponse, Response, SourcesResponse, TypesResponse,
};

/// Эпизоды релиза: типы озвучек, источники, эпизоды, обновление ссылки, отметки просмотра.
pub struct EpisodeApi<'a> {
    client: &'a ApiClient,
}

impl<'a> EpisodeApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn types(&self, release_id: i64) -> Result<TypesResponse, ApiError> {
        self.client
            .get_optional_authed(&format!("episode/{release_id}"), &[])
            .await
    }

    pub async fn sources(
        &self,
        release_id: i64,
        type_id: i64,
    ) -> Result<SourcesResponse, ApiError> {
        self.client
            .get(&format!("episode/{release_id}/{type_id}"), &[])
            .await
    }

    pub async fn episodes(
        &self,
        release_id: i64,
        type_id: i64,
        source_id: i64,
        sort: i32,
    ) -> Result<EpisodeResponse, ApiError> {
        let sort = sort.to_string();
        self.client
            .get_optional_authed(
                &format!("episode/{release_id}/{type_id}/{source_id}"),
                &[("sort", &sort)],
            )
            .await
    }

    pub async fn target(
        &self,
        release_id: i64,
        source_id: i64,
        position: i32,
    ) -> Result<EpisodeTargetResponse, ApiError> {
        self.client
            .get(
                &format!("episode/target/{release_id}/{source_id}/{position}"),
                &[],
            )
            .await
    }

    pub async fn watch(
        &self,
        release_id: i64,
        source_id: i64,
        position: i32,
    ) -> Result<Response, ApiError> {
        self.client
            .post_authed(&format!(
                "episode/watch/{release_id}/{source_id}/{position}"
            ))
            .await
    }

    pub async fn unwatch(
        &self,
        release_id: i64,
        source_id: i64,
        position: i32,
    ) -> Result<Response, ApiError> {
        self.client
            .post_authed(&format!(
                "episode/unwatch/{release_id}/{source_id}/{position}"
            ))
            .await
    }
}
