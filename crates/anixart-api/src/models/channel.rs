use serde::{Deserialize, Serialize};

use super::domain::de_default;

/// Канал (блог-издатель статей).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Channel {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub title: String,
    #[serde(default, deserialize_with = "de_default")]
    pub description: String,
    #[serde(default, deserialize_with = "de_default")]
    pub avatar: String,
    #[serde(default, deserialize_with = "de_default")]
    pub cover: String,
    #[serde(rename = "article_count", default, deserialize_with = "de_default")]
    pub article_count: i32,
    #[serde(rename = "is_subscribed", default, deserialize_with = "de_default")]
    pub is_subscribed: bool,
    #[serde(rename = "is_verified", default, deserialize_with = "de_default")]
    pub is_verified: bool,
    #[serde(rename = "is_blog", default, deserialize_with = "de_default")]
    pub is_blog: bool,
    #[serde(
        rename = "is_commenting_enabled",
        default,
        deserialize_with = "de_default"
    )]
    pub is_commenting_enabled: bool,
    #[serde(
        rename = "is_article_suggestion_enabled",
        default,
        deserialize_with = "de_default"
    )]
    pub is_article_suggestion_enabled: bool,
    #[serde(rename = "subscriber_count")]
    pub subscriber_count: Option<i64>,
    #[serde(default, deserialize_with = "de_default")]
    pub permission: i32,
}

/// Ответ `GET channel/{id}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ChannelResponse {
    pub code: i32,
    pub channel: Option<Channel>,
}

/// Тело `POST channel/create|edit/{id}`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ChannelCreateEditRequest {
    pub title: String,
    pub description: String,
    #[serde(rename = "is_article_suggestion_enabled")]
    pub is_article_suggestion_enabled: bool,
    #[serde(rename = "is_commenting_enabled")]
    pub is_commenting_enabled: bool,
    #[serde(
        rename = "episode_channel_widget_article_count",
        skip_serializing_if = "Option::is_none"
    )]
    pub episode_channel_widget_article_count: Option<i32>,
    #[serde(
        rename = "episode_channel_widget_sort",
        skip_serializing_if = "Option::is_none"
    )]
    pub episode_channel_widget_sort: Option<i32>,
    #[serde(
        rename = "is_episode_channel_widget_enabled",
        skip_serializing_if = "Option::is_none"
    )]
    pub is_episode_channel_widget_enabled: Option<bool>,
}

impl ChannelCreateEditRequest {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }
}

/// Фильтр `POST channel/all/{page}`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ChannelsFilterRequest {
    #[serde(rename = "is_blog", skip_serializing_if = "Option::is_none")]
    pub is_blog: Option<bool>,
    #[serde(rename = "is_subscribed", skip_serializing_if = "Option::is_none")]
    pub is_subscribed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<i32>,
}

/// Ответ загрузки аватара/обложки.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ChannelUploadResponse {
    pub code: i32,
    pub url: Option<String>,
}

/// Ответ `channel/create|edit`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ChannelCreateEditResponse {
    pub code: i32,
    pub channel: Option<Channel>,
    pub id: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_channel() {
        let channel: Channel = serde_json::from_str(
            r#"{"id":2,"title":"Канал","description":"о чём-то","avatar":"a.png","is_subscribed":true,"article_count":3,"unknown":1}"#,
        )
        .unwrap();
        assert_eq!(channel.title, "Канал");
        assert!(channel.is_subscribed);
        assert_eq!(channel.article_count, 3);
    }

    #[test]
    fn parses_channel_with_null_strings() {
        let channel: Channel = serde_json::from_str(
            r#"{"id":2,"title":"Канал","description":null,"avatar":null,"cover":null,"article_count":null,"is_subscribed":null}"#,
        )
        .unwrap();
        assert_eq!(channel.title, "Канал");
        assert!(channel.description.is_empty());
        assert!(channel.avatar.is_empty());
        assert!(channel.cover.is_empty());
    }

    #[test]
    fn request_uses_snake_case_flags() {
        let request = ChannelCreateEditRequest {
            is_commenting_enabled: true,
            ..ChannelCreateEditRequest::new("Новый")
        };
        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(value["title"], "Новый");
        assert_eq!(value["is_commenting_enabled"], true);
        assert_eq!(value["is_article_suggestion_enabled"], false);
        assert!(value.get("episode_channel_widget_sort").is_none());
    }
}
