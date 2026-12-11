//! OAuth 2.0 для входа через Google на десктопе: loopback-редирект + PKCE.
//!
//! Нужен OAuth-клиент типа «Desktop app» (или свой с зарегистрированным
//! `http://127.0.0.1:<port>`). Идентификатор задаётся через
//! `ANIXART_GOOGLE_CLIENT_ID` (и, при необходимости, `ANIXART_GOOGLE_CLIENT_SECRET`).

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: Option<String>,
}

/// Конфигурация из переменных окружения, если она задана.
#[must_use]
pub fn config_from_env() -> Option<GoogleConfig> {
    let client_id = std::env::var("ANIXART_GOOGLE_CLIENT_ID")
        .ok()
        .filter(|value| !value.is_empty())?;
    let client_secret = std::env::var("ANIXART_GOOGLE_CLIENT_SECRET")
        .ok()
        .filter(|value| !value.is_empty());
    Some(GoogleConfig {
        client_id,
        client_secret,
    })
}

/// Случайная base64url-строка.
#[must_use]
pub fn random_string(length: usize) -> String {
    let mut bytes = vec![0u8; length];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Пара PKCE: (code_verifier, code_challenge).
#[must_use]
pub fn pkce_pair() -> (String, String) {
    let verifier = random_string(32);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

/// URL согласия Google.
#[must_use]
pub fn auth_url(config: &GoogleConfig, redirect_uri: &str, challenge: &str, state: &str) -> String {
    let mut url =
        url::Url::parse("https://accounts.google.com/o/oauth2/v2/auth").expect("валидный URL");
    url.query_pairs_mut()
        .append_pair("client_id", &config.client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", "openid email profile")
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        .append_pair("prompt", "select_account");
    url.to_string()
}

/// Разобранный callback от Google.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Callback {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

/// Разбирает первую строку HTTP-запроса (`GET /?code=...&state=... HTTP/1.1`).
#[must_use]
pub fn parse_callback(request_line: &str) -> Option<Callback> {
    let target = request_line.split_whitespace().nth(1)?;
    let url = url::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    let mut callback = Callback::default();
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "code" => callback.code = Some(value.into_owned()),
            "state" => callback.state = Some(value.into_owned()),
            "error" => callback.error = Some(value.into_owned()),
            _ => {}
        }
    }
    Some(callback)
}

/// Ждёт один callback на loopback-сокете и возвращает `code`.
pub fn accept_callback(listener: TcpListener, expected_state: &str) -> Result<String, String> {
    let (mut stream, _) = listener.accept().map_err(|error| error.to_string())?;
    let line = {
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        line
    };
    let callback = parse_callback(&line).ok_or("некорректный ответ OAuth")?;

    let body = "<html><head><meta charset=\"utf-8\"><title>AnixArt</title></head><body style=\"font-family:sans-serif;text-align:center;padding-top:3em\"><h2>AnixArt</h2><p>Вход через Google завершён. Вкладку можно закрыть.</p></body></html>";
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(response.as_bytes());

    if let Some(error) = callback.error {
        return Err(format!("Google OAuth: {error}"));
    }
    if callback.state.as_deref() != Some(expected_state) {
        return Err("Google OAuth: state не совпадает".to_owned());
    }
    callback
        .code
        .ok_or_else(|| "Google OAuth: нет code в ответе".to_owned())
}

/// Меняет authorization code на `id_token`.
pub async fn exchange_code(
    http: &reqwest::Client,
    config: &GoogleConfig,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<String, String> {
    let mut form: Vec<(&str, &str)> = vec![
        ("client_id", config.client_id.as_str()),
        ("code", code),
        ("code_verifier", verifier),
        ("grant_type", "authorization_code"),
        ("redirect_uri", redirect_uri),
    ];
    if let Some(secret) = &config.client_secret {
        form.push(("client_secret", secret.as_str()));
    }
    let response = http
        .post("https://oauth2.googleapis.com/token")
        .form(&form)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let text = response.text().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!("Google token: HTTP {status}: {text}"));
    }
    parse_id_token(&text).ok_or_else(|| "в ответе Google нет id_token".to_owned())
}

/// `id_token` из JSON-ответа токен-эндпоинта.
#[must_use]
pub fn parse_id_token(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    value
        .get("id_token")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// Claims из `id_token` (JWT) без проверки подписи — только для диагностики.
#[must_use]
pub fn id_token_claims(id_token: &str) -> Option<serde_json::Value> {
    let payload = id_token.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD
        .decode(payload)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(payload))
        .ok()?;
    serde_json::from_slice(&decoded).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_sha256() {
        let (verifier, challenge) = pkce_pair();
        assert!(!verifier.is_empty());
        assert_eq!(
            challenge,
            URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
        );
    }

    #[test]
    fn auth_url_contains_required_params() {
        let config = GoogleConfig {
            client_id: "cid".to_owned(),
            client_secret: None,
        };
        let url = auth_url(&config, "http://127.0.0.1:1234/", "chal", "st");
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        assert!(url.contains("client_id=cid"));
        assert!(url.contains("code_challenge=chal"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("state=st"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A1234%2F"));
    }

    #[test]
    fn parses_callback() {
        let callback = parse_callback("GET /?code=abc&state=xyz HTTP/1.1").expect("callback");
        assert_eq!(callback.code.as_deref(), Some("abc"));
        assert_eq!(callback.state.as_deref(), Some("xyz"));
        assert!(callback.error.is_none());
    }

    #[test]
    fn parses_error_callback() {
        let callback = parse_callback("GET /?error=access_denied HTTP/1.1").unwrap();
        assert_eq!(callback.error.as_deref(), Some("access_denied"));
    }

    #[test]
    fn decodes_jwt_claims() {
        let payload = URL_SAFE_NO_PAD.encode(r#"{"aud":"cid","email":"a@b.c"}"#);
        let token = format!("header.{payload}.signature");
        let claims = id_token_claims(&token).unwrap();
        assert_eq!(claims["aud"], "cid");
        assert_eq!(claims["email"], "a@b.c");
        assert_eq!(id_token_claims("not-a-jwt"), None);
    }

    #[test]
    fn parses_id_token() {
        assert_eq!(
            parse_id_token(r#"{"id_token":"jwt","access_token":"a"}"#).as_deref(),
            Some("jwt")
        );
        assert_eq!(parse_id_token("{}"), None);
    }
}
