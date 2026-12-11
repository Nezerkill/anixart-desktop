use regex::Regex;

use crate::http::Http;
use crate::{ParsedVideo, ParserError, Stream};

/// `"file":"..."` со страницы.
#[must_use]
pub fn extract_file(html: &str) -> Option<String> {
    let regex = Regex::new(r#""file":"(.*?)""#).expect("валидная регулярка");
    regex.captures(html).map(|captures| captures[1].to_owned())
}

/// Варианты качества из m3u8-манифеста.
#[must_use]
pub fn extract_variants(playlist: &str, base: &str) -> Vec<Stream> {
    let regex = Regex::new(r"RESOLUTION=.*x(.*)\n(.*)").expect("валидная регулярка");
    regex
        .captures_iter(playlist)
        .filter_map(|captures| {
            let height = captures[1].trim();
            let variant = captures[2].trim();
            matches!(height, "360" | "480" | "720" | "1080").then(|| Stream {
                quality: format!("{height}p"),
                url: format!("{base}{variant}"),
            })
        })
        .collect()
}

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let html = http.get_text(url).await?;
    let file = extract_file(&html).ok_or(ParserError::Extract("sovetromantica: file не найден"))?;
    let base_regex = Regex::new(r"(.*/).*.m3u8").expect("валидная регулярка");
    let base = base_regex
        .captures(&file)
        .map(|captures| captures[1].to_owned())
        .unwrap_or_default();
    let playlist = http.get_text(&file).await?;
    let mut streams = extract_variants(&playlist, &base);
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
