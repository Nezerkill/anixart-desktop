use std::time::Duration;

use serde::{de::DeserializeOwned, Serialize};
use url::Url;

use crate::error::ApiError;

/// Базовый адрес API по умолчанию (совпадает с мобильным клиентом).
pub const DEFAULT_BASE_URL: &str = "https://api-s.anixsekai.com/";
/// Версия приложения, к которому притворяется клиент (совместимость с API).
pub const APP_VERSION: &str = "10.5";
/// versionCode того же клиента.
pub const APP_VERSION_CODE: u32 = 26101718;

/// HTTP-клиент API AnixArt.
///
/// Хранит базовый URL, необязательный токен и общий `reqwest::Client`.
#[derive(Clone)]
pub struct ApiClient {
    http: reqwest::Client,
    base_url: Url,
    token: Option<String>,
}

impl std::fmt::Debug for ApiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiClient")
            .field("base_url", &self.base_url.as_str())
            .field("has_token", &self.token.is_some())
            .finish()
    }
}

impl ApiClient {
    /// Создаёт клиент. URL нормализуется до завершающего `/`.
    pub fn new(base_url: &str) -> Result<Self, ApiError> {
        let mut base = Url::parse(base_url)?;
        if !base.path().ends_with('/') {
            let path = format!("{}/", base.path());
            base.set_path(&path);
        }
        let expected_scheme = base.scheme().to_owned();
        let expected_host = base.host_str().map(str::to_owned);
        let expected_port = base.port_or_known_default();
        let redirect_policy = reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("too many redirects");
            }
            let target = attempt.url();
            let same_origin = target.scheme() == expected_scheme
                && target.host_str() == expected_host.as_deref()
                && target.port_or_known_default() == expected_port;
            if same_origin {
                attempt.follow()
            } else {
                attempt.stop()
            }
        });
        let http = reqwest::Client::builder()
            .user_agent(user_agent())
            .redirect(redirect_policy)
            .connect_timeout(Duration::from_secs(10))
            // Мобильный клиент использует 10 с; для десктопа даём запас:
            // сервер тратит секунды на проверку OAuth-токенов.
            .read_timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self {
            http,
            base_url: base,
            token: None,
        })
    }

    /// Клиент с адресом по умолчанию.
    pub fn with_default_base() -> Result<Self, ApiError> {
        Self::new(DEFAULT_BASE_URL)
    }

    /// Возвращает клиент с сохранённым токеном.
    #[must_use]
    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }

    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    fn url(&self, path: &str) -> Result<Url, ApiError> {
        Ok(self.base_url.join(path.trim_start_matches('/'))?)
    }

    async fn send<T: DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<T, ApiError> {
        // without_url: в тексте ошибки не должно быть URL с токеном в query.
        let response = request
            .send()
            .await
            .map_err(|error| ApiError::Http(error.without_url()))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| ApiError::Http(error.without_url()))?;
        if !status.is_success() {
            return Err(ApiError::Status {
                status: status.as_u16(),
                body,
            });
        }
        // Доменный код лежит в JSON-поле `code`: 0 — успех, иначе ошибка
        // (1 общая, 402 бан, 403 перманентный бан, 401 нет авторизации и т.д.).
        let value: serde_json::Value = serde_json::from_str(&body)?;
        if let Some(code) = value.get("code") {
            match code.as_i64() {
                Some(code) if code == i64::from(crate::models::Response::SUCCESSFUL) => {}
                Some(code) => {
                    return Err(ApiError::Api {
                        code: i32::try_from(code).unwrap_or(i32::MAX),
                        body: value,
                    })
                }
                None => return Err(ApiError::InvalidCode(code.clone())),
            }
        }
        Ok(serde_json::from_value(value)?)
    }

    /// `GET` без авторизации.
    pub async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        let url = self.url(path)?;
        self.send(self.http.get(url).query(query)).await
    }

    /// `GET` с токеном в query-параметре `token`.
    pub async fn get_authed<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        let token = self.token.as_deref().ok_or(ApiError::Unauthorized)?;
        let mut query = query.to_vec();
        query.push(("token", token));
        self.get(path, &query).await
    }

    /// `GET` с токеном, если он есть, иначе анонимно.
    pub async fn get_optional_authed<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        if self.token.is_some() {
            self.get_authed(path, query).await
        } else {
            self.get(path, query).await
        }
    }

    /// `GET` с токеном и дополнительными заголовками.
    pub async fn get_authed_headers<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
        headers: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        let token = self.token.as_deref().ok_or(ApiError::Unauthorized)?;
        let mut query = query.to_vec();
        query.push(("token", token));
        let url = self.url(path)?;
        let mut request = self.http.get(url).query(&query);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        self.send(request).await
    }

    /// `POST` JSON с токеном и дополнительными заголовками.
    pub async fn post_json_authed_headers<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
        headers: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        let token = self.token.as_deref().ok_or(ApiError::Unauthorized)?;
        let url = self.url(path)?;
        let mut request = self.http.post(url).query(&[("token", token)]).json(body);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        self.send(request).await
    }

    /// `POST` form-urlencoded без авторизации.
    pub async fn post_form<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        let url = self.url(path)?;
        self.send(self.http.post(url).form(body)).await
    }

    /// `POST` form-urlencoded с дополнительными заголовками.
    pub async fn post_form_headers<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
        headers: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        let url = self.url(path)?;
        let mut request = self.http.post(url).form(body);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        self.send(request).await
    }

    /// `POST` form-urlencoded с токеном в query.
    pub async fn post_form_authed<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        let token = self.token.as_deref().ok_or(ApiError::Unauthorized)?;
        let url = self.url(path)?;
        self.send(self.http.post(url).query(&[("token", token)]).form(body))
            .await
    }

    /// `POST` multipart с токеном в query.
    pub async fn post_multipart_authed<T: DeserializeOwned>(
        &self,
        path: &str,
        form: reqwest::multipart::Form,
    ) -> Result<T, ApiError> {
        let token = self.token.as_deref().ok_or(ApiError::Unauthorized)?;
        let url = self.url(path)?;
        self.send(
            self.http
                .post(url)
                .query(&[("token", token)])
                .multipart(form),
        )
        .await
    }

    /// `POST` без тела с токеном в query (например, отметки просмотра).
    pub async fn post_authed<T: DeserializeOwned>(&self, path: &str) -> Result<T, ApiError> {
        let token = self.token.as_deref().ok_or(ApiError::Unauthorized)?;
        let url = self.url(path)?;
        self.send(self.http.post(url).query(&[("token", token)]))
            .await
    }

    /// `POST` без тела с query-параметрами и необязательным токеном (например, ответы на комментарии).
    pub async fn post_optional_authed_query<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        let url = self.url(path)?;
        let mut params = query.to_vec();
        if let Some(token) = self.token.as_deref() {
            params.push(("token", token));
        }
        self.send(self.http.post(url).query(&params)).await
    }

    /// `POST` JSON без авторизации.
    pub async fn post_json<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        let url = self.url(path)?;
        self.send(self.http.post(url).json(body)).await
    }

    /// `POST` JSON с токеном в query.
    pub async fn post_json_authed<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        let token = self.token.as_deref().ok_or(ApiError::Unauthorized)?;
        let url = self.url(path)?;
        self.send(self.http.post(url).query(&[("token", token)]).json(body))
            .await
    }
}

/// `User-Agent` в формате мобильного клиента (платформа заменена на Linux).
#[must_use]
pub fn user_agent() -> String {
    format!("AnixartApp/{APP_VERSION}-{APP_VERSION_CODE} (Linux desktop; Rust; ru)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_url_gets_trailing_slash() {
        let client = ApiClient::new("https://api-s.anixsekai.com").unwrap();
        assert_eq!(client.base_url().as_str(), "https://api-s.anixsekai.com/");
    }

    #[test]
    fn invalid_base_url_is_error() {
        assert!(ApiClient::new("not a url").is_err());
    }

    #[test]
    fn token_is_stored() {
        let client = ApiClient::new(DEFAULT_BASE_URL).unwrap().with_token("abc");
        assert_eq!(client.token(), Some("abc"));
    }

    #[test]
    fn user_agent_follows_mobile_format() {
        let ua = user_agent();
        assert!(ua.starts_with("AnixartApp/10.5-26101718 ("));
    }
}
