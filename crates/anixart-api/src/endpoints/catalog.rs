use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{
    ConfigUrlsResponse, ReleaseResponse, ReleaseSearchResponse, SearchRequest, TypeResponse,
};

const API_VERSION: (&str, &str) = ("API-Version", "v2");

/// Каталог: релизы, поиск, связанные, типы, конфигурация.
pub struct CatalogApi<'a> {
    client: &'a ApiClient,
}

impl<'a> CatalogApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn release(&self, id: i64, extended: bool) -> Result<ReleaseResponse, ApiError> {
        let extended = if extended { "true" } else { "false" };
        self.client
            .get_optional_authed(&format!("release/{id}"), &[("extended_mode", extended)])
            .await
    }

    pub async fn search_releases(
        &self,
        query: &str,
        page: u32,
    ) -> Result<ReleaseSearchResponse, ApiError> {
        let body = SearchRequest {
            query: query.to_owned(),
            search_by: 0,
        };
        self.client
            .post_json_authed_headers(&format!("search/releases/{page}"), &body, &[API_VERSION])
            .await
    }

    pub async fn related(
        &self,
        id: i64,
        page: u32,
    ) -> Result<crate::models::PageableResponse<crate::models::Release>, ApiError> {
        self.client
            .get_authed_headers(&format!("related/{id}/{page}"), &[], &[API_VERSION])
            .await
    }

    pub async fn types(&self) -> Result<TypeResponse, ApiError> {
        self.client.get_optional_authed("type/all", &[]).await
    }

    pub async fn config_urls(&self, version_code: u32) -> Result<ConfigUrlsResponse, ApiError> {
        let version = version_code.to_string();
        self.client
            .get(
                "config/urls",
                &[("version_code", &version), ("is_beta", "false")],
            )
            .await
    }
}
