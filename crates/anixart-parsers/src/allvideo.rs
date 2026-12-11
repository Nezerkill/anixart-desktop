use regex::Regex;

use crate::http::Http;
use crate::{ParsedVideo, ParserError, Stream};

/// Качества из `file:"...[360p]url,[720p]url"`.
#[must_use]
pub fn extract_streams(html: &str) -> Vec<Stream> {
    let file_regex = Regex::new(r#"file:"(.*?)""#).expect("валидная регулярка");
    let Some(file) = file_regex
        .captures(html)
        .map(|captures| captures[1].to_owned())
    else {
        return Vec::new();
    };
    let part_regex = Regex::new(r"\[([0-9]*p)](.*?)(,|$)").expect("валидная регулярка");
    let mut streams: Vec<Stream> = part_regex
        .captures_iter(&file)
        .filter(|captures| matches!(captures[1].as_ref(), "360p" | "480p" | "720p" | "1080p"))
        .map(|captures| Stream {
            quality: captures[1].to_owned(),
            url: captures[2].to_owned(),
        })
        .collect();
    if streams.is_empty() {
        streams.push(Stream {
            quality: "Default".to_owned(),
            url: file,
        });
    }
    streams
}

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let html = http.get_text(url).await?;
    let streams = extract_streams(&html);
    if streams.is_empty() {
        return Err(ParserError::Extract("allvideo: file не найден"));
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
    fn splits_qualities() {
        let html = r#"player({file:"https://x/1.mp4,[720p]https://x/720.mp4,[480p]https://x/480.mp4,[999p]https://x/999.mp4"})"#;
        let streams = extract_streams(html);
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].quality, "720p");
        assert_eq!(streams[1].url, "https://x/480.mp4");
    }

    #[test]
    fn single_file_is_default() {
        let html = r#"file:"https://x/1.mp4""#;
        let streams = extract_streams(html);
        assert_eq!(streams[0].quality, "Default");
    }
}
