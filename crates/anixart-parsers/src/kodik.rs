use regex::Regex;

use crate::http::Http;
use crate::{ParsedVideo, ParserError, Stream};

const API_KEY: &str = "56a768d08f43091901c44b54fe970049";

/// URL запроса к API Kodik для ссылки плеера (чистая функция, тестируется без сети).
#[must_use]
pub fn request_url(player_url: &str) -> Option<String> {
    let (link, d) = player_url.split_once("d=")?;
    let link = link.trim_end_matches(['?', '&']).replace("https://", "//");
    Some(format!(
        "https://kodikres.com/api/video-links?p={API_KEY}&link={link}&d={d}"
    ))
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
            let mut url = captures[1].to_owned();
            if !url.starts_with("http://") && !url.starts_with("https://") {
                url = format!("https:{url}");
            }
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
        let url = "https://kodik.cc/video/123/abc?d=deadbeef";
        let request = request_url(url).unwrap();
        assert!(request.starts_with("https://kodikres.com/api/video-links?p="));
        assert!(request.contains("&d=deadbeef"));
        assert!(request.contains("link=//kodik.cc/video/123/abc&d="));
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
