use regex::Regex;
use url::Url;

use crate::http::Http;
use crate::{normalize_url, ParsedVideo, ParserError, Stream};

/// Путь к видео из HTML-страницы Sibnet (`src: "..."`).
#[must_use]
pub fn extract_path(html: &str) -> Option<String> {
    let regex = Regex::new(r#"src: "(.*?)""#).expect("валидная регулярка");
    regex.captures(html).map(|captures| captures[1].to_owned())
}

fn resolve_location(base: &str, location: &str) -> Result<String, ParserError> {
    let loc = location.trim();
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return Ok(loc.to_owned());
    }
    if loc.starts_with("//") {
        return Ok(normalize_url(loc));
    }
    let base_url = Url::parse(base).map_err(|_| ParserError::Extract("sibnet: невалидный URL"))?;
    base_url
        .join(loc)
        .map(|u| u.to_string())
        .map_err(|_| ParserError::Extract("sibnet: невалидный Location"))
}

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let page_url = url;
    let html = http.get_text(url).await?;
    let path = extract_path(&html).ok_or(ParserError::Extract("sibnet: src не найден"))?;
    let full = resolve_location("https://video.sibnet.ru/", &path)?;
    let first = http
        .head_location(&full, &[("Referer", url)])
        .await?
        .ok_or(ParserError::Extract("sibnet: нет первого редиректа"))?;
    let second_request = resolve_location(&full, &first)?;
    let second = http.head_location(&second_request, &[]).await?;
    let video_url = match second {
        Some(location) => resolve_location(&second_request, &location)?.replace(":443", ""),
        None => second_request,
    };
    Ok(ParsedVideo {
        streams: vec![Stream {
            quality: "Default".to_owned(),
            url: video_url,
        }],
        cookie: None,
        referer: Some(page_url.to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_src_path() {
        let html = r#"<script>player.src({ src: "/v/12345.mp4", type: "video/mp4" });</script>"#;
        assert_eq!(extract_path(html).as_deref(), Some("/v/12345.mp4"));
    }

    #[test]
    fn missing_src() {
        assert_eq!(extract_path("<html></html>"), None);
    }
}
