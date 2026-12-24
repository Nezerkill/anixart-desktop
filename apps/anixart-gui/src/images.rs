use gtk::prelude::*;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

use crate::runtime;

const MAX_CONCURRENT_DOWNLOADS: usize = 6;
const MAX_FULL_IMAGE_DIM: u32 = 1440;
const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_CACHE_BYTES: u64 = 256 * 1024 * 1024;

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()
            .expect("reqwest image client")
    })
}

struct DownloadPermit {
    sender: async_channel::Sender<()>,
}

impl Drop for DownloadPermit {
    fn drop(&mut self) {
        let _ = self.sender.try_send(());
    }
}

async fn acquire_download_permit() -> Option<DownloadPermit> {
    static POOL: OnceLock<(async_channel::Sender<()>, async_channel::Receiver<()>)> =
        OnceLock::new();
    let (sender, receiver) = POOL.get_or_init(|| {
        let (tx, rx) = async_channel::bounded(MAX_CONCURRENT_DOWNLOADS);
        for _ in 0..MAX_CONCURRENT_DOWNLOADS {
            let _ = tx.try_send(());
        }
        (tx, rx)
    });
    receiver.recv().await.ok()?;
    Some(DownloadPermit {
        sender: sender.clone(),
    })
}

struct DecodedRgba {
    width: i32,
    height: i32,
    data: Vec<u8>,
}

fn decode_and_resize(bytes: Vec<u8>, width: u32, height: u32) -> Option<DecodedRgba> {
    let image = image::load_from_memory(&bytes).ok()?;
    let resized = image.resize_to_fill(width, height, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(DecodedRgba {
        width: i32::try_from(w).ok()?,
        height: i32::try_from(h).ok()?,
        data: rgba.into_raw(),
    })
}

/// Декодирует изображение (включая WebP) с сохранением пропорций, ограничивая сторону `max_dim`.
/// При неудаче возвращает исходные байты для запасного декодера GTK (`gdk::Texture::from_bytes`).
fn decode_fit(bytes: Vec<u8>, max_dim: u32) -> Result<DecodedRgba, Vec<u8>> {
    let Ok(image) = image::load_from_memory(&bytes) else {
        return Err(bytes);
    };
    let fitted = if image.width() > max_dim || image.height() > max_dim {
        image.resize(max_dim, max_dim, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = fitted.to_rgba8();
    let (w, h) = rgba.dimensions();
    let (Ok(width), Ok(height)) = (i32::try_from(w), i32::try_from(h)) else {
        return Err(bytes);
    };
    Ok(DecodedRgba {
        width,
        height,
        data: rgba.into_raw(),
    })
}

fn rgba_texture(decoded: DecodedRgba) -> gtk::gdk::MemoryTexture {
    let stride = (decoded.width as usize) * 4;
    let bytes = glib::Bytes::from_owned(decoded.data);
    gtk::gdk::MemoryTexture::new(
        decoded.width,
        decoded.height,
        gtk::gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        stride,
    )
}

/// Стабильное детерминированное имя файла кеша для URL (SHA-256).
#[must_use]
pub fn cache_file_name(url: &str) -> String {
    let digest = Sha256::digest(url.as_bytes());
    let mut hex = String::with_capacity(36);
    for byte in &digest[..16] {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex.push_str(".img");
    hex
}

fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var("XDG_CACHE_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .filter(|s| !s.is_empty())
                .map(|home| PathBuf::from(home).join(".cache"))
        })?;
    Some(base.join("anixart").join("images"))
}

fn cache_path(url: &str) -> Option<PathBuf> {
    Some(cache_dir()?.join(cache_file_name(url)))
}

/// Фоновая LRU-очистка дискового кеша изображений (лимит 256 МБ) и уборка старых `.tmp`.
pub fn prune_cache_async() {
    let Some(dir) = cache_dir() else {
        return;
    };
    runtime::spawn(async move {
        let _ = tokio::task::spawn_blocking(move || {
            let Ok(read_dir) = std::fs::read_dir(&dir) else {
                return;
            };
            let mut entries: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
            let mut total = 0u64;
            for entry in read_dir.flatten() {
                let path = entry.path();
                let Ok(meta) = entry.metadata() else { continue };
                if !meta.is_file() {
                    continue;
                }
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.contains(".tmp.") {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                let len = meta.len();
                let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                total = total.saturating_add(len);
                entries.push((path, len, mtime));
            }
            if total <= MAX_CACHE_BYTES {
                return;
            }
            entries.sort_by_key(|(_, _, mtime)| *mtime);
            for (path, len, _) in entries {
                if total <= MAX_CACHE_BYTES {
                    break;
                }
                if std::fs::remove_file(&path).is_ok() {
                    total = total.saturating_sub(len);
                }
            }
        })
        .await;
    });
}

async fn write_cache_file(path: &std::path::Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("tmp.{}.{seq}", std::process::id()));
    let ok = tokio::fs::write(&tmp, bytes).await.is_ok()
        && tokio::fs::rename(&tmp, path).await.is_ok();
    if !ok {
        let _ = tokio::fs::remove_file(&tmp).await;
    }
}

async fn bytes_for(url: &str, path: Option<&PathBuf>) -> Option<(Vec<u8>, bool)> {
    if let Some(path) = path {
        if let Ok(bytes) = tokio::fs::read(path).await {
            if !bytes.is_empty() && bytes.len() <= MAX_IMAGE_BYTES {
                return Some((bytes, true));
            }
        }
    }
    let _permit = acquire_download_permit().await?;
    // Повторная проверка кеша на случай, если параллельная задача уже сохранила файл.
    if let Some(path) = path {
        if let Ok(bytes) = tokio::fs::read(path).await {
            if !bytes.is_empty() && bytes.len() <= MAX_IMAGE_BYTES {
                return Some((bytes, true));
            }
        }
    }
    let valid_http = url::Url::parse(url)
        .ok()
        .is_some_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some());
    if !valid_http {
        return None;
    }
    let mut response = http_client().get(url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    if response
        .content_length()
        .is_some_and(|len| len > MAX_IMAGE_BYTES as u64)
    {
        return None;
    }
    let mut buf = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if buf.len().saturating_add(chunk.len()) > MAX_IMAGE_BYTES {
            return None;
        }
        buf.extend_from_slice(&chunk);
    }
    if buf.is_empty() {
        return None;
    }
    Some((buf, false))
}

async fn fetch_decoded(
    url: String,
    path: Option<PathBuf>,
    width: u32,
    height: u32,
) -> Option<DecodedRgba> {
    let (bytes, from_cache) = bytes_for(&url, path.as_ref()).await?;
    let bytes_for_cache = (!from_cache).then(|| bytes.clone());
    let decoded = tokio::task::spawn_blocking(move || decode_and_resize(bytes, width, height))
        .await
        .ok()
        .flatten();
    match (&decoded, &path) {
        (Some(_), Some(p)) => {
            if let Some(raw) = bytes_for_cache {
                write_cache_file(p, &raw).await;
            }
        }
        (None, Some(p)) if from_cache => {
            let _ = tokio::fs::remove_file(p).await;
        }
        _ => {}
    }
    decoded
}

enum LoadedImage {
    Rgba(DecodedRgba),
    Raw(Vec<u8>),
}

/// Загружает изображение по URL (из дискового кеша или сети) и показывает его в `GtkPicture`.
/// Декодирует через крейт `image` (поддерживает WebP/JPEG/PNG даже без `webp-pixbuf-loader`),
/// с откатом на `gdk::Texture::from_bytes` для прочих форматов.
pub fn load(url: &str, picture: &gtk::Picture) {
    if url.is_empty() {
        return;
    }
    let url = url.to_owned();
    let path = cache_path(&url);
    let picture = picture.downgrade();
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let Some((bytes, from_cache)) = bytes_for(&url, path.as_ref()).await else {
            let _ = sender.send(None).await;
            return;
        };
        let bytes_for_cache = (!from_cache).then(|| bytes.clone());
        let loaded = tokio::task::spawn_blocking(move || match decode_fit(bytes, MAX_FULL_IMAGE_DIM) {
            Ok(decoded) => LoadedImage::Rgba(decoded),
            Err(raw) => LoadedImage::Raw(raw),
        })
        .await
        .ok();
        if let (Some(LoadedImage::Rgba(_)), Some(p), Some(raw)) =
            (&loaded, &path, &bytes_for_cache)
        {
            write_cache_file(p, raw).await;
        }
        let _ = sender
            .send(loaded.map(|img| (img, path, from_cache, bytes_for_cache)))
            .await;
    });
    glib::spawn_future_local(async move {
        if let Ok(Some((loaded, path, from_cache, bytes_for_cache))) = receiver.recv().await {
            let Some(picture) = picture.upgrade() else {
                return;
            };
            match loaded {
                LoadedImage::Rgba(decoded) => {
                    let texture = rgba_texture(decoded);
                    picture.set_paintable(Some(&texture));
                }
                LoadedImage::Raw(raw) => {
                    let bytes = glib::Bytes::from_owned(raw);
                    if let Ok(texture) = gtk::gdk::Texture::from_bytes(&bytes) {
                        picture.set_paintable(Some(&texture));
                        if let (Some(p), Some(raw_cache)) = (path, bytes_for_cache) {
                            runtime::spawn(async move {
                                write_cache_file(&p, &raw_cache).await;
                            });
                        }
                    } else if from_cache {
                        if let Some(p) = path {
                            runtime::spawn(async move {
                                let _ = tokio::fs::remove_file(p).await;
                            });
                        }
                    }
                }
            }
        }
    });
}

/// Загружает изображение и масштабирует его до `width`×`height` (с обрезкой краёв).
pub fn load_sized(url: &str, picture: &gtk::Picture, width: u32, height: u32) {
    if url.is_empty() {
        return;
    }
    let url = url.to_owned();
    let path = cache_path(&url);
    let picture = picture.downgrade();
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let decoded = fetch_decoded(url, path, width, height).await;
        let _ = sender.send(decoded).await;
    });
    glib::spawn_future_local(async move {
        if let Ok(Some(decoded)) = receiver.recv().await {
            let Some(picture) = picture.upgrade() else {
                return;
            };
            let texture = rgba_texture(decoded);
            picture.set_paintable(Some(&texture));
        }
    });
}

/// Загружает изображение, масштабирует и отдаёт текстуру в колбэк (например, для `AdwAvatar`).
pub fn load_texture(
    url: &str,
    width: u32,
    height: u32,
    on_ready: impl Fn(gtk::gdk::Texture) + 'static,
) {
    if url.is_empty() {
        return;
    }
    let url = url.to_owned();
    let path = cache_path(&url);
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let decoded = fetch_decoded(url, path, width, height).await;
        let _ = sender.send(decoded).await;
    });
    glib::spawn_future_local(async move {
        if let Ok(Some(decoded)) = receiver.recv().await {
            let texture = rgba_texture(decoded);
            on_ready(texture.upcast());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_names_are_stable_and_distinct() {
        assert_eq!(
            cache_file_name("https://a/1.jpg"),
            cache_file_name("https://a/1.jpg")
        );
        assert_ne!(
            cache_file_name("https://a/1.jpg"),
            cache_file_name("https://a/2.jpg")
        );
        assert!(cache_file_name("https://a/1.jpg").ends_with(".img"));
    }

    #[test]
    fn decodes_webp_and_preserves_aspect_ratio() {
        let img = image::RgbaImage::from_pixel(32, 16, image::Rgba([10, 20, 30, 255]));
        let mut webp = std::io::Cursor::new(Vec::new());
        img.write_to(&mut webp, image::ImageFormat::WebP).unwrap();

        let decoded = decode_fit(webp.into_inner(), 16).expect("WebP decode");
        assert_eq!(decoded.width, 16);
        assert_eq!(decoded.height, 8);
    }
}
