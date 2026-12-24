use serde::{Deserialize, Serialize};

use super::domain::de_default;
use super::{Profile, Release};

/// Коллекция релизов.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Collection {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub title: String,
    #[serde(default, deserialize_with = "de_default")]
    pub description: String,
    #[serde(default, deserialize_with = "de_default")]
    pub image: String,
    pub creator: Option<Profile>,
    #[serde(rename = "comment_count", default, deserialize_with = "de_default")]
    pub comment_count: i64,
    #[serde(rename = "creation_date", default, deserialize_with = "de_default")]
    pub creation_date: i64,
    #[serde(
        rename = "favorites_count",
        alias = "favorite_count",
        alias = "favoriteCount",
        default,
        deserialize_with = "de_default"
    )]
    pub favorites_count: i32,
    #[serde(rename = "last_update_date", default, deserialize_with = "de_default")]
    pub last_update_date: i64,
    #[serde(rename = "is_favorite", default, deserialize_with = "de_default")]
    pub is_favorite: bool,
    #[serde(rename = "is_private", default, deserialize_with = "de_default")]
    pub is_private: bool,
    #[serde(default, deserialize_with = "de_default")]
    pub releases: Vec<Release>,
}

/// Ответ `GET collection/{id}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CollectionResponse {
    #[serde(default, deserialize_with = "de_default")]
    pub code: i32,
    pub collection: Option<Collection>,
    #[serde(rename = "completed_count", default, deserialize_with = "de_default")]
    pub completed_count: i64,
    #[serde(rename = "dropped_count", default, deserialize_with = "de_default")]
    pub dropped_count: i64,
    #[serde(rename = "hold_on_count", default, deserialize_with = "de_default")]
    pub hold_on_count: i64,
    #[serde(rename = "plan_count", default, deserialize_with = "de_default")]
    pub plan_count: i64,
    #[serde(rename = "watching_count", default, deserialize_with = "de_default")]
    pub watching_count: i64,
}

/// Тело создания/редактирования коллекции.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CollectionCreateEditRequest {
    pub title: String,
    pub description: String,
    #[serde(rename = "is_private")]
    pub is_private: bool,
    pub releases: Vec<i64>,
}

impl CollectionCreateEditRequest {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }
}

/// Ответ `collectionMy/create|edit`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CollectionCreateEditResponse {
    pub code: i32,
    pub collection: Option<Collection>,
    pub id: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_collection_with_releases() {
        let collection: Collection = serde_json::from_str(
            r#"{"id":3,"title":"Моя подборка","description":"описание","image":"c.png","creator":{"id":1,"login":"user"},"is_private":true,"favorites_count":2,"releases":[{"id":10,"title_ru":"Релиз"}]}"#,
        )
        .unwrap();
        assert_eq!(collection.title, "Моя подборка");
        assert!(collection.is_private);
        assert_eq!(collection.creator.unwrap().login, "user");
        assert_eq!(collection.releases[0].title_ru, "Релиз");
    }

    #[test]
    fn request_uses_is_private_key() {
        let request = CollectionCreateEditRequest {
            is_private: true,
            releases: vec![1, 2],
            ..CollectionCreateEditRequest::new("Новая")
        };
        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(value["title"], "Новая");
        assert_eq!(value["is_private"], true);
        assert_eq!(value["releases"][1], 2);
    }
}
