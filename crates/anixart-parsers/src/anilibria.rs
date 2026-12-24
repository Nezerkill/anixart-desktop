use regex::Regex;
use serde_json::Value;
use url::Url;

use crate::http::Http;
use crate::{normalize_url, ParsedVideo, ParserError, Stream};

/// Пары `id/ep` из ссылки эпизода (независимо от порядка query-параметров).
#[must_use]
pub fn release_and_episode(url: &str) -> Option<(String, i64)> {
    if let Ok(parsed) = Url::parse(&normalize_url(url)) {
        let mut id = None;
        let mut ep = None;
        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "id" if !v.is_empty() => id = Some(v.into_owned()),
                "ep" => ep = v.parse::<i64>().ok(),
                _ => {}
            }
        }
        if let (Some(id), Some(ep)) = (id, ep) {
            return Some((id, ep));
        }
    }
    let regex = Regex::new(r"id=(\d+)&ep=(\d+)").expect("валидная регулярка");
    let captures = regex.captures(url)?;
    Some((captures[1].to_owned(), captures[2].parse().ok()?))
}

/// HLS-качества эпизода `episode` из JSON релиза AniLibria.
#[must_use]
pub fn extract_from_release(value: &Value, episode: i64) -> Vec<Stream> {
    let episodes = value
        .get("episodes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let Some(found) = episodes
        .iter()
        .find(|item| item.get("ordinal").and_then(Value::as_i64) == Some(episode))
    else {
        return Vec::new();
    };
    let mut streams = Vec::new();
    for (quality, key) in [
        ("1080p", "hls_1080"),
        ("720p", "hls_720"),
        ("480p", "hls_480"),
    ] {
        if let Some(url) = found.get(key).and_then(Value::as_str) {
            if !url.trim().is_empty() {
                streams.push(Stream {
                    quality: quality.to_owned(),
                    url: url.to_owned(),
                });
            }
        }
    }
    streams
}

/// Запасной вариант: `"s<ep>": ... "file":"..."` со списком `[NNNp]url`.
#[must_use]
pub fn extract_from_page(html: &str, episode: i64) -> Vec<Stream> {
    let pattern = format!(r#""s{episode}":.*?"file":"(.*?)""#);
    let Ok(regex) = Regex::new(&pattern) else {
        return Vec::new();
    };
    let Some(captures) = regex.captures(html) else {
        return Vec::new();
    };
    let file = captures[1].replace("\\/", "/");
    let file = file.trim();
    if file.is_empty() {
        return Vec::new();
    }
    let part_regex = Regex::new(r"\[([0-9]+p)](.*?)(,|$)").expect("валидная регулярка");
    let mut streams: Vec<Stream> = part_regex
        .captures_iter(file)
        .filter_map(|captures| {
            let url = captures[2].trim();
            (!url.is_empty()).then(|| Stream {
                quality: captures[1].to_owned(),
                url: normalize_url(url),
            })
        })
        .collect();
    if streams.is_empty() {
        streams.push(Stream {
            quality: "Default".to_owned(),
            url: normalize_url(file),
        });
    }
    streams
}

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let (release_id, episode) =
        release_and_episode(url).ok_or(ParserError::Extract("anilibria: нет id/ep"))?;
    let mut streams = Vec::new();
    let api = format!("https://anilibria.top/api/v1/anime/releases/{release_id}");
    if let Ok(value) = http.get_json(&api).await {
        streams = extract_from_release(&value, episode);
    }
    if streams.is_empty() {
        let html = http.get_text(url).await?;
        streams = extract_from_page(&html, episode);
    }
    if streams.is_empty() {
        return Err(ParserError::Extract("anilibria: ссылки не найдены"));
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
    fn parses_ids() {
        let url = "https://anilibria.tv/release.html?id=42&ep=3";
        assert_eq!(release_and_episode(url), Some(("42".to_owned(), 3)));
    }

    #[test]
    fn extracts_hls_from_release() {
        let value: Value = serde_json::from_str(
            r#"{"episodes":[{"ordinal":2,"hls_1080":"https://x/1080.m3u8","hls_720":"https://x/720.m3u8","hls_480":""}]}"#,
        )
        .unwrap();
        let streams = extract_from_release(&value, 2);
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].quality, "1080p");
        assert_eq!(streams[1].url, "https://x/720.m3u8");
    }

    #[test]
    fn extracts_from_page_fallback() {
        let html =
            r#"{"s1": {"file":"https://x/1.mp4,[720p]https://x/720.mp4,[480p]https://x/480.mp4"}}"#;
        let streams = extract_from_page(html, 1);
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].quality, "720p");
    }
}
