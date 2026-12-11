use serde::Deserialize;

fn de_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// Общий конверт ответа AnixArt API: поле `code` (0 успех, 1 ошибка, 402 бан, 403 перманентный бан).
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
pub struct Response {
    #[serde(default)]
    #[serde(deserialize_with = "de_default")]
    pub code: i32,
}

impl Response {
    pub const SUCCESSFUL: i32 = 0;
    pub const FAILED: i32 = 1;
    pub const BANNED: i32 = 402;
    pub const PERM_BANNED: i32 = 403;

    #[must_use]
    pub fn is_success(&self) -> bool {
        self.code == Self::SUCCESSFUL
    }

    #[must_use]
    pub fn is_failed(&self) -> bool {
        self.code == Self::FAILED
    }

    #[must_use]
    pub fn is_perm_banned(&self) -> bool {
        self.code == Self::PERM_BANNED
    }
}

/// Постраничный ответ: конверт плюс `content` и счётчики пагинации.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct PageableResponse<T> {
    #[serde(default)]
    #[serde(deserialize_with = "de_default")]
    pub code: i32,
    #[serde(default)]
    pub content: Vec<T>,
    #[serde(default)]
    #[serde(deserialize_with = "de_default")]
    pub total_count: i64,
    #[serde(default)]
    #[serde(deserialize_with = "de_default")]
    pub total_page_count: i32,
    #[serde(default)]
    #[serde(deserialize_with = "de_default")]
    pub current_page: i32,
}

impl<T> PageableResponse<T> {
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.code == Response::SUCCESSFUL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pageable_deserializes() {
        let r: PageableResponse<i32> = serde_json::from_str(
            r#"{"code":0,"content":[1,2],"total_count":2,"total_page_count":1,"current_page":0}"#,
        )
        .unwrap();
        assert_eq!(r.content, vec![1, 2]);
        assert_eq!(r.total_count, 2);
        assert!(r.is_success());
    }

    #[test]
    fn pageable_has_defaults() {
        let r: PageableResponse<i32> = serde_json::from_str("{}").unwrap();
        assert!(r.content.is_empty());
        assert_eq!(r.code, 0);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let r: Response =
            serde_json::from_str(r#"{"code":403,"message":"banned","extra":[1]}"#).unwrap();
        assert!(r.is_perm_banned());
    }

    #[test]
    fn code_semantics() {
        assert!(Response { code: 0 }.is_success());
        assert!(Response { code: 1 }.is_failed());
        assert!(Response { code: 403 }.is_perm_banned());
    }
}
