use regex::Regex;
use url::Url;

use crate::http::Http;
use crate::{normalize_url, ParsedVideo, ParserError, Stream};

/// `"file":"..."` со страницы.
#[must_use]
pub fn extract_file(html: &str) -> Option<String> {
    let regex = Regex::new(r#""file":"(.*?)""#).expect("валидная регулярка");
    let raw = regex.captures(html)?[1].replace("\\/", "/");
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| normalize_url(trimmed))
}

/// Варианты качества из m3u8-манифеста.
#[must_use]
pub fn extract_variants(playlist: &str, base: &str) -> Vec<Stream> {
    let res_regex = Regex::new(r"RESOLUTION=\d+x(\d+)").expect("валидная регулярка");
    let lines: Vec<&str> = playlist.lines().map(str::trim).collect();
    let base_url = Url::parse(base).ok();
    let mut streams = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if !line.starts_with("#EXT-X-STREAM-INF:") {
            continue;
        }
        let Some(captures) = res_regex.captures(line) else {
            continue;
        };
        let height = &captures[1];
        if !matches!(height, "360" | "480" | "720" | "1080") {
            continue;
        }
        let Some(variant) = lines.get(index + 1).copied() else {
            continue;
        };
        if variant.is_empty() || variant.starts_with('#') {
            continue;
        }
        let resolved = if variant.starts_with("http://") || variant.starts_with("https://") {
            variant.to_owned()
        } else if variant.starts_with("//") {
            normalize_url(variant)
        } else if let Some(joined) = base_url.as_ref().and_then(|u| u.join(variant).ok()) {
            joined.to_string()
        } else {
            format!("{base}{variant}")
        };
        streams.push(Stream {
            quality: format!("{height}p"),
            url: resolved,
        });
    }
    streams
}

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let html = http.get_text(url).await?;
    let file = extract_file(&html).ok_or(ParserError::Extract("sovetromantica: file не найден"))?;
    let playlist = http.get_text(&file).await?;
    let mut streams = extract_variants(&playlist, &file);
    if streams.is_empty() {
        streams.push(Stream {
            quality: "Default".to_owned(),
            url: file,
        });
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
    fn extracts_variants() {
        let playlist = "#EXTM3U\n#EXT-X-STREAM-INF:RESOLUTION=1280x720\n720/index.m3u8\n#EXT-X-STREAM-INF:RESOLUTION=640x360\n360/index.m3u8\n";
        let streams = extract_variants(playlist, "https://cdn/");
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].quality, "720p");
        assert_eq!(streams[0].url, "https://cdn/720/index.m3u8");
    }

    #[test]
    fn extracts_file() {
        let html = r#"var player = {"file":"https://x/master.m3u8"};"#;
        assert_eq!(extract_file(html).as_deref(), Some("https://x/master.m3u8"));
    }
}
