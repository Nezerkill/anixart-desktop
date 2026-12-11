use regex::Regex;
use serde_json::Value;

use crate::http::Http;
use crate::{ParsedVideo, ParserError, Stream};

const API_KEY: &str = "80b2d3e9c4ff27eb2e924c4d38f7daec";

/// `ani` и `ep` из ссылки.
#[must_use]
pub fn ids(url: &str) -> Option<(String, i64)> {
    let ani = Regex::new(r"[?&]ani=(\d+)")
        .expect("валидная регулярка")
        .captures(url)?[1]
        .to_owned();
    let ep = Regex::new(r"[&?]ep=(\d+)")
        .expect("валидная регулярка")
        .captures(url)?[1]
        .parse()
        .ok()?;
    Some((ani, ep))
}

/// choices: hls_2160/hls_1080/hls_720 лучшего эпизода из `players.tsm`.
#[must_use]
pub fn extract_streams(value: &Value, episode: i64) -> Vec<Stream> {
    let tsm = value
        .as_array()
        .and_then(|array| array.first())
        .and_then(|item| item.pointer("/players/tsm"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let candidates: Vec<&Value> = tsm
        .iter()
        .filter(|item| item.get("episode").and_then(Value::as_i64) == Some(episode))
        .collect();
    let chosen = candidates
        .iter()
        .find(|item| item.get("type").and_then(Value::as_str) == Some("TV"))
        .or_else(|| {
            candidates
                .iter()
                .find(|item| item.get("type").and_then(Value::as_str) != Some("TR"))
        })
        .or_else(|| candidates.last());
    let Some(chosen) = chosen else {
        return Vec::new();
    };
    let mut streams = Vec::new();
    for (quality, key) in [
        ("2160p", "hls_2160"),
        ("1080p", "hls_1080"),
        ("720p", "hls_720"),
    ] {
        if let Some(url) = chosen
            .pointer(&format!("/hls/{key}"))
            .and_then(Value::as_str)
        {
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

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let (ani, episode) = ids(url).ok_or(ParserError::Extract("studiomir: нет ani/ep"))?;
    let api = format!("https://api.studiomir.club/api?ani={ani}&apikey={API_KEY}");
    let value = http.get_json(&api).await?;
    let streams = extract_streams(&value, episode);
    if streams.is_empty() {
        return Err(ParserError::Extract("studiomir: ссылки не найдены"));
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
        assert_eq!(
            ids("https://studiomir.club/x?ani=42&ep=3"),
            Some(("42".to_owned(), 3))
        );
    }

    #[test]
    fn prefers_tv_episode() {
        let value: Value = serde_json::from_str(
            r#"[{"players":{"tsm":[
                {"episode":2,"type":"TV","hls":{"hls_720":"https://x/tv720.m3u8"}},
                {"episode":2,"type":"TR","hls":{"hls_1080":"https://x/tr.m3u8"}}
            ]}}]"#,
        )
        .unwrap();
        let streams = extract_streams(&value, 2);
        assert_eq!(streams.len(), 1);
        assert_eq!(streams[0].url, "https://x/tv720.m3u8");
    }
}
