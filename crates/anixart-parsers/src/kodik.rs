use regex::Regex;
use url::Url;

use crate::http::Http;
use crate::{normalize_url, ParsedVideo, ParserError, Stream};

const API_KEY: &str = "56a768d08f43091901c44b54fe970049";

/// URL запроса к API Kodik для ссылки плеера (чистая функция, тестируется без сети).
#[must_use]
pub fn request_url(player_url: &str) -> Option<String> {
    let normalized = normalize_url(player_url);
    let parsed = Url::parse(&normalized).ok()?;
    let d = parsed
        .query_pairs()
        .find_map(|(k, v)| (k == "d" && !v.is_empty()).then(|| v.into_owned()))?;
    let mut base = parsed.clone();
    base.set_query(None);
    base.set_fragment(None);
    let link = base
        .as_str()
        .strip_prefix("https://")
        .or_else(|| base.as_str().strip_prefix("http://"))
        .map(|rest| format!("//{rest}"))
        .unwrap_or_else(|| base.as_str().to_owned());
    let mut api = Url::parse("https://kodikres.com/api/video-links").ok()?;
    api.query_pairs_mut()
        .append_pair("p", API_KEY)
        .append_pair("link", &link)
        .append_pair("d", &d);
    Some(api.to_string())
}

/// Извлекает качества из HTML-ответа API Kodik.
#[must_use]
pub fn extract_streams(html: &str) -> Vec<Stream> {
    let qualities = [
        ("360p", r#""360":\{"[sS]rc":"(.*?)""#),
        ("480p", r#""480":\{"[sS]rc":"(.*?)""#),
        ("720p", r#""720":\{"[sS]rc":"(.*?)""#),
        ("1080p", r#""1080":\{"[sS]rc":"(.*?)""#),
    ];
    let mut streams = Vec::new();
    for (quality, pattern) in qualities {
        let regex = Regex::new(pattern).expect("валидная регулярка");
        if let Some(captures) = regex.captures(html) {
            let raw = captures[1].replace("\\/", "/");
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let url = normalize_url(trimmed);
            // HLS-манифест вместо старого hls-плейлиста.
            let url = url.replace(":hls:hls.m3u8", ":hls:manifest.m3u8");
            streams.push(Stream {
                quality: quality.to_owned(),
                url,
            });
        }
    }
    streams
}

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let request = request_url(url).ok_or(ParserError::Extract("kodik: нет параметра d"))?;
    let html = http.get_text(&request).await?;
    if html.is_empty() {
        return Err(ParserError::Extract("kodik: пустой ответ"));
    }
    let streams = extract_streams(&html);
    if streams.is_empty() {
        return Err(ParserError::Extract("kodik: ссылки не найдены"));
    }
    Ok(ParsedVideo {
        streams,
        cookie: None,
        referer: Some(url.to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_api_request() {
        let url = "https://kodik.cc/video/123/abc?id=99&d=deadbeef";
        let request = request_url(url).unwrap();
        let parsed = Url::parse(&request).unwrap();
        assert_eq!(parsed.host_str(), Some("kodikres.com"));
        let pairs: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(pairs.get("d").map(String::as_str), Some("deadbeef"));
        assert_eq!(
            pairs.get("link").map(String::as_str),
            Some("//kodik.cc/video/123/abc")
        );
    }

    #[test]
    fn extracts_qualities() {
        let html =
            r#"var a={"360":{"src":"//x/1:360.mp4"},"720":{"src":"//x/1:720:hls:hls.m3u8"}}"#;
        let streams = extract_streams(html);
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].url, "https://x/1:360.mp4");
        assert_eq!(streams[1].url, "https://x/1:720:hls:manifest.m3u8");
    }

    #[test]
    fn no_links_is_empty() {
        assert!(extract_streams("<html></html>").is_empty());
    }
}
