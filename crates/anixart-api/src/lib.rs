//! Клиент API AnixArt.
//!
//! Слои:
//! - [`client`] — HTTP-клиент, базовый URL, заголовки, передача токена;
//! - [`models`] — serde-модели (конверты, auth-DTO, доменные сущности);
//! - [`endpoints`] — типизированные методы поверх HTTP-клиента.

pub mod client;
pub mod endpoints;
pub mod error;
pub mod models;
pub mod store;

pub use client::{ApiClient, DEFAULT_BASE_URL};
pub use error::ApiError;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
