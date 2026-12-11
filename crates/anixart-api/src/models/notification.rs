use serde::Deserialize;
use serde_json::Value;

/// Уведомление профиля. Полиморфно по полю `type`; специфичные поля лежат в `extra`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct NotificationItem {
    pub id: i64,
    #[serde(rename = "is_new")]
    pub is_new: bool,
    #[serde(rename = "is_pushed")]
    pub is_pushed: bool,
    pub timestamp: i64,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl NotificationItem {
    /// id релиза, к которому ведёт уведомление (если он есть в payload).
    #[must_use]
    pub fn release_id(&self) -> Option<i64> {
        if let Some(id) = self.extra.get("release_id").and_then(Value::as_i64) {
            return Some(id);
        }
        match self.extra.get("release") {
            Some(Value::Number(number)) => number.as_i64(),
            Some(Value::Object(object)) => object.get("id").and_then(Value::as_i64),
            _ => None,
        }
    }

    /// id профиля, связанного с уведомлением.
    #[must_use]
    pub fn profile_id(&self) -> Option<i64> {
        if let Some(id) = self.extra.get("profile_id").and_then(Value::as_i64) {
            return Some(id);
        }
        self.extra
            .get("profile")
            .and_then(|profile| profile.get("id"))
            .and_then(Value::as_i64)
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
