use thiserror::Error;

/// Единый тип ошибки API-слоя.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("сетевая ошибка: {0}")]
    Http(#[from] reqwest::Error),

    #[error("HTTP {status}: {body}")]
    Status { status: u16, body: String },

    #[error("ошибка API, код {code}")]
    Api { code: i32, body: serde_json::Value },

    #[error("некорректное поле code: {0}")]
    InvalidCode(serde_json::Value),

    #[error("требуется авторизация: нет токена")]
    Unauthorized,

    #[error("ошибка JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("некорректный URL: {0}")]
    Url(#[from] url::ParseError),

    #[error("ошибка ввода-вывода: {0}")]
    Io(#[from] std::io::Error),
}
