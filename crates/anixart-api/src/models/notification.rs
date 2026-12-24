use serde::Deserialize;
use serde_json::Value;

use super::de_default;

/// Уведомление профиля. Полиморфно по полю `type`; специфичные поля лежат в `extra`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct NotificationItem {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(rename = "is_new", alias = "isNew", default, deserialize_with = "de_default")]
    pub is_new: bool,
    #[serde(rename = "is_pushed", alias = "isPushed", default, deserialize_with = "de_default")]
    pub is_pushed: bool,
    #[serde(default, deserialize_with = "de_default")]
    pub timestamp: i64,
    #[serde(rename = "type", default, deserialize_with = "de_default")]
    pub kind: String,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

fn id_from_value(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::Number(number)) => number.as_i64(),
        Some(Value::Object(object)) => object.get("id").and_then(Value::as_i64),
        _ => None,
    }
}

impl NotificationItem {
    /// id релиза, к которому ведёт уведомление (включая вложенные `episode.release` и `comment.release`).
    #[must_use]
    pub fn release_id(&self) -> Option<i64> {
        if let Some(id) = self
            .extra
            .get("release_id")
            .or_else(|| self.extra.get("releaseId"))
            .and_then(Value::as_i64)
        {
            return Some(id);
        }
        if let Some(id) = id_from_value(self.extra.get("release")) {
            return Some(id);
        }
        if let Some(id) = self
            .extra
            .get("episode")
            .and_then(|ep| id_from_value(ep.get("release")).or_else(|| ep.get("releaseId").and_then(Value::as_i64)))
        {
            return Some(id);
        }
        self.extra
            .get("comment")
            .and_then(|c| id_from_value(c.get("release")).or_else(|| c.get("release_id").and_then(Value::as_i64)))
    }

    /// id профиля, связанного с уведомлением.
    #[must_use]
    pub fn profile_id(&self) -> Option<i64> {
        if let Some(id) = self
            .extra
            .get("profile_id")
            .or_else(|| self.extra.get("profileId"))
            .and_then(Value::as_i64)
        {
            return Some(id);
        }
        id_from_value(self.extra.get("profile"))
            .or_else(|| id_from_value(self.extra.get("by_profile")))
            .or_else(|| id_from_value(self.extra.get("byProfile")))
            .or_else(|| {
                self.extra
                    .get("comment")
                    .and_then(|c| id_from_value(c.get("profile")))
            })
    }

    /// Человекочитаемая категория.
    #[must_use]
    pub fn title(&self) -> &'static str {
        match self.kind.as_str() {
            "friend" => "Заявка в друзья",
            "episode" => "Новый эпизод",
            "releaseComment" => "Комментарий к релизу",
            "collectionComment" => "Комментарий к коллекции",
            "myCollection" => "Ответ на комментарий коллекции",
            "article" => "Статья",
            "articleComment" => "Комментарий к статье",
            "myArticle" => "Ответ на комментарий статьи",
            "relatedRelease" => "Связанный релиз",
            _ => "Уведомление",
        }
    }
}

/// Ответ `notification/count`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct NotificationCountResponse {
    pub code: i32,
    pub count: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_fields_and_type() {
        let item: NotificationItem = serde_json::from_str(
            r#"{"id":3,"is_new":true,"is_pushed":false,"timestamp":100,"type":"episode","release_id":42}"#,
        )
        .unwrap();
        assert_eq!(item.id, 3);
        assert!(item.is_new);
        assert_eq!(item.kind, "episode");
        assert_eq!(item.release_id(), Some(42));
        assert_eq!(item.title(), "Новый эпизод");
    }

    #[test]
    fn release_id_from_object() {
        let item: NotificationItem = serde_json::from_str(
            r#"{"id":4,"type":"releaseComment","release":{"id":7,"title_ru":"X"}}"#,
        )
        .unwrap();
        assert_eq!(item.release_id(), Some(7));
    }

    #[test]
    fn unknown_type_is_tolerated() {
        let item: NotificationItem =
            serde_json::from_str(r#"{"id":5,"type":"somethingNew","foo":1}"#).unwrap();
        assert_eq!(item.title(), "Уведомление");
        assert_eq!(item.extra.get("foo").unwrap(), 1);
    }

    #[test]
    fn count_parses() {
        let count: NotificationCountResponse =
            serde_json::from_str(r#"{"code":0,"count":12}"#).unwrap();
        assert_eq!(count.count, 12);
    }
}
