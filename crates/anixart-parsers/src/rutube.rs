use regex::Regex;
use serde_json::Value;
use url::Url;

use crate::http::Http;
use crate::{ParsedVideo, ParserError, Stream};

/// `(id, p)` из ссылки RuTube.
#[must_use]
pub fn video_id(url: &str) -> Option<(String, Option<String>)> {
    let private = Regex::new(r"rutube\.ru/video/private/([a-f0-9]{32})/?(?:\?p=([^&]+))?")
        .expect("валидная регулярка");
    if let Some(captures) = private.captures(url) {
        return Some((
            captures[1].to_owned(),
            captures.get(2).map(|m| m.as_str().to_owned()),
        ));
    }
    for pattern in [
        r"rutube\.ru/video/([a-f0-9]{32})",
        r"rutube\.ru/play/embed/([a-f0-9]{32})",
        r"rutube\.ru/shorts/([a-f0-9]{32})",
    ] {
        if let Some(captures) = Regex::new(pattern)
            .expect("валидная регулярка")
            .captures(url)
        {
            return Some((captures[1].to_owned(), None));
        }
    }
    None
}

/// Качество по большему измерению кадра.
#[must_use]
pub fn quality_for(size: i32) -> Option<&'static str> {
    Some(match size {
        s if s >= 3840 => "2160p",
        s if s >= 2560 => "1440p",
        s if s >= 1920 => "1080p",
        s if s >= 1280 => "720p",
        s if s >= 854 => "480p",
        s if s >= 640 => "360p",
        _ => return None,
    })
}

/// Разбирает master m3u8: `#EXT-X-STREAM-INF` + следующая строка с URL.
#[must_use]
pub fn parse_m3u8(text: &str) -> Vec<Stream> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let resolution = Regex::new(r"RESOLUTION=(\d+)x(\d+)").expect("валидная регулярка");
    let mut variants: Vec<(i32, Stream)> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if !line.starts_with("#EXT-X-STREAM-INF:") {
            continue;
        }
        let Some(captures) = resolution.captures(line) else {
            continue;
        };
        let width: i32 = captures[1].parse().unwrap_or(0);
        let height: i32 = captures[2].parse().unwrap_or(0);
        let Some(next) = lines.get(index + 1) else {
            continue;
        };
        if next.is_empty() || next.starts_with('#') {
            continue;
        }
        if let Some(quality) = quality_for(width.max(height)) {
            variants.push((
                width.max(height),
                Stream {
                    quality: quality.to_owned(),
                    url: (*next).to_owned(),
                },
            ));
        }
    }
    variants.sort_by_key(|(size, _)| std::cmp::Reverse(*size));
    let mut seen = std::collections::HashSet::new();
    variants
        .into_iter()
        .filter(|(_, stream)| seen.insert(stream.quality.clone()))
        .map(|(_, stream)| stream)
        .collect()
}

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let (id, p) = video_id(url).ok_or(ParserError::Extract("rutube: нет id видео"))?;
    let mut api = Url::parse(&format!("https://rutube.ru/api/play/options/{id}/"))
        .map_err(|_| ParserError::Extract("rutube: невалидный URL"))?;
    {
        let mut pairs = api.query_pairs_mut();
        pairs.append_pair("no_404", "true");
        pairs.append_pair("referer", "");
        pairs.append_pair("pver", "v2");
        if let Some(p) = p {
            pairs.append_pair("p", &p);
        }
    }
    let text = http
        .get_text_with(api.as_str(), &[("Referer", "https://rutube.ru/")])
        .await?;
    if text.is_empty() {
        return Err(ParserError::Extract("rutube: пустой ответ"));
    }
    let value: Value =
        serde_json::from_str(&text).map_err(|_| ParserError::Extract("rutube: ожидался JSON"))?;
    if value.pointer("/detail/type").and_then(Value::as_str) == Some("blocking_rule") {
        return Err(ParserError::Extract(
            "rutube: видео заблокировано по региону",
        ));
    }
    if value
        .pointer("/live_streams/hls")
        .and_then(Value::as_str)
        .is_some_and(|hls| !hls.is_empty())
    {
        return Err(ParserError::Extract(
            "rutube: прямые трансляции не поддерживаются",
        ));
    }
    let m3u8 = value
        .pointer("/video_balancer/m3u8")
        .and_then(Value::as_str)
        .ok_or(ParserError::Extract("rutube: m3u8 не найден"))?
        .to_owned();
    let playlist = http
        .get_text_with(&m3u8, &[("Referer", "https://rutube.ru/")])
        .await?;
    let streams: Vec<Stream> = parse_m3u8(&playlist)
        .into_iter()
        .map(|mut stream| {
            if let Ok(base) = Url::parse(&m3u8) {
                if let Ok(absolute) = base.join(&stream.url) {
                    stream.url = absolute.to_string();
                }
            }
            stream
        })
        .collect();
    if streams.is_empty() {
        return Err(ParserError::Extract("rutube: варианты не найдены"));
    }
    Ok(ParsedVideo {
        streams,
        cookie: None,
        referer: Some("https://rutube.ru/".to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_video_id() {
        let url = "https://rutube.ru/video/0123456789abcdef0123456789abcdef/";
        assert_eq!(
            video_id(url),
            Some(("0123456789abcdef0123456789abcdef".to_owned(), None))
        );
        let private = "https://rutube.ru/video/private/0123456789abcdef0123456789abcdef?p=secret";
        assert_eq!(
            video_id(private),
            Some((
                "0123456789abcdef0123456789abcdef".to_owned(),
                Some("secret".to_owned())
            ))
        );
    }

    #[test]
    fn parses_master_playlist() {
        let playlist = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=100,RESOLUTION=640x360\n360/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=200,RESOLUTION=1280x720\n720/index.m3u8\n";
        let streams = parse_m3u8(playlist);
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].quality, "720p");
        assert_eq!(streams[1].url, "360/index.m3u8");
    }

    #[test]
    fn quality_thresholds() {
        assert_eq!(quality_for(1920), Some("1080p"));
        assert_eq!(quality_for(1280), Some("720p"));
        assert_eq!(quality_for(639), None);
    }
}
