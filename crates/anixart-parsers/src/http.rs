use reqwest::header::HeaderMap;
use reqwest::Client;

use crate::ParserError;

/// Браузерный `User-Agent`, которым мобильный клиент ходит на страницы хостингов.
pub const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/86.0.4240.198 Safari/537.36";

/// HTTP-помощник парсеров: браузерный клиент с таймаутами.
#[derive(Debug, Clone)]
pub struct Http {
    client: Client,
    no_redirect: Client,
}

fn safe_url_label(url: &str) -> &str {
    url.split('?').next().unwrap_or(url)
}

impl Http {
    pub fn new() -> Result<Self, ParserError> {
        let client = Client::builder()
            .user_agent(BROWSER_USER_AGENT)
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|error| ParserError::Http(error.without_url().to_string()))?;
        let no_redirect = Client::builder()
            .user_agent(BROWSER_USER_AGENT)
            .timeout(std::time::Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| ParserError::Http(error.without_url().to_string()))?;
        Ok(Self {
            client,
            no_redirect,
        })
    }

    pub async fn get_text(&self, url: &str) -> Result<String, ParserError> {
        self.get_text_with(url, &[]).await
    }

    pub async fn get_text_with(
        &self,
        url: &str,
        headers: &[(&str, &str)],
    ) -> Result<String, ParserError> {
        let mut request = self.client.get(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = request
            .send()
            .await
            .map_err(|error| ParserError::Http(error.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(ParserError::Http(format!(
                "HTTP {} для {}",
                response.status(),
                safe_url_label(url)
            )));
        }
        response
            .text()
            .await
            .map_err(|error| ParserError::Http(error.without_url().to_string()))
    }

    /// GET с сохранением `Set-Cookie` из ответа.
    pub async fn get_text_and_cookie(
        &self,
        url: &str,
    ) -> Result<(String, Option<String>), ParserError> {
        let response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|error| ParserError::Http(error.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(ParserError::Http(format!(
                "HTTP {} для {}",
                response.status(),
                safe_url_label(url)
            )));
        }
        let cookie = cookie_from_headers(response.headers());
        let text = response
            .text()
            .await
            .map_err(|error| ParserError::Http(error.without_url().to_string()))?;
        Ok((text, cookie))
    }

    pub async fn get_json(&self, url: &str) -> Result<serde_json::Value, ParserError> {
        let text = self.get_text(url).await?;
        serde_json::from_str(&text).map_err(|_| ParserError::Extract("ожидался JSON"))
    }

    /// HEAD-запрос без follow-redirects: возвращает заголовок `Location`.
    pub async fn head_location(
        &self,
        url: &str,
        headers: &[(&str, &str)],
    ) -> Result<Option<String>, ParserError> {
        let mut request = self.no_redirect.head(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = request
            .send()
            .await
            .map_err(|error| ParserError::Http(error.without_url().to_string()))?;
        let status = response.status();
        if status.is_client_error() || status.is_server_error() {
            return Err(ParserError::Http(format!(
                "HTTP {status} для {}",
                safe_url_label(url)
            )));
        }
        Ok(response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned))
    }
}

fn cookie_from_headers(headers: &HeaderMap) -> Option<String> {
    let cookies: Vec<String> = headers
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| value.split(';').next())
        .map(str::to_owned)
        .collect();
    (!cookies.is_empty()).then(|| cookies.join("; "))
}
