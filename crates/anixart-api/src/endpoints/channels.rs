use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{
    Channel, ChannelCreateEditRequest, ChannelCreateEditResponse, ChannelResponse,
    ChannelUploadResponse, ChannelsFilterRequest, PageableResponse, Response,
};

/// Каналы.
pub struct ChannelApi<'a> {
    client: &'a ApiClient,
}

impl<'a> ChannelApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn channels(
        &self,
        page: u32,
        filter: &ChannelsFilterRequest,
    ) -> Result<PageableResponse<Channel>, ApiError> {
        let path = format!("channel/all/{page}");
        if self.client.token().is_some() {
            self.client.post_json_authed(&path, filter).await
        } else {
            self.client.post_json(&path, filter).await
        }
    }

    pub async fn channel(&self, id: i64) -> Result<ChannelResponse, ApiError> {
        self.client
            .get_optional_authed(&format!("channel/{id}"), &[])
            .await
    }

    pub async fn create(
        &self,
        request: &ChannelCreateEditRequest,
    ) -> Result<ChannelCreateEditResponse, ApiError> {
        self.client
            .post_json_authed("channel/create", request)
            .await
    }

    pub async fn edit(
        &self,
        id: i64,
        request: &ChannelCreateEditRequest,
    ) -> Result<ChannelCreateEditResponse, ApiError> {
        self.client
            .post_json_authed(&format!("channel/edit/{id}"), request)
            .await
    }

    /// Загрузка аватара (multipart, поле `image`).
    pub async fn avatar_upload(
        &self,
        id: i64,
        file_name: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<ChannelUploadResponse, ApiError> {
        let form = multipart_image(file_name, mime, bytes)?;
        self.client
            .post_multipart_authed(&format!("channel/avatar/upload/{id}"), form)
            .await
    }

    /// Загрузка обложки (multipart, поле `image`).
    pub async fn cover_upload(
        &self,
        id: i64,
        file_name: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<ChannelUploadResponse, ApiError> {
        let form = multipart_image(file_name, mime, bytes)?;
        self.client
            .post_multipart_authed(&format!("channel/cover/upload/{id}"), form)
            .await
    }

    pub async fn cover_delete(&self, id: i64) -> Result<ChannelUploadResponse, ApiError> {
        self.client
            .post_authed(&format!("channel/cover/delete/{id}"))
            .await
    }

    pub async fn delete(&self, id: i64) -> Result<Response, ApiError> {
        self.client
            .post_authed(&format!("channel/delete/{id}"))
            .await
    }
}

fn multipart_image(
    file_name: &str,
    mime: &str,
    bytes: Vec<u8>,
) -> Result<reqwest::multipart::Form, ApiError> {
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name(file_name.to_owned())
        .mime_str(mime)?;
    Ok(reqwest::multipart::Form::new().part("image", part))
}
