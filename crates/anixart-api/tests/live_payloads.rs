//! Проверка моделей на полных реальных ответах API (сняты 2026-12-10 с api-s.anixsekai.com).

use anixart_api::models::{Episode, Profile, Release, Type};

fn fixture(name: &str) -> serde_json::Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).expect("fixture");
    serde_json::from_str(&text).expect("valid json")
}

#[test]
fn parses_live_release() {
    let value = fixture("release_1.json");
    let release: Release = serde_json::from_value(value["release"].clone()).unwrap();
    assert_eq!(release.id, 1);
    assert!(!release.title_ru.is_empty());
    assert!(release.vote_count > 0);
}

#[test]
fn parses_live_episodes() {
    let value = fixture("episodes.json");
    let episodes = value["episodes"].as_array().expect("episodes");
    assert!(!episodes.is_empty());
    for item in episodes {
        let episode: Episode = serde_json::from_value(item.clone()).unwrap();
        assert!(episode.id > 0);
    }
}

#[test]
fn parses_live_types() {
    let value = fixture("types.json");
    let types = value["types"].as_array().expect("types");
    assert!(!types.is_empty());
    for item in types {
        let entry: Type = serde_json::from_value(item.clone()).unwrap();
        assert!(entry.id > 0);
    }
}

#[test]
fn parses_live_profile() {
    let value = fixture("profile_1.json");
    let profile: Profile = serde_json::from_value(value["profile"].clone()).unwrap();
    assert_eq!(profile.id, 1);
    assert!(!profile.login.is_empty());
}

#[test]
fn parses_live_types_response() {
    use anixart_api::models::TypesResponse;
    let value = fixture("episode_types.json");
    let response: TypesResponse = serde_json::from_value(value).unwrap();
    assert!(!response.types.is_empty());
}

#[test]
fn parses_live_sources_response() {
    use anixart_api::models::SourcesResponse;
    let value = fixture("episode_sources.json");
    let response: SourcesResponse = serde_json::from_value(value).unwrap();
    assert!(!response.sources.is_empty());
}

#[test]
fn parses_live_episode_list_response() {
    use anixart_api::models::EpisodeResponse;
    let value = fixture("episode_list.json");
    let response: EpisodeResponse = serde_json::from_value(value).unwrap();
    assert!(!response.episodes.is_empty());
}
