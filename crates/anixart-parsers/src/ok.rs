use regex::Regex;

use crate::http::Http;
use crate::{ParsedVideo, ParserError, Stream};

fn quality_for(name: &str) -> Option<&'static str> {
    Some(match name {
        "hd" => "720p",
        "sd" => "480p",
        "low" => "360p",
        "full" => "1080p",
        "quad" => "1440p",
        "ultra" => "2160p",
        _ => return None,
    })
}

/// Качества из `data-options="..."` страницы OK.ru.
#[must_use]
pub fn extract_streams(html: &str) -> Vec<Stream> {
    let options_regex = Regex::new(r#"data-options="(.*?)""#).expect("валидная регулярка");
    let Some(raw) = options_regex
        .captures(html)
        .map(|captures| captures[1].to_owned())
    else {
        return Vec::new();
    };
    let options = raw
        .replace("&quot;", "\"")
        .replace("\\\"", "\"")
        .replace("\\\\", "\\");
    if !options.contains("\"provider\":\"UPLOADED_ODKL\"") || options.contains("\"is_live\":true") {
        return Vec::new();
    }
    let video_regex =
        Regex::new(r#""name":"(\w+)"[^}]*?"url":"(.*?)""#).expect("валидная регулярка");
    video_regex
        .captures_iter(&options)
        .filter_map(|captures| {
            let quality = quality_for(&captures[1])?;
            let url = captures[2]
                .replace("\\u0026", "&")
                .replace("&amp;", "&");
            (url.starts_with("http") && !url.contains("disallowed")).then(|| Stream {
                quality: quality.to_owned(),
                url,
            })
        })
        .collect()
}

pub async fn parse(url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
    let html = http.get_text(url).await?;
    let streams = extract_streams(&html);
    if streams.is_empty() {
        return Err(ParserError::Extract("ok.ru: ссылки не найдены"));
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
    fn extracts_quality_map() {
        let html = r#"<div id="vplayer" data-options="{&quot;provider&quot;:&quot;UPLOADED_ODKL&quot;,&quot;videos&quot;:[{&quot;name&quot;:&quot;hd&quot;,&quot;url&quot;:&quot;https://x/720.mp4&quot;},{&quot;name&quot;:&quot;low&quot;,&quot;url&quot;:&quot;https://x/360.mp4&quot;}]}"></div>"#;
        let streams = extract_streams(html);
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].quality, "720p");
        assert_eq!(streams[1].url, "https://x/360.mp4");
    }

    #[test]
    fn live_stream_is_ignored() {
        let html = r#"data-options="{&quot;provider&quot;:&quot;UPLOADED_ODKL&quot;,&quot;is_live&quot;:true,&quot;name&quot;:&quot;hd&quot;,&quot;url&quot;:&quot;https://x/1.mp4&quot;}""#;
        assert!(extract_streams(html).is_empty());
    }
}
