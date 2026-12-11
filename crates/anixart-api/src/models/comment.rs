use serde::{Deserialize, Serialize};

use super::Release;

/// Краткий профиль автора комментария.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProfileCompact {
    pub id: i64,
    pub login: String,
    pub avatar: String,
    #[serde(rename = "privilege_level", alias = "privilegeLevel")]
    pub privilege_level: i64,
    #[serde(rename = "is_banned", alias = "isBanned")]
    pub is_banned: bool,
    #[serde(rename = "is_sponsor", alias = "isSponsor")]
    pub is_sponsor: bool,
}

/// Комментарий к релизу.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ReleaseComment {
    pub id: i64,
    #[serde(rename = "is_deleted")]
    pub is_deleted: bool,
    #[serde(rename = "is_edited")]
    pub is_edited: bool,
    #[serde(rename = "is_reply")]
    pub is_reply: bool,
    #[serde(rename = "is_spoiler")]
    pub is_spoiler: bool,
    #[serde(rename = "likes_count")]
    pub likes_count: i32,
    #[serde(rename = "parent_comment_id")]
    pub parent_comment_id: Option<i64>,
    pub profile: Option<ProfileCompact>,
    #[serde(rename = "reply_count")]
    pub reply_count: i64,
    pub timestamp: i64,
    #[serde(rename = "type")]
    pub comment_type: i32,
    pub vote: i32,
    #[serde(rename = "vote_count")]
    pub vote_count: i32,
    pub message: String,
    #[serde(rename = "can_like")]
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
