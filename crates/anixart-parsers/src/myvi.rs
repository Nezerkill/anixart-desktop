use regex::Regex;

use crate::http::Http;
use crate::{normalize_url, ParsedVideo, ParserError, Stream};

/// URL из `CreatePlayer("v=...&...")`.
#[must_use]
pub fn extract_url(html: &str) -> Option<String> {
    let regex =
        Regex::new(r#"CreatePlayer\("v=(.*?)(?:\\u0026|&|")"#).expect("валидная регулярка");
    let raw = regex.captures(html)?[1].to_owned();
    let decoded = percent_encoding::percent_decode_str(&raw)
        .decode_utf8_lossy()
        .into_owned();
    let trimmed = decoded.trim();
    (!trimmed.is_empty()).then(|| normalize_url(trimmed))
}

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let html = http.get_text(url).await?;
    let stream = extract_url(&html).ok_or(ParserError::Extract("myvi: v= не найден"))?;
    Ok(ParsedVideo {
        streams: vec![Stream {
            quality: "Default".to_owned(),
            url: stream,
        }],
        cookie: None,
        referer: Some(url.to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_and_decodes() {
        let html = r#"CreatePlayer("v=https%3A%2F%2Fcdn%2F1.mp4\u0026autoplay=1")"#;
        assert_eq!(extract_url(html).as_deref(), Some("https://cdn/1.mp4"));
    }

    #[test]
    fn missing_player() {
        assert_eq!(extract_url("<html></html>"), None);
    }
}
