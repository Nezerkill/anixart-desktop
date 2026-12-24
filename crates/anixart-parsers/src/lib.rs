//! Извлечение видеопотоков из страниц хостингов, которые использует AnixArt.
//!
//! Диспетчеризация по хосту: [`parser_for`] → [`Parser::parse`] → [`ParsedVideo`].

pub mod http;

mod allvideo;
mod anilibria;
mod kodik;
mod mailru;
mod myvi;
mod ok;
mod rutube;
mod sibnet;
mod sovetromantica;
mod studiomir;
mod vkvideo;

use async_trait::async_trait;
use url::Url;

use crate::http::Http;

/// Один вариант качества.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    pub quality: String,
    pub url: String,
}

/// Результат разбора страницы хостинга.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedVideo {
    pub streams: Vec<Stream>,
    pub cookie: Option<String>,
    pub referer: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ParserError {
    #[error("неподдерживаемый хост: {0}")]
    UnsupportedHost(String),
    #[error("сетевая ошибка: {0}")]
    Http(String),
    #[error("не удалось извлечь видеоссылку: {0}")]
    Extract(&'static str),
}

/// Разбор страницы хостинга.
#[async_trait]
pub trait Parser: Send + Sync {
    async fn parse(&self, url: &str, http: &Http) -> Result<ParsedVideo, ParserError>;
}

/// Семейства хостингов из Spec §9.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Kodik,
    Sibnet,
    SovetRomantica,
    MailRu,
    Myvi,
    Allvideo,
    AniLibria,
    StudioMir,
    VkVideo,
    RuTube,
    Ok,
}

/// Определяет семейство парсера по хосту.
#[must_use]
pub fn kind_for(host: &str) -> Option<Kind> {
    let host = host.to_ascii_lowercase();
    Some(match host.as_str() {
        "kodik.cc" | "kodik.info" | "aniqit.com" | "kodikplayer.com" => Kind::Kodik,
        "video.sibnet.ru" => Kind::Sibnet,
        "sovetromantica.com" => Kind::SovetRomantica,
        "my.mail.ru" => Kind::MailRu,
        "myvi.top" | "www.myvi.top" => Kind::Myvi,
        "secvideo1.online" | "csst.online" | "sstrge.online" => Kind::Allvideo,
        "anilibria.tv" | "new.anilib.one" | "anixart.libria.fun" | "anilibria.top" => {
            Kind::AniLibria
        }
        "studiomir.club" | "api.studiomir.club" => Kind::StudioMir,
        "vkvideo.ru" | "vk.com" => Kind::VkVideo,
        "rutube.ru" => Kind::RuTube,
        "ok.ru" | "m.ok.ru" => Kind::Ok,
        _ => return None,
    })
}

/// Нормализует protocol-relative URL (`//host/...` → `https://host/...`).
#[must_use]
pub fn normalize_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

/// Парсер для URL или `None`, если хост неизвестен (тогда открывается WebView).
#[must_use]
pub fn parser_for(url: &str) -> Option<Box<dyn Parser>> {
    let normalized = normalize_url(url);
    let host = Url::parse(&normalized).ok()?.host_str()?.to_owned();
    let kind = kind_for(&host)?;
    Some(Box::new(HostParser { kind }))
}

struct HostParser {
    kind: Kind,
}

#[async_trait]
impl Parser for HostParser {
    async fn parse(&self, url: &str, http: &Http) -> Result<ParsedVideo, ParserError> {
        let normalized = normalize_url(url);
        let url = normalized.as_str();
        match self.kind {
            Kind::Kodik => crate::kodik::parse(url, http).await,
            Kind::Sibnet => crate::sibnet::parse(url, http).await,
            Kind::AniLibria => crate::anilibria::parse(url, http).await,
            Kind::MailRu => crate::mailru::parse(url, http).await,
            Kind::SovetRomantica => crate::sovetromantica::parse(url, http).await,
            Kind::Myvi => crate::myvi::parse(url, http).await,
            Kind::Allvideo => crate::allvideo::parse(url, http).await,
            Kind::StudioMir => crate::studiomir::parse(url, http).await,
            Kind::Ok => crate::ok::parse(url, http).await,
            Kind::VkVideo => crate::vkvideo::parse(url, http).await,
            Kind::RuTube => crate::rutube::parse(url, http).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_known_hosts() {
        assert_eq!(kind_for("kodik.cc"), Some(Kind::Kodik));
        assert_eq!(kind_for("video.sibnet.ru"), Some(Kind::Sibnet));
        assert_eq!(kind_for("anilibria.top"), Some(Kind::AniLibria));
        assert_eq!(kind_for("vk.com"), Some(Kind::VkVideo));
        assert_eq!(kind_for("m.ok.ru"), Some(Kind::Ok));
        assert_eq!(kind_for("unknown.example"), None);
    }

    #[test]
    fn parser_for_url() {
        assert!(parser_for("https://video.sibnet.ru/shell.php?videoid=1").is_some());
        assert!(parser_for("https://unknown.example/x").is_none());
        assert!(parser_for("not a url").is_none());
    }
}
