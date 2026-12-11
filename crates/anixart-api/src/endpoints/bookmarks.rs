use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{PageableResponse, Release};

/// Избранные релизы.
pub struct FavoriteApi<'a> {
    client: &'a ApiClient,
}

impl<'a> FavoriteApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn favorites(
        &self,
        page: u32,
        sort: Option<i32>,
    ) -> Result<PageableResponse<Release>, ApiError> {
        let sort = sort.map(|value| value.to_string());
        let mut query: Vec<(&str, &str)> = Vec::new();
        if let Some(sort) = &sort {
            query.push(("sort", sort));
        }
        self.client
            .get_authed(&format!("favorite/all/{page}"), &query)
            .await
    }

    pub async fn add(&self, release_id: i64) -> Result<crate::models::Response, ApiError> {
        self.client
            .get_authed(&format!("favorite/add/{release_id}"), &[])
            .await
    }

    pub async fn delete(&self, release_id: i64) -> Result<crate::models::Response, ApiError> {
        self.client
            .get_authed(&format!("favorite/delete/{release_id}"), &[])
            .await
    }
}

/// Списки профиля по статусам (0 избранное, 1 смотрю, 2 в планах, 3 просмотрено, 4 отложено, 5 брошено).
pub struct ProfileListApi<'a> {
    client: &'a ApiClient,
}

impl<'a> ProfileListApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn profile_list(
        &self,
        status: i32,
        page: u32,
    ) -> Result<PageableResponse<Release>, ApiError> {
        self.client
            .get_authed(&format!("profile/list/all/{status}/{page}"), &[])
            .await
    }

    pub async fn add(
        &self,
        status: i32,
        release_id: i64,
    ) -> Result<crate::models::Response, ApiError> {
        self.client
            .get_authed(&format!("profile/list/add/{status}/{release_id}"), &[])
            .await
    }

    pub async fn delete(
        &self,
        status: i32,
        release_id: i64,
    ) -> Result<crate::models::Response, ApiError> {
        self.client
            .get_authed(&format!("profile/list/delete/{status}/{release_id}"), &[])
            .await
    }
}
