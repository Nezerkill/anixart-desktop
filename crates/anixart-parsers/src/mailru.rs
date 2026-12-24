use regex::Regex;
use serde_json::Value;

use crate::http::Http;
use crate::{normalize_url, ParsedVideo, ParserError, Stream};

/// id видео из ссылки `.../embed/<id>...`.
#[must_use]
pub fn video_id(url: &str) -> Option<String> {
    let regex = Regex::new(r"embed/([0-9]+)").expect("валидная регулярка");
    regex.captures(url).map(|captures| captures[1].to_owned())
}

/// Качества из JSON `{"videos":[{"key":"...1080...","url":"..."}]}`.
#[must_use]
pub fn extract_streams(value: &Value) -> Vec<Stream> {
    let mut streams = Vec::new();
    for video in value
        .get("videos")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let key = video.get("key").and_then(Value::as_str).unwrap_or_default();
        let raw_url = video
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if raw_url.is_empty() {
            continue;
        }
        let quality = if key.contains("1080") {
            Some("1080p")
        } else if key.contains("720") {
            Some("720p")
        } else if key.contains("480") {
            Some("480p")
        } else if key.contains("360") {
            Some("360p")
        } else {
            None
        };
        if let Some(quality) = quality {
            streams.push(Stream {
                quality: quality.to_owned(),
                url: normalize_url(raw_url),
            });
        }
    }
    streams
}

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let id = video_id(url).ok_or(ParserError::Extract("mailru: нет id видео"))?;
    let (text, cookie) = http
        .get_text_and_cookie(&format!("https://my.mail.ru/+/video/meta/{id}"))
        .await?;
    let value: Value =
        serde_json::from_str(&text).map_err(|_| ParserError::Extract("mailru: ожидался JSON"))?;
    let streams = extract_streams(&value);
    if streams.is_empty() {
        return Err(ParserError::Extract("mailru: качества не найдены"));
    }
    Ok(ParsedVideo {
        streams,
        cookie,
        referer: Some(url.to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_id() {
        assert_eq!(
            video_id("https://my.mail.ru/mail/x/video/embed/12345").as_deref(),
            Some("12345")
        );
    }

    #[test]
    fn extracts_qualities() {
        let value: Value = serde_json::from_str(
            r#"{"videos":[{"key":"video_1080","url":"//x/1080.mp4"},{"key":"video_720","url":"//x/720.mp4"}]}"#,
        )
        .unwrap();
        let streams = extract_streams(&value);
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].quality, "1080p");
        assert_eq!(streams[1].url, "https://x/720.mp4");
    }
}
