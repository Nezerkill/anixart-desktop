use serde::Deserialize;

use super::de_default;
use super::{Episode, Source, Type};

/// Ответ `GET episode/{releaseId}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TypesResponse {
    #[serde(default, deserialize_with = "de_default")]
    pub code: i32,
    #[serde(default, deserialize_with = "de_default")]
    pub types: Vec<Type>,
}

/// Ответ `GET episode/{releaseId}/{typeId}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SourcesResponse {
    #[serde(default, deserialize_with = "de_default")]
    pub code: i32,
    #[serde(default, deserialize_with = "de_default")]
    pub sources: Vec<Source>,
}

/// Ответ `GET episode/{releaseId}/{typeId}/{sourceId}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct EpisodeResponse {
    #[serde(default, deserialize_with = "de_default")]
    pub code: i32,
    #[serde(default, deserialize_with = "de_default")]
    pub episodes: Vec<Episode>,
}

/// Ответ `GET episode/target/{releaseId}/{sourceId}/{position}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct EpisodeTargetResponse {
    #[serde(default, deserialize_with = "de_default")]
    pub code: i32,
    pub episode: Option<Episode>,
}
