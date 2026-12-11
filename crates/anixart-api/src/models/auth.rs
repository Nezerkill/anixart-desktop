use serde::{Deserialize, Serialize};

use super::domain::{Profile, ProfileToken};

/// Метаданные кода подтверждения (общие для многих auth-ответов).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct CodeInputResponse {
    #[serde(default, rename = "code_length")]
    pub code_length: Option<i32>,
    #[serde(default, rename = "code_time_left")]
    pub code_time_left: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SignInResponse {
    #[serde(default)]
    pub code: i32,
    #[serde(default)]
    pub profile: Option<Profile>,
    #[serde(default, rename = "profileToken")]
    pub profile_token: Option<ProfileToken>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CheckLoginResponse {
    #[serde(default)]
    pub code: i32,
    #[serde(default)]
    pub available: bool,
    #[serde(default, rename = "suggested_logins")]
    pub suggested_logins: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SignUpResponse {
    #[serde(default)]
    pub code: i32,
    #[serde(default)]
    pub hash: Option<String>,
    #[serde(default, rename = "code_length")]
    pub code_length: Option<i32>,
    #[serde(default, rename = "code_time_left")]
    pub code_time_left: Option<i64>,
    #[serde(default, rename = "codeTimestampExpires")]
    pub code_timestamp_expires: Option<i64>,
    #[serde(default, rename = "suggested_logins")]
    pub suggested_logins: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct VerifyResponse {
    #[serde(default)]
    pub code: i32,
    #[serde(default)]
    pub profile: Option<Profile>,
    #[serde(default, rename = "profileToken")]
    pub profile_token: Option<ProfileToken>,
    #[serde(default, rename = "suggested_logins")]
    pub suggested_logins: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ResendResponse {
    #[serde(default)]
    pub code: i32,
    #[serde(default, rename = "code_length")]
    pub code_length: Option<i32>,
    #[serde(default, rename = "code_time_left")]
    pub code_time_left: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RestoreResponse {
    #[serde(default)]
    pub code: i32,
    #[serde(default)]
    pub hash: Option<String>,
    #[serde(default, rename = "code_length")]
    pub code_length: Option<i32>,
    #[serde(default, rename = "code_time_left")]
    pub code_time_left: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RestoreVerifyResponse {
    #[serde(default)]
    pub code: i32,
    #[serde(default, rename = "attempts_left")]
    pub attempts_left: Option<i32>,
    #[serde(default)]
    pub profile: Option<Profile>,
    #[serde(default, rename = "profileToken")]
    pub profile_token: Option<ProfileToken>,
}

#[derive(Debug, Serialize)]
pub struct SignInForm<'a> {
    pub login: &'a str,
    pub password: &'a str,
}

#[derive(Debug, Serialize)]
pub struct CheckLoginForm<'a> {
    pub login: &'a str,
}

#[derive(Debug, Serialize)]
pub struct SignUpForm<'a> {
    pub login: &'a str,
    pub email: &'a str,
    pub password: &'a str,
}

/// Форма подтверждения кода. Поля провайдеров сериализуются camelCase, как на сервере.
#[derive(Debug, Serialize)]
pub struct GoogleSignInForm<'a> {
    #[serde(rename = "googleIdToken")]
    pub google_id_token: &'a str,
}

#[derive(Debug, Serialize)]
pub struct GoogleSignUpForm<'a> {
    pub login: &'a str,
    pub email: &'a str,
    #[serde(rename = "googleIdToken")]
    pub google_id_token: &'a str,
}

/// Ответ `auth/google`: либо готовый профиль с токеном, либо данные для регистрации.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct GoogleResponse {
    #[serde(default)]
    pub code: i32,
    #[serde(default)]
    pub hash: Option<String>,
    #[serde(default, rename = "code_length")]
    pub code_length: Option<i32>,
    #[serde(default, rename = "code_time_left")]
    pub code_time_left: Option<i64>,
    #[serde(default, rename = "codeTimestampExpires")]
    pub code_timestamp_expires: Option<i64>,
    #[serde(default)]
    pub profile: Option<Profile>,
    #[serde(default, rename = "profileToken")]
    pub profile_token: Option<ProfileToken>,
    #[serde(default, rename = "suggested_logins")]
    pub suggested_logins: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct VerifyForm {
    pub login: String,
    pub email: String,
    pub password: String,
    #[serde(rename = "vkAccessToken")]
    pub vk_access_token: String,
    #[serde(rename = "googleIdToken")]
    pub google_id_token: String,
    #[serde(rename = "telegramIdToken")]
    pub telegram_id_token: String,
    #[serde(rename = "yandexAccessToken")]
    pub yandex_access_token: String,
    pub hash: String,
    pub code: String,
}

/// Повторная отправка кода (те же поля, что verify, без кода).
#[derive(Debug, Default, Serialize)]
pub struct ResendForm {
    pub login: String,
    pub email: String,
    pub password: String,
    #[serde(rename = "vkAccessToken")]
    pub vk_access_token: String,
    #[serde(rename = "googleIdToken")]
    pub google_id_token: String,
    #[serde(rename = "telegramIdToken")]
    pub telegram_id_token: String,
    #[serde(rename = "yandexAccessToken")]
    pub yandex_access_token: String,
    pub hash: String,
}

#[derive(Debug, Serialize)]
pub struct RestoreForm<'a> {
    pub data: &'a str,
}

#[derive(Debug, Serialize)]
pub struct RestoreVerifyForm<'a> {
    pub data: &'a str,
    pub password: &'a str,
    pub hash: &'a str,
    pub code: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_token_key_is_camel_case() {
        let r: SignInResponse =
            serde_json::from_str(r#"{"code":0,"profileToken":{"id":1,"token":"abc"}}"#).unwrap();
        assert_eq!(r.profile_token.unwrap().token, "abc");
    }

    #[test]
    fn code_fields_are_snake_case() {
        let r: CodeInputResponse =
            serde_json::from_str(r#"{"code_length":5,"code_time_left":60}"#).unwrap();
        assert_eq!(r.code_length, Some(5));
        assert_eq!(r.code_time_left, Some(60));
    }

    #[test]
    fn suggested_logins_are_snake_case() {
        let r: CheckLoginResponse =
            serde_json::from_str(r#"{"code":0,"available":false,"suggested_logins":["a1","b2"]}"#)
                .unwrap();
        assert_eq!(r.suggested_logins, vec!["a1", "b2"]);
    }

    #[test]
    fn google_response_parses_token() {
        let response: GoogleResponse = serde_json::from_str(
            r#"{"code":0,"profileToken":{"id":1,"token":"g-token"},"profile":{"id":1,"login":"user"}}"#,
        )
        .unwrap();
        assert_eq!(response.profile_token.unwrap().token, "g-token");
        assert_eq!(response.profile.unwrap().login, "user");
    }

    #[test]
    fn verify_form_uses_camel_case_provider_fields() {
        let form = VerifyForm {
            vk_access_token: "vk".into(),
            google_id_token: "g".into(),
            telegram_id_token: "tg".into(),
            yandex_access_token: "ya".into(),
            ..VerifyForm::default()
        };
        let encoded = serde_urlencoded::to_string(&form).unwrap();
        assert!(encoded.contains("vkAccessToken=vk"));
        assert!(encoded.contains("googleIdToken=g"));
        assert!(encoded.contains("telegramIdToken=tg"));
        assert!(encoded.contains("yandexAccessToken=ya"));
    }
}
