use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{
    CommentAddRequest, CommentAddResponse, PageableResponse, ReleaseComment, Response,
};

/// Комментарии к релизам.
pub struct ReleaseCommentApi<'a> {
    client: &'a ApiClient,
}

impl<'a> ReleaseCommentApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn comments(
        &self,
        release_id: i64,
        page: u32,
        sort: i32,
    ) -> Result<PageableResponse<ReleaseComment>, ApiError> {
        let sort = sort.to_string();
        self.client
            .get_optional_authed(
                &format!("release/comment/all/{release_id}/{page}"),
                &[("sort", &sort)],
            )
            .await
    }

    pub async fn replies(
        &self,
        comment_id: i64,
        page: u32,
        sort: i32,
    ) -> Result<PageableResponse<ReleaseComment>, ApiError> {
        let sort = sort.to_string();
        self.client
            .post_optional_authed_query(
                &format!("release/comment/replies/{comment_id}/{page}"),
                &[("sort", &sort)],
            )
            .await
    }

    pub async fn add(
        &self,
        release_id: i64,
        request: &CommentAddRequest,
    ) -> Result<CommentAddResponse<ReleaseComment>, ApiError> {
        self.client
            .post_json_authed(&format!("release/comment/add/{release_id}"), request)
            .await
    }

    pub async fn delete(&self, comment_id: i64) -> Result<Response, ApiError> {
        self.client
            .get_authed(&format!("release/comment/delete/{comment_id}"), &[])
            .await
    }

    pub async fn vote(&self, comment_id: i64, vote: i32) -> Result<Response, ApiError> {
        self.client
            .get_authed(&format!("release/comment/vote/{comment_id}/{vote}"), &[])
            .await
    }
}
