use serde::Deserialize;
use serde_json::Value;

use super::domain::de_default;

/// Автор статьи (краткий профиль).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProfileSlim {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub login: String,
    #[serde(default, deserialize_with = "de_default")]
    pub avatar: String,
}

/// Канал статьи (краткие поля).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ChannelBrief {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub title: String,
    #[serde(default, deserialize_with = "de_default")]
    pub avatar: String,
}

/// Статья ленты.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Article {
    #[serde(default, deserialize_with = "de_default")]
    pub id: i64,
    pub author: Option<ProfileSlim>,
    pub channel: Option<ChannelBrief>,
    #[serde(rename = "comment_count", default, deserialize_with = "de_default")]
    pub comment_count: i64,
    #[serde(rename = "creation_date", default, deserialize_with = "de_default")]
    pub creation_date: i64,
    pub payload: Option<ArticlePayload>,
    #[serde(rename = "vote_count", default, deserialize_with = "de_default")]
    pub vote_count: i32,
    #[serde(default, deserialize_with = "de_default")]
    pub vote: i32,
    #[serde(rename = "repost_count", default, deserialize_with = "de_default")]
    pub repost_count: i64,
    #[serde(rename = "is_deleted", default, deserialize_with = "de_default")]
    pub is_deleted: bool,
}

/// Версионированный JSON-контент статьи.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArticlePayload {
    #[serde(default, deserialize_with = "de_default")]
    pub time: i64,
    #[serde(default, deserialize_with = "de_default")]
    pub version: String,
    #[serde(default, deserialize_with = "de_default")]
    pub blocks: Vec<ArticleBlock>,
    #[serde(rename = "block_count", default, deserialize_with = "de_default")]
    pub block_count: i32,
    #[serde(
        rename = "isCollapseAvailable",
        default,
        deserialize_with = "de_default"
    )]
    pub is_collapse_available: bool,
    #[serde(
        rename = "isExpandAvailable",
        default,
        deserialize_with = "de_default"
    )]
    pub is_expand_available: bool,
}

/// Блок статьи: `name` — дискриминатор (`paragraph`, `header`, `quote`, …), `data` — его данные.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArticleBlock {
    #[serde(default, deserialize_with = "de_default")]
    pub id: String,
    #[serde(default, deserialize_with = "de_default")]
    pub name: String,
    pub data: Value,
}

impl ArticlePayload {
    /// Обычный текст статьи: параграфы, заголовки, цитаты, списки, разделители.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        for block in &self.blocks {
            match block.name.as_str() {
                "header" | "paragraph" | "quote" => {
                    if let Some(text) = block.data.get("text").and_then(Value::as_str) {
                        out.push_str(text);
                        out.push('\n');
                    }
                }
                "list" => {
                    if let Some(items) = block.data.get("items").and_then(Value::as_array) {
                        for item in items {
                            if let Some(text) = item.as_str() {
                                out.push_str("• ");
                                out.push_str(text);
                                out.push('\n');
                            }
                        }
                    }
                }
                "delimiter" => out.push_str("—\n"),
                _ => {}
            }
        }
        out.trim_end().to_owned()
    }

    /// Текст, обрезанный до `limit` символов.
    #[must_use]
    pub fn preview(&self, limit: usize) -> String {
        let text = self.text();
        if text.chars().count() <= limit {
            return text;
        }
        let mut short: String = text.chars().take(limit).collect();
        short.push('…');
        short
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARTICLE: &str = r#"{
        "id": 7,
        "author": {"id": 1, "login": "user", "avatar": "a.png"},
        "channel": {"id": 2, "title": "Канал", "avatar": "c.png"},
        "comment_count": 3,
        "creation_date": 100,
        "vote_count": 5,
        "payload": {
            "time": 100,
            "version": "2.26.5",
            "block_count": 4,
            "blocks": [
                {"id": "1", "name": "header", "data": {"text": "Заголовок", "level": 1}},
                {"id": "2", "name": "paragraph", "data": {"text": "Первый абзац"}},
                {"id": "3", "name": "list", "data": {"items": ["раз", "два"], "style": "unordered"}},
                {"id": "4", "name": "delimiter", "data": {}}
            ]
        }
    }"#;

    #[test]
    fn parses_article_with_payload() {
        let article: Article = serde_json::from_str(ARTICLE).unwrap();
        assert_eq!(article.id, 7);
        assert_eq!(article.author.unwrap().login, "user");
        assert_eq!(article.channel.unwrap().title, "Канал");
        assert_eq!(article.comment_count, 3);
        let payload = article.payload.unwrap();
        assert_eq!(payload.block_count, 4);
        assert_eq!(payload.blocks.len(), 4);
    }

    #[test]
    fn renders_plain_text() {
        let article: Article = serde_json::from_str(ARTICLE).unwrap();
        let text = article.payload.unwrap().text();
        assert!(text.contains("Заголовок"));
        assert!(text.contains("• раз"));
        assert!(text.ends_with('—'));
    }

    #[test]
    fn block_parsing_covers_known_types() {
        let article: Article = serde_json::from_str(ARTICLE).unwrap();
        let payload = article.payload.unwrap();
        assert!(matches!(payload.blocks[0].typed(), ArticleData::Header(_)));
        assert!(matches!(
            payload.blocks[1].typed(),
            ArticleData::Paragraph(_)
        ));
        assert!(matches!(payload.blocks[2].typed(), ArticleData::List(_)));
        assert!(matches!(payload.blocks[3].typed(), ArticleData::Delimiter));
    }

    #[test]
    fn unknown_block_is_unsupported() {
        let block = ArticleBlock {
            name: "futureBlock".to_owned(),
            data: serde_json::json!({"x": 1}),
            ..ArticleBlock::default()
        };
        assert_eq!(block.typed(), ArticleData::Unsupported);
    }

    #[test]
    fn truncates_preview() {
        let payload = ArticlePayload {
            blocks: vec![ArticleBlock {
                name: "paragraph".to_owned(),
                data: serde_json::json!({"text": "abcdef"}),
                ..ArticleBlock::default()
            }],
            ..ArticlePayload::default()
        };
        assert_eq!(payload.preview(3), "abc…");
        assert_eq!(payload.preview(10), "abcdef");
    }
}

/// Данные блока статьи, типизированные по `name`.
#[derive(Debug, Clone, PartialEq)]
pub enum ArticleData {
    Paragraph(ParagraphData),
    Header(HeaderData),
    Quote(QuoteData),
    Delimiter,
    List(ListData),
    Media(MediaData),
    Embed(EmbedData),
    Unsupported,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ParagraphData {
    #[serde(default, deserialize_with = "de_default")]
    pub text: String,
    #[serde(rename = "text_length", default, deserialize_with = "de_default")]
    pub text_length: i64,
    #[serde(
        rename = "isExpandAvailable",
        alias = "is_expand_available",
        default,
        deserialize_with = "de_default"
    )]
    pub is_expand_available: bool,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct HeaderData {
    #[serde(default, deserialize_with = "de_default")]
    pub text: String,
    #[serde(default, deserialize_with = "de_default")]
    pub level: i32,
    #[serde(rename = "text_length", default, deserialize_with = "de_default")]
    pub text_length: i64,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct QuoteData {
    #[serde(default, deserialize_with = "de_default")]
    pub text: String,
    #[serde(default, deserialize_with = "de_default")]
    pub caption: String,
    #[serde(default, deserialize_with = "de_default")]
    pub alignment: String,
    #[serde(rename = "text_length", default, deserialize_with = "de_default")]
    pub text_length: i64,
    #[serde(rename = "caption_length", default, deserialize_with = "de_default")]
    pub caption_length: i64,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ListData {
    #[serde(default, deserialize_with = "de_default")]
    pub style: String,
    #[serde(default, deserialize_with = "de_default")]
    pub items: Vec<String>,
    #[serde(rename = "item_count", default, deserialize_with = "de_default")]
    pub item_count: i64,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct MediaFile {
    #[serde(default, deserialize_with = "de_default")]
    pub id: String,
    #[serde(default, deserialize_with = "de_default")]
    pub hash: String,
    #[serde(default, deserialize_with = "de_default")]
    pub url: String,
    #[serde(default, deserialize_with = "de_default")]
    pub width: i32,
    #[serde(default, deserialize_with = "de_default")]
    pub height: i32,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct MediaData {
    #[serde(default, deserialize_with = "de_default")]
    pub items: Vec<MediaFile>,
    #[serde(rename = "item_count", default, deserialize_with = "de_default")]
    pub item_count: i64,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct EmbedData {
    #[serde(default, deserialize_with = "de_default")]
    pub hash: String,
    #[serde(default, deserialize_with = "de_default")]
    pub url: String,
    #[serde(default, deserialize_with = "de_default")]
    pub service: String,
    #[serde(
        rename = "siteName",
        alias = "site_name",
        default,
        deserialize_with = "de_default"
    )]
    pub site_name: String,
    #[serde(default, deserialize_with = "de_default")]
    pub title: String,
    #[serde(default, deserialize_with = "de_default")]
    pub description: String,
    #[serde(default, deserialize_with = "de_default")]
    pub width: i32,
    #[serde(default, deserialize_with = "de_default")]
    pub height: i32,
    #[serde(default, deserialize_with = "de_default")]
    pub image: String,
    #[serde(default, deserialize_with = "de_default")]
    pub embed: String,
}

impl ArticleBlock {
    /// Типизированные данные блока; неизвестный тип → [`ArticleData::Unsupported`].
    #[must_use]
    pub fn typed(&self) -> ArticleData {
        match self.name.as_str() {
            "paragraph" => serde_json::from_value(self.data.clone())
                .ok()
                .map(ArticleData::Paragraph)
                .unwrap_or(ArticleData::Unsupported),
            "header" => serde_json::from_value(self.data.clone())
                .ok()
                .map(ArticleData::Header)
                .unwrap_or(ArticleData::Unsupported),
            "quote" => serde_json::from_value(self.data.clone())
                .ok()
                .map(ArticleData::Quote)
                .unwrap_or(ArticleData::Unsupported),
            "delimiter" => ArticleData::Delimiter,
            "list" => serde_json::from_value(self.data.clone())
                .ok()
                .map(ArticleData::List)
                .unwrap_or(ArticleData::Unsupported),
            "media" => serde_json::from_value(self.data.clone())
                .ok()
                .map(ArticleData::Media)
                .unwrap_or(ArticleData::Unsupported),
            "embed" => serde_json::from_value(self.data.clone())
                .ok()
                .map(ArticleData::Embed)
                .unwrap_or(ArticleData::Unsupported),
            _ => ArticleData::Unsupported,
        }
    }
}

/// Ответ `GET article/{id}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArticleResponse {
    pub code: i32,
    pub article: Option<Article>,
}
