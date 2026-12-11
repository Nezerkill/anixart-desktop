use gtk::prelude::*;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use crate::runtime;

/// Стабильное имя файла кеша для URL.
#[must_use]
pub fn cache_file_name(url: &str) -> String {
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    format!("{:016x}.img", hasher.finish())
}

fn cache_path(url: &str) -> Option<PathBuf> {
    let base = if let Ok(cache) = std::env::var("XDG_CACHE_HOME") {
        if cache.is_empty() {
            return None;
        }
        PathBuf::from(cache)
    } else {
        PathBuf::from(std::env::var("HOME").ok()?).join(".cache")
    };
    Some(
        base.join("anixart")
            .join("images")
            .join(cache_file_name(url)),
    )
}

async fn bytes_for(url: &str, path: Option<PathBuf>) -> Option<Vec<u8>> {
    if let Some(path) = &path {
        if let Ok(bytes) = tokio::fs::read(path).await {
            return Some(bytes);
        }
    }
    let response = reqwest::get(url).await.ok()?;
    let bytes = response.bytes().await.ok()?;
    if let Some(path) = &path {
        if let Some(parent) = path.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }
        let _ = tokio::fs::write(path, &bytes).await;
    }
    Some(bytes.to_vec())
}

/// Загружает изображение по URL (из дискового кеша или сети) и показывает его в `GtkPicture`.
pub fn load(url: &str, picture: &gtk::Picture) {
    if url.is_empty() {
        return;
    }
    let url = url.to_owned();
    let path = cache_path(&url);
    let picture = picture.clone();
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let bytes = bytes_for(&url, path).await;
        let _ = sender.send(bytes).await;
    });
    glib::spawn_future_local(async move {
        if let Ok(Some(bytes)) = receiver.recv().await {
            let bytes = glib::Bytes::from(bytes.as_slice());
            if let Ok(texture) = gtk::gdk::Texture::from_bytes(&bytes) {
                picture.set_paintable(Some(&texture));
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
    let picture = picture.clone();
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let bytes = bytes_for(&url, path).await;
        let _ = sender.send(bytes).await;
    });
    glib::spawn_future_local(async move {
        if let Ok(Some(bytes)) = receiver.recv().await {
            let Ok(image) = image::load_from_memory(&bytes) else {
                return;
            };
            let resized =
                image.resize_to_fill(width, height, image::imageops::FilterType::Lanczos3);
            let rgba = resized.to_rgba8();
            let (w, h) = rgba.dimensions();
            let bytes = glib::Bytes::from(rgba.as_raw());
            let texture = gtk::gdk::MemoryTexture::new(
                w as i32,
                h as i32,
                gtk::gdk::MemoryFormat::R8g8b8a8,
                &bytes,
                (w * 4) as usize,
            );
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
        let bytes = bytes_for(&url, path).await;
        let _ = sender.send(bytes).await;
    });
    glib::spawn_future_local(async move {
        if let Ok(Some(bytes)) = receiver.recv().await {
            let Ok(image) = image::load_from_memory(&bytes) else {
                return;
            };
            let resized =
                image.resize_to_fill(width, height, image::imageops::FilterType::Lanczos3);
            let rgba = resized.to_rgba8();
            let (w, h) = rgba.dimensions();
            let bytes = glib::Bytes::from(rgba.as_raw());
            let texture = gtk::gdk::MemoryTexture::new(
                w as i32,
                h as i32,
                gtk::gdk::MemoryFormat::R8g8b8a8,
                &bytes,
                (w * 4) as usize,
            );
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
}
