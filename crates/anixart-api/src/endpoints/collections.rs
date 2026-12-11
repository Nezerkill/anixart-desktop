use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{
    CollectionCreateEditRequest, CollectionCreateEditResponse, CollectionResponse,
    PageableResponse, Release, Response,
};

/// Публичное чтение коллекций.
pub struct CollectionApi<'a> {
    client: &'a ApiClient,
}

impl<'a> CollectionApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn collection(&self, id: i64) -> Result<CollectionResponse, ApiError> {
        self.client
            .get_optional_authed(&format!("collection/{id}"), &[])
            .await
    }

    pub async fn collections(
        &self,
        page: u32,
    ) -> Result<PageableResponse<crate::models::Collection>, ApiError> {
        self.client
            .get_optional_authed(
                &format!("collection/all/{page}"),
                &[("previous_page", "0"), ("where", "0"), ("sort", "0")],
            )
            .await
    }

    pub async fn releases(
        &self,
        id: i64,
        page: u32,
    ) -> Result<PageableResponse<Release>, ApiError> {
        self.client
            .get_optional_authed(&format!("collection/{id}/releases/{page}"), &[])
            .await
    }
}

/// Собственные коллекции пользователя (нужен токен).
pub struct CollectionMyApi<'a> {
    client: &'a ApiClient,
}

impl<'a> CollectionMyApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn create(
        &self,
        request: &CollectionCreateEditRequest,
    ) -> Result<CollectionCreateEditResponse, ApiError> {
        self.client
            .post_json_authed("collectionMy/create", request)
            .await
    }

    pub async fn edit(
        &self,
        id: i64,
        request: &CollectionCreateEditRequest,
    ) -> Result<CollectionCreateEditResponse, ApiError> {
        self.client
            .post_json_authed(&format!("collectionMy/edit/{id}"), request)
            .await
    }

    pub async fn delete(&self, id: i64) -> Result<Response, ApiError> {
        self.client
            .get_authed(&format!("collectionMy/delete/{id}"), &[])
            .await
    }

    pub async fn release_add(
        &self,
        collection_id: i64,
        release_id: i64,
    ) -> Result<Response, ApiError> {
        let release = release_id.to_string();
        self.client
            .get_authed(
                &format!("collectionMy/release/add/{collection_id}"),
                &[("release_id", &release)],
            )
            .await
    }

    pub async fn releases(&self, id: i64) -> Result<PageableResponse<Release>, ApiError> {
        self.client
            .get_authed(&format!("collectionMy/{id}/releases"), &[])
            .await
    }
}
