use serde::Deserialize;

use super::{Episode, Source, Type};

/// Ответ `GET episode/{releaseId}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TypesResponse {
    pub code: i32,
    pub types: Vec<Type>,
}

/// Ответ `GET episode/{releaseId}/{typeId}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SourcesResponse {
    pub code: i32,
    pub sources: Vec<Source>,
}

/// Ответ `GET episode/{releaseId}/{typeId}/{sourceId}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct EpisodeResponse {
    pub code: i32,
    pub episodes: Vec<Episode>,
}

/// Ответ `GET episode/target/{releaseId}/{sourceId}/{position}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct EpisodeTargetResponse {
    pub code: i32,
    pub episode: Option<Episode>,
}
