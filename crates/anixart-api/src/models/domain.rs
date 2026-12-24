use std::fmt;

use serde::Deserialize;

pub(crate) use super::de_default;

/// Токен профиля: `id` + сам токен, который передаётся как `?token=`.
#[derive(Clone, Default, Deserialize, PartialEq)]
pub struct ProfileToken {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub token: String,
}

impl fmt::Debug for ProfileToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProfileToken")
            .field("id", &self.id)
            .field("has_token", &!self.token.is_empty())
            .finish()
    }
}

/// Профиль пользователя (ключевые поля; неизвестные игнорируются).
///
/// На сервере большинство полей snake_case; для устойчивости указаны aliases camelCase.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Profile {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub login: String,
    pub avatar: Option<String>,
    pub status: Option<String>,
    #[serde(rename = "privilege_level", alias = "privilegeLevel", default, deserialize_with = "de_default")]
    pub privilege_level: i64,
    #[serde(rename = "rating_score", alias = "ratingScore", default, deserialize_with = "de_default")]
    pub rating_score: f64,
    #[serde(rename = "is_banned", alias = "isBanned", default, deserialize_with = "de_default")]
    pub is_banned: bool,
    #[serde(rename = "is_perm_banned", alias = "isPermBanned", default, deserialize_with = "de_default")]
    pub is_perm_banned: bool,
    #[serde(rename = "is_sponsor", alias = "isSponsor")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_sponsor: bool,
    #[serde(alias = "isOnline", default, deserialize_with = "de_default")]
    pub is_online: bool,
    #[serde(alias = "isVerified", default, deserialize_with = "de_default")]
    pub is_verified: bool,
    #[serde(rename = "is_vk_bound", alias = "isVkBound")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_vk_bound: bool,
    #[serde(rename = "is_google_bound", alias = "isGoogleBound")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_google_bound: bool,
    #[serde(rename = "is_telegram_bound", alias = "isTelegramBound")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_telegram_bound: bool,
    #[serde(rename = "is_yandex_bound", alias = "isYandexBound")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_yandex_bound: bool,
    #[serde(rename = "register_date", alias = "registerDate")]
    #[serde(default, deserialize_with = "de_default")]
    pub register_date: i64,
    #[serde(rename = "ban_expires", alias = "banExpires")]
    #[serde(default, deserialize_with = "de_default")]
    pub ban_expires: i64,
    #[serde(rename = "ban_reason", alias = "banReason")]
    pub ban_reason: Option<String>,
    #[serde(rename = "watching_count", alias = "watchingCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub watching_count: i64,
    #[serde(rename = "plan_count", alias = "planCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub plan_count: i64,
    #[serde(rename = "completed_count", alias = "completedCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub completed_count: i64,
    #[serde(rename = "hold_on_count", alias = "holdOnCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub hold_on_count: i64,
    #[serde(rename = "dropped_count", alias = "droppedCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub dropped_count: i64,
    #[serde(rename = "favorite_count", alias = "favoriteCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub favorite_count: i64,
    #[serde(rename = "comment_count", alias = "commentCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub comment_count: i64,
    #[serde(rename = "collection_count", alias = "collectionCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub collection_count: i64,
    #[serde(rename = "friend_count", alias = "friendCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub friend_count: i64,
    #[serde(rename = "watched_episode_count", alias = "watchedEpisodeCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub watched_episode_count: i64,
    #[serde(rename = "watched_time", alias = "watchedTime")]
    #[serde(default, deserialize_with = "de_default")]
    pub watched_time: i64,
    #[serde(rename = "last_activity_time", alias = "lastActivityTime")]
    #[serde(default, deserialize_with = "de_default")]
    pub last_activity_time: i64,
    #[serde(rename = "vk_page", alias = "vkPage")]
    #[serde(default, deserialize_with = "de_default")]
    pub vk_page: String,
    #[serde(rename = "tg_page", alias = "tgPage")]
    #[serde(default, deserialize_with = "de_default")]
    pub tg_page: String,
    #[serde(rename = "inst_page", alias = "instPage")]
    #[serde(default, deserialize_with = "de_default")]
    pub inst_page: String,
    #[serde(rename = "tt_page", alias = "ttPage")]
    #[serde(default, deserialize_with = "de_default")]
    pub tt_page: String,
    #[serde(rename = "discord_page", alias = "discordPage")]
    #[serde(default, deserialize_with = "de_default")]
    pub discord_page: String,
    pub badge: Option<Badge>,
    #[serde(rename = "badges_preview", alias = "badgesPreview")]
    #[serde(default, deserialize_with = "de_default")]
    pub badges_preview: Vec<Badge>,
    #[serde(rename = "preferred_genres", alias = "preferredGenres")]
    #[serde(default, deserialize_with = "de_default")]
    pub preferred_genres: Vec<ProfilePreference>,
    #[serde(rename = "preferred_audiences", alias = "preferredAudiences")]
    #[serde(default, deserialize_with = "de_default")]
    pub preferred_audiences: Vec<ProfilePreference>,
    #[serde(rename = "preferred_themes", alias = "preferredThemes")]
    #[serde(default, deserialize_with = "de_default")]
    pub preferred_themes: Vec<ProfilePreference>,
    #[serde(rename = "watch_dynamics", alias = "watchDynamics")]
    #[serde(default, deserialize_with = "de_default")]
    pub watch_dynamics: Vec<WatchDynamic>,
    #[serde(default, deserialize_with = "de_default")]
    pub history: Vec<Release>,
    #[serde(default, deserialize_with = "de_default")]
    pub votes: Vec<Release>,
    #[serde(rename = "friends_preview", alias = "friendsPreview")]
    #[serde(default, deserialize_with = "de_default")]
    pub friends_preview: Vec<ProfileBrief>,
}

/// Значок (бейдж) профиля.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Badge {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de_default")]
    pub description: String,
    #[serde(default, deserialize_with = "de_default")]
    pub rarity: String,
    #[serde(rename = "image_url", alias = "imageUrl")]
    #[serde(default, deserialize_with = "de_default")]
    pub image_url: String,
    #[serde(rename = "image_small_url", alias = "imageSmallUrl")]
    pub image_small_url: Option<String>,
    #[serde(rename = "image_preview_url", alias = "imagePreviewUrl")]
    pub image_preview_url: Option<String>,
}

impl Badge {
    /// Возвращает URL растровой иконки значка (пропуская `.json` Lottie-анимации).
    #[must_use]
    pub fn icon_url(&self) -> Option<&str> {
        let candidates = [
            self.image_small_url.as_deref(),
            self.image_preview_url.as_deref(),
            Some(self.image_url.as_str()),
        ];
        candidates
            .into_iter()
            .flatten()
            .find(|url| !url.is_empty() && !url.ends_with(".json"))
    }
}

/// Элемент предпочтений профиля (жанр / аудитория / тематика + процент).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProfilePreference {
    #[serde(default, deserialize_with = "de_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de_default")]
    pub percentage: f64,
}

/// Точка графика «Динамика просмотра серий» за один день.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct WatchDynamic {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub day: i32,
    #[serde(default, deserialize_with = "de_default")]
    pub count: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub timestamp: i64,
}

/// Краткий профиль друга.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProfileBrief {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub login: String,
    pub avatar: Option<String>,
}

/// Статус релиза (объект `status` в ответе API; `status_id` при этом часто 0).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ReleaseStatus {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub name: String,
}

/// Релиз аниме (подмножество полей, нужное UI и каталогу).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Release {
    #[serde(default)]
    pub id: i64,
    #[serde(rename = "title_ru", alias = "titleRu")]
    #[serde(default, deserialize_with = "de_default")]
    pub title_ru: String,
    #[serde(rename = "title_original", alias = "titleOriginal")]
    #[serde(default, deserialize_with = "de_default")]
    pub title_original: String,
    #[serde(rename = "title_alt", alias = "titleAlt")]
    pub title_alt: Option<String>,
    #[serde(default, deserialize_with = "de_default")]
    pub image: String,
    #[serde(rename = "status_id", alias = "statusId")]
    #[serde(default, deserialize_with = "de_default")]
    pub status_id: i64,
    pub status: Option<ReleaseStatus>,
    #[serde(default, deserialize_with = "de_default")]
    pub grade: f64,
    #[serde(default, deserialize_with = "de_default")]
    pub rating: i32,
    #[serde(rename = "vote_count", alias = "voteCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub vote_count: i32,
    #[serde(rename = "episodes_released", alias = "episodesReleased")]
    pub episodes_released: Option<i32>,
    #[serde(rename = "episodes_total", alias = "episodesTotal")]
    pub episodes_total: Option<i32>,
    #[serde(default, deserialize_with = "de_default")]
    pub studio: String,
    #[serde(default, deserialize_with = "de_default")]
    pub year: String,
    #[serde(default, deserialize_with = "de_default")]
    pub description: String,
    #[serde(default, deserialize_with = "de_default")]
    pub genres: String,
    #[serde(rename = "is_favorite", alias = "isFavorite")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_favorite: bool,
    #[serde(rename = "profile_list_status", alias = "profileListStatus")]
    pub profile_list_status: Option<i32>,
    #[serde(rename = "watching_count", alias = "watchingCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub watching_count: i32,
    #[serde(rename = "completed_count", alias = "completedCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub completed_count: i32,
    #[serde(rename = "your_vote", alias = "yourVote")]
    #[serde(default, deserialize_with = "de_default")]
    pub your_vote: i32,
    #[serde(rename = "last_view_timestamp", alias = "lastViewTimestamp")]
    #[serde(default, deserialize_with = "de_default")]
    pub last_view_timestamp: i64,
    #[serde(rename = "last_view_episode", alias = "lastViewEpisode")]
    pub last_view_episode: Option<Box<Episode>>,
}

/// Эпизод релиза. Часть полей camelCase, часть snake_case — как отдаёт сервер.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Episode {
    #[serde(rename = "@id", alias = "id", default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de_default")]
    pub url: String,
    #[serde(default, deserialize_with = "de_default")]
    pub quality: i32,
    #[serde(default, deserialize_with = "de_default")]
    pub position: i32,
    #[serde(rename = "is_watched", alias = "isWatched")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_watched: bool,
    #[serde(rename = "is_filler", alias = "isFiller")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_filler: bool,
    #[serde(default, deserialize_with = "de_default")]
    pub iframe: bool,
    #[serde(rename = "playbackPosition", alias = "playback_position")]
    #[serde(default, deserialize_with = "de_default")]
    pub playback_position: i64,
    #[serde(rename = "releaseId", alias = "release_id")]
    #[serde(default, deserialize_with = "de_default")]
    pub release_id: i64,
    #[serde(rename = "sourceId", alias = "source_id")]
    #[serde(default, deserialize_with = "de_default")]
    pub source_id: i64,
    #[serde(rename = "addedDate", alias = "added_date")]
    #[serde(default, deserialize_with = "de_default")]
    pub added_date: i64,
    pub release: Option<EntityRef<Release>>,
    pub source: Option<EntityRef<Source>>,
}

/// Источник (хостинг) внутри типа озвучки.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Source {
    #[serde(default)]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de_default")]
    pub quality: i32,
    #[serde(rename = "episodes_count", alias = "episodesCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub episodes_count: i64,
    #[serde(rename = "type")]
    pub source_type: Option<EntityRef<Type>>,
}

/// Ссылка на сущность: сервер присылает то вложенный объект, то его числовой id.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum EntityRef<T> {
    Id(i64),
    Full(T),
}

/// Тип озвучки/перевода.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Type {
    #[serde(default)]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub name: String,
    pub workers: Option<String>,
    pub icon: Option<String>,
    #[serde(default, deserialize_with = "de_default")]
    pub quality: i32,
    #[serde(rename = "is_sub", alias = "isSub")]
    #[serde(default, deserialize_with = "de_default")]
    pub is_sub: bool,
    #[serde(default, deserialize_with = "de_default")]
    pub pinned: bool,
    #[serde(rename = "episodes_count", alias = "episodesCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub episodes_count: i64,
    #[serde(rename = "view_count", alias = "viewCount")]
    #[serde(default, deserialize_with = "de_default")]
    pub view_count: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_uses_mixed_key_style() {
        let p: Profile = serde_json::from_str(
            r#"{"id":7,"login":"user","avatar":"a.png","privilege_level":2,"rating_score":10,"is_banned":false,"is_perm_banned":true,"is_sponsor":false}"#,
        )
        .unwrap();
        assert_eq!(p.login, "user");
        assert_eq!(p.privilege_level, 2);
        assert!((p.rating_score - 10.0).abs() < f64::EPSILON);
        assert!(p.is_perm_banned);
    }

    /// Фрагмент реального ответа `GET release/1`.
    #[test]
    fn release_matches_live_payload() {
        let r: Release = serde_json::from_str(
            r#"{"@id":1,"id":1,"title_ru":"Милый дом Чи","title_original":"Chi's Sweet Home","title_alt":null,"image":"https://s.anixmirai.com/p.jpg","status_id":0,"status":{"id":1,"name":"Вышел"},"grade":4.662219101,"rating":13278,"vote_count":2848,"episodes_total":104,"year":"2008","description":"Котёнок","genres":"повседневность","is_favorite":false,"profile_list_status":null,"watching_count":0,"completed_count":0}"#,
        )
        .unwrap();
        assert_eq!(r.id, 1);
        assert_eq!(r.title_ru, "Милый дом Чи");
        assert_eq!(r.title_alt, None);
        assert_eq!(r.profile_list_status, None);
        assert_eq!(r.episodes_total, Some(104));
        assert_eq!(r.vote_count, 2848);
        assert_eq!(r.status.unwrap().name, "Вышел");
    }

    /// Фрагмент реального ответа `GET episode/2/1/1`.
    #[test]
    fn episode_matches_live_payload() {
        let e: Episode = serde_json::from_str(
            r#"{"@id":1,"releaseId":2,"sourceId":1,"position":1,"release":null,"source":null,"name":"1 серия","url":"https://x/1","iframe":false,"addedDate":0,"quality":0,"is_filler":false,"is_watched":false}"#,
        )
        .unwrap();
        assert_eq!(e.id, 1);
        assert_eq!(e.release_id, 2);
        assert_eq!(e.source_id, 1);
        assert!(!e.is_watched);
    }

    /// Фрагмент реального ответа `GET type/all`: null-поля и snake_case.
    #[test]
    fn type_matches_live_payload() {
        let t: Type = serde_json::from_str(
            r#"{"@id":1,"id":1,"name":"AniLibria","icon":null,"workers":null,"is_sub":false,"channel_id":2,"episodes_count":12,"view_count":100,"pinned":false,"quality":1080}"#,
        )
        .unwrap();
        assert_eq!(t.id, 1);
        assert_eq!(t.icon, None);
        assert_eq!(t.workers, None);
        assert_eq!(t.episodes_count, 12);
    }

    /// `type` у источника бывает объектом и числом.
    #[test]
    fn source_type_accepts_object_and_number() {
        let object: Source =
            serde_json::from_str(r#"{"@id":1,"name":"S","type":{"@id":2,"name":"Sub"}}"#).unwrap();
        assert!(matches!(object.source_type, Some(EntityRef::Full(_))));

        let number: Source = serde_json::from_str(r#"{"@id":1,"name":"S","type":2}"#).unwrap();
        assert!(matches!(number.source_type, Some(EntityRef::Id(2))));
    }

    #[test]
    fn null_fields_fall_back_to_defaults() {
        let r: Release = serde_json::from_str(
            r#"{"id":1,"title_ru":null,"year":null,"image":null,"vote_count":null,"grade":null,"genres":null}"#,
        )
        .unwrap();
        assert_eq!(r.id, 1);
        assert!(r.title_ru.is_empty());
        assert_eq!(r.vote_count, 0);
        let e: Episode = serde_json::from_str(r#"{"@id":2,"name":null,"quality":null}"#).unwrap();
        assert_eq!(e.id, 2);
        assert!(e.name.is_empty());
    }

    #[test]
    fn missing_fields_get_defaults() {
        let e: Episode = serde_json::from_str("{}").unwrap();
        assert_eq!(e.id, 0);
        assert!(e.url.is_empty());
    }

    #[test]
    fn profile_extended_fields_and_badge_icon_url() {
        let p: Profile = serde_json::from_str(
            r#"{
                "id": 42,
                "login": "Nezerkill",
                "status": "I use arch btw",
                "tg_page": "nezerkill",
                "preferred_genres": [{"name": "драма", "percentage": 10.0}],
                "preferred_audiences": null,
                "watch_dynamics": [{"id": 1, "day": 10, "count": 2, "timestamp": 1733788800}],
                "badge": {
                    "id": 23,
                    "name": "Тыковка",
                    "image_url": "https://s3.anixmirai.com/badges/a.json",
                    "image_preview_url": "https://s3.anixmirai.com/badges/a.png"
                }
            }"#,
        )
        .unwrap();
        assert_eq!(p.tg_page, "nezerkill");
        assert_eq!(p.preferred_genres.len(), 1);
        assert!(p.preferred_audiences.is_empty());
        assert_eq!(p.watch_dynamics[0].count, 2);
        assert_eq!(
            p.badge.as_ref().and_then(Badge::icon_url),
            Some("https://s3.anixmirai.com/badges/a.png")
        );
    }
}
