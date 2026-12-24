use regex::Regex;

use crate::http::Http;
use crate::{ParsedVideo, ParserError, Stream};

/// `(oid, id, hash)` из ссылки VK.
#[must_use]
pub fn video_ids(url: &str) -> Option<(String, String, Option<String>)> {
    if let Ok(parsed) = url::Url::parse(url) {
        let mut oid = None;
        let mut id = None;
        let mut hash = None;
        for (key, value) in parsed.query_pairs() {
            match key.as_ref() {
                "oid" => oid = Some(value.into_owned()),
                "id" => id = Some(value.into_owned()),
                "hash" => hash = Some(value.into_owned()),
                _ => {}
            }
        }
        if let (Some(oid), Some(id)) = (oid, id) {
            return Some((oid, id, hash));
        }
    }
    let path = Regex::new(r"video(-?\d+)_(\d+)").expect("валидная регулярка");
    let captures = path.captures(url)?;
    Some((captures[1].to_owned(), captures[2].to_owned(), None))
}

/// Embed-URL, который отдаёт страницу с прямыми ссылками.
#[must_use]
pub fn embed_url(oid: &str, id: &str, hash: Option<&str>) -> String {
    let mut url = url::Url::parse("https://vk.com/video_ext.php").expect("валидный URL");
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("oid", oid);
        pairs.append_pair("id", id);
        if let Some(hash) = hash {
            pairs.append_pair("hash", hash);
        }
    }
    url.to_string()
}

/// Качества из HTML embed-страницы (`"url720":"..."`).
#[must_use]
pub fn extract_streams(html: &str) -> Vec<Stream> {
    let regex = Regex::new(r#""url(\d{3,4})":"((?:https?:)?[^"]+)""#).expect("валидная регулярка");
    let mut found: Vec<(i32, Stream)> = Vec::new();
    for captures in regex.captures_iter(html) {
        let height: i32 = captures[1].parse().unwrap_or(0);
        if height < 144 {
            continue;
        }
        let mut url = captures[2].replace("\\/", "/").replace("\\u0026", "&");
        if url.starts_with("//") {
            url = format!("https:{url}");
        }
        found.push((
            height,
            Stream {
                quality: format!("{height}p"),
                url,
            },
        ));
    }
    found.sort_by_key(|(height, _)| std::cmp::Reverse(*height));
    found.dedup_by(|a, b| a.1.quality == b.1.quality);
    found.into_iter().map(|(_, stream)| stream).collect()
}

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let (oid, id, hash) = video_ids(url).ok_or(ParserError::Extract("vk: нет oid/id"))?;
    let embed = embed_url(&oid, &id, hash.as_deref());
    let html = http
        .get_text_with(&embed, &[("Referer", "https://vk.com/")])
        .await?;
    let streams = extract_streams(&html);
    if streams.is_empty() {
        return Err(ParserError::Extract("vk: ссылки не найдены"));
    }
    Ok(ParsedVideo {
        streams,
        cookie: None,
        referer: Some("https://vk.com/".to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ids_from_path() {
        assert_eq!(
            video_ids("https://vkvideo.ru/video-123_456"),
            Some(("-123".to_owned(), "456".to_owned(), None))
        );
    }

    #[test]
    fn parses_ids_from_embed_query() {
        assert_eq!(
            video_ids("https://vk.com/video_ext.php?oid=-1&id=2&hash=abc"),
            Some(("-1".to_owned(), "2".to_owned(), Some("abc".to_owned())))
        );
    }

    #[test]
    fn extracts_qualities() {
        let html = r#"var playerParams = {"url360":"https:\/\/x\/360.mp4","url720":"https:\/\/x\/720.mp4","url1080":"https:\/\/x\/1080.mp4"};"#;
        let streams = extract_streams(html);
        assert_eq!(streams.len(), 3);
        assert_eq!(streams[0].quality, "1080p");
        assert_eq!(streams[0].url, "https://x/1080.mp4");
    }

    #[test]
    fn builds_embed_url() {
        assert_eq!(
            embed_url("-1", "2", Some("h")),
            "https://vk.com/video_ext.php?oid=-1&id=2&hash=h"
        );
    }
}
