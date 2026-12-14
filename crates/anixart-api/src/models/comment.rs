use serde::{Deserialize, Serialize};

use super::domain::de_default;
use super::Release;

/// Значения голоса комментария в AnixArt API (`Vote.VOTE_*`).
pub const COMMENT_VOTE_NONE: i32 = 0;
pub const COMMENT_VOTE_MINUS: i32 = 1;
pub const COMMENT_VOTE_PLUS: i32 = 2;

/// Краткий профиль автора комментария.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProfileCompact {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub login: String,
    #[serde(default, deserialize_with = "de_default")]
    pub avatar: String,
    #[serde(
        rename = "privilege_level",
        alias = "privilegeLevel",
        default,
        deserialize_with = "de_default"
    )]
    pub privilege_level: i64,
    #[serde(
        rename = "is_banned",
        alias = "isBanned",
        default,
        deserialize_with = "de_default"
    )]
    pub is_banned: bool,
    #[serde(
        rename = "is_sponsor",
        alias = "isSponsor",
        default,
        deserialize_with = "de_default"
    )]
    pub is_sponsor: bool,
    #[serde(
        rename = "is_verified",
        alias = "isVerified",
        default,
        deserialize_with = "de_default"
    )]
    pub is_verified: bool,
}

/// Комментарий к релизу.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ReleaseComment {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(rename = "is_deleted", default, deserialize_with = "de_default")]
    pub is_deleted: bool,
    #[serde(rename = "is_edited", default, deserialize_with = "de_default")]
    pub is_edited: bool,
    #[serde(rename = "is_reply", default, deserialize_with = "de_default")]
    pub is_reply: bool,
    #[serde(rename = "is_spoiler", default, deserialize_with = "de_default")]
    pub is_spoiler: bool,
    #[serde(rename = "likes_count", default, deserialize_with = "de_default")]
    pub likes_count: i32,
    #[serde(rename = "parent_comment_id")]
    pub parent_comment_id: Option<i64>,
    pub profile: Option<ProfileCompact>,
    #[serde(rename = "reply_count", default, deserialize_with = "de_default")]
    pub reply_count: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub timestamp: i64,
    #[serde(rename = "type", default, deserialize_with = "de_default")]
    pub comment_type: i32,
    #[serde(default, deserialize_with = "de_default")]
    pub vote: i32,
    #[serde(rename = "vote_count", default, deserialize_with = "de_default")]
    pub vote_count: i32,
    #[serde(default, deserialize_with = "de_default")]
    pub message: String,
    #[serde(rename = "can_like", default, deserialize_with = "de_default")]
    pub can_like: bool,
    #[serde(rename = "posted_at_episode")]
    pub posted_at_episode: Option<i32>,
    pub release: Option<super::EntityRef<Release>>,
}

/// Тело добавления комментария.
#[derive(Debug, Clone, Serialize)]
pub struct CommentAddRequest {
    pub message: String,
    #[serde(rename = "parentCommentId")]
    pub parent_comment_id: Option<i64>,
    #[serde(rename = "replyToProfileId")]
    pub reply_to_profile_id: Option<i64>,
    pub spoiler: bool,
}

impl CommentAddRequest {
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            parent_comment_id: None,
            reply_to_profile_id: None,
            spoiler: false,
        }
    }
}

/// Ответ на добавление комментария (коды ошибок: 5 короткий, 6 длинный, 7 лимит, 8 блок-лист).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CommentAddResponse<T> {
    pub code: i32,
    pub comment: Option<T>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_release_comment() {
        let comment: ReleaseComment = serde_json::from_str(
            r#"{"id":5,"message":"Привет","likes_count":3,"is_spoiler":false,"profile":{"id":1,"login":"user","privilege_level":2},"posted_at_episode":4}"#,
        )
        .unwrap();
        assert_eq!(comment.message, "Привет");
        assert_eq!(comment.likes_count, 3);
        assert_eq!(comment.profile.unwrap().login, "user");
        assert_eq!(comment.posted_at_episode, Some(4));
    }

    #[test]
    fn request_uses_camel_case_ids() {
        let request = CommentAddRequest {
            parent_comment_id: Some(1),
            reply_to_profile_id: Some(2),
            ..CommentAddRequest::new("text")
        };
        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(value["parentCommentId"], 1);
        assert_eq!(value["replyToProfileId"], 2);
        assert_eq!(value["message"], "text");
    }
}
