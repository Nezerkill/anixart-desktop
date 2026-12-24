use serde::{Deserialize, Serialize};

use super::domain::de_default;
use super::{Profile, Release, Type};

/// Ответ `GET release/{id}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ReleaseResponse {
    #[serde(default, deserialize_with = "de_default")]
    pub code: i32,
    pub release: Option<Release>,
}

/// Ответ `POST search/releases/{page}` (не постраничный конверт: свой список + related).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ReleaseSearchResponse {
    #[serde(default, deserialize_with = "de_default")]
    pub code: i32,
    #[serde(alias = "content", default, deserialize_with = "de_default")]
    pub releases: Vec<Release>,
    pub related: Option<serde_json::Value>,
}

/// Ответ `GET type/all`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TypeResponse {
    #[serde(default, deserialize_with = "de_default")]
    pub code: i32,
    #[serde(
        rename = "popular_type_ids",
        alias = "popularTypeIds",
        default,
        deserialize_with = "de_default"
    )]
    pub popular_type_ids: Vec<i64>,
    #[serde(default, deserialize_with = "de_default")]
    pub types: Vec<Type>,
    pub list: Option<Vec<Type>>,
}

/// Ответ `GET config/urls` (поля на сервере размечены snake_case).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ConfigUrlsResponse {
    #[serde(rename = "api_urls", default, deserialize_with = "de_default")]
    pub api_urls: Vec<String>,
    #[serde(rename = "consent_required", default, deserialize_with = "de_default")]
    pub consent_required: bool,
    #[serde(rename = "editor_url", default, deserialize_with = "de_default")]
    pub editor_url: String,
    #[serde(
        rename = "google_auth_available",
        default,
        deserialize_with = "de_default"
    )]
    pub google_auth_available: bool,
    #[serde(
        rename = "should_use_mirror_urls",
        default,
        deserialize_with = "de_default"
    )]
    pub should_use_mirror_urls: bool,
    #[serde(rename = "static_domain", default, deserialize_with = "de_default")]
    pub static_domain: String,
    #[serde(
        rename = "telegram_auth_available",
        default,
        deserialize_with = "de_default"
    )]
    pub telegram_auth_available: bool,
    #[serde(rename = "vk_auth_available", default, deserialize_with = "de_default")]
    pub vk_auth_available: bool,
    #[serde(
        rename = "yandex_auth_available",
        default,
        deserialize_with = "de_default"
    )]
    pub yandex_auth_available: bool,
}

/// Тело поисковых запросов.
#[derive(Debug, Clone, Serialize)]
pub struct SearchRequest {
    pub query: String,
    #[serde(rename = "searchBy")]
    pub search_by: i32,
}

/// Ответ `GET profile/info`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ProfileInfoResponse {
    #[serde(default, deserialize_with = "de_default")]
    pub code: i32,
    #[serde(rename = "channel_id", alias = "channelId")]
    #[serde(default, deserialize_with = "de_default")]
    pub channel_id: i64,
    #[serde(rename = "is_perm_banned", alias = "isPermBanned")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_perm_banned: bool,
    #[serde(rename = "is_sponsor", alias = "isSponsor")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_sponsor: bool,
    #[serde(rename = "privilege_level", alias = "privilegeLevel")]
    #[serde(default, deserialize_with = "de_default")]
    pub privilege_level: i64,
    #[serde(rename = "rating_score", alias = "ratingScore")]
    #[serde(default, deserialize_with = "de_default")]
    pub rating_score: f64,
    #[serde(rename = "sponsorshipExpires", alias = "sponsorship_expires")]
    #[serde(default, deserialize_with = "de_default")]
    pub sponsorship_expires: i64,
}

/// Ответ `GET profile/{id}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ProfileResponse {
    pub code: i32,
    #[serde(rename = "is_my_profile", alias = "isMyProfile")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_my_profile: bool,
    pub profile: Option<Profile>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Реальный ответ api-s.anixsekai.com/config/urls (снят 2026-12-10).
    #[test]
    fn config_urls_parses_live_payload() {
        let r: ConfigUrlsResponse = serde_json::from_str(
            r#"{"api_urls":["https://api-s.anixsekai.com/","https://api.anixsekai.com/","https://api-s2.anixsekai.com/"],"should_use_mirror_urls":false,"google_auth_available":true,"telegram_auth_available":true,"yandex_auth_available":true,"vk_auth_available":true,"consent_required":false}"#,
        )
        .unwrap();
        assert_eq!(r.api_urls.len(), 3);
        assert!(r.google_auth_available);
        assert!(!r.should_use_mirror_urls);
        assert_eq!(r.editor_url, "");
    }

    #[test]
    fn profile_info_tolerates_null() {
        let info: ProfileInfoResponse = serde_json::from_str(
            r#"{"code":0,"channelId":null,"isPermBanned":null,"isSponsor":null,"privilegeLevel":null,"ratingScore":null,"sponsorshipExpires":null}"#,
        )
        .unwrap();
        assert_eq!(info.privilege_level, 0);
        assert!(!info.is_sponsor);
    }

    #[test]
    fn release_search_response_parses() {
        let r: ReleaseSearchResponse = serde_json::from_str(
            r#"{"code":0,"releases":[{"id":1,"titleRu":"Наруто"}],"related":{"id":1}}"#,
        )
        .unwrap();
        assert_eq!(r.releases[0].title_ru, "Наруто");
        assert!(r.related.is_some());
    }
}
