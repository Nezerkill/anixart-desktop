use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// `~/.config/anixart/config.json` (или `$XDG_CONFIG_HOME`).
fn config_path() -> Option<PathBuf> {
    let dir = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .filter(|s| !s.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        })?;
    Some(dir.join("anixart").join("config.json"))
}

fn read_config() -> serde_json::Value {
    let Some(path) = config_path() else {
        return serde_json::json!({});
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return serde_json::json!({});
    };
    match serde_json::from_str(&text) {
        Ok(val) => val,
        Err(_) => {
            // Сохраняем копию повреждённого файла, чтобы следующая запись не стёрла его бесследно.
            let backup = path.with_extension("json.corrupt.bak");
            if !backup.exists() {
                let _ = std::fs::copy(&path, &backup);
            }
            serde_json::json!({})
        }
    }
}

fn write_config(value: &serde_json::Value) {
    let Some(path) = config_path() else {
        return;
    };
    let Ok(content) = serde_json::to_string_pretty(value) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.tmp.{}.{seq}", std::process::id()));
    let write_ok = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, &path)?;
        Ok(())
    })()
    .is_ok();
    if !write_ok {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Загружает сохранённую тему (`"system"`, `"light"`, `"dark"`, `"amoled"`, `"catppuccin"`, `"nord"`, `"sakura"`, `"matugen-dark"`, `"matugen-light"`).
pub fn load_theme() -> Option<String> {
    read_config()
        .get("theme")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// Сохраняет выбранную тему.
pub fn save_theme(theme: &str) {
    let mut value = read_config();
    value["theme"] = serde_json::json!(theme);
    write_config(&value);
}

/// Загружает схему `matugen` (например, `"scheme-tonal-spot"`).
pub fn load_matugen_scheme() -> Option<String> {
    read_config()
        .get("matugen_scheme")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// Сохраняет схему `matugen`.
pub fn save_matugen_scheme(scheme: &str) {
    let mut value = read_config();
    value["matugen_scheme"] = serde_json::json!(scheme);
    write_config(&value);
}

/// Загружает сохранённый режим апскейлинга (`"off"`, `"1080p"`, `"2k"`, `"4k"`).
pub fn load_upscale() -> Option<String> {
    read_config()
        .get("upscale")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// Сохраняет режим апскейлинга.
pub fn save_upscale(mode: &str) {
    let mut value = read_config();
    value["upscale"] = serde_json::json!(mode);
    write_config(&value);
}

/// Загружает настройку удаления бандинга (`deband`).
pub fn load_deband() -> Option<bool> {
    read_config().get("deband").and_then(serde_json::Value::as_bool)
}

/// Сохраняет настройку удаления бандинга (`deband`).
pub fn save_deband(enabled: bool) {
    let mut value = read_config();
    value["deband"] = serde_json::json!(enabled);
    write_config(&value);
}

/// Загружает настройку оверлея статистики разработчика.
pub fn load_dev_overlay() -> Option<bool> {
    read_config()
        .get("dev_overlay")
        .and_then(serde_json::Value::as_bool)
}

/// Сохраняет настройку оверлея статистики разработчика.
pub fn save_dev_overlay(enabled: bool) {
    let mut value = read_config();
    value["dev_overlay"] = serde_json::json!(enabled);
    write_config(&value);
}

/// Загружает сохранённый базовый URL.
pub fn load_base_url() -> Option<String> {
    read_config()
        .get("base_url")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// Сохраняет базовый URL.
pub fn save_base_url(base_url: &str) {
    let mut value = read_config();
    value["base_url"] = serde_json::json!(base_url);
    write_config(&value);
}

/// Загружает id вошедшего профиля.
pub fn load_profile_id() -> Option<i64> {
    read_config()
        .get("profile_id")
        .and_then(serde_json::Value::as_i64)
}

/// Удаляет id вошедшего профиля.
pub fn clear_profile_id() {
    let mut value = read_config();
    if let Some(object) = value.as_object_mut() {
        object.remove("profile_id");
    }
    write_config(&value);
}

/// Сохраняет id вошедшего профиля.
pub fn save_profile_id(id: i64) {
    let mut value = read_config();
    value["profile_id"] = serde_json::json!(id);
    write_config(&value);
}

/// Папка загрузок по умолчанию: `$XDG_VIDEOS_DIR/AnixArt` или `~/Videos/AnixArt`.
pub fn default_download_dir() -> PathBuf {
    if let Some(dir) = std::env::var("XDG_VIDEOS_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
    {
        return dir.join("AnixArt");
    }
    let home = std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    if let Some(home) = &home {
        // Пробуем прочитать XDG_VIDEOS_DIR из ~/.config/user-dirs.dirs.
        let user_dirs = std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("user-dirs.dirs");
        if let Ok(content) = std::fs::read_to_string(user_dirs) {
            for line in content.lines() {
                let line = line.trim();
                if let Some(rest) = line.strip_prefix("XDG_VIDEOS_DIR=") {
                    let raw = rest.trim().trim_matches('"');
                    if let Some(sub) = raw.strip_prefix("$HOME/") {
                        return home.join(sub).join("AnixArt");
                    } else if raw.starts_with('/') {
                        return PathBuf::from(raw).join("AnixArt");
                    }
                }
            }
        }
        return home.join("Videos").join("AnixArt");
    }
    PathBuf::from("AnixArt-Downloads")
}

/// Загружает сохранённую папку загрузок.
pub fn load_download_dir() -> Option<PathBuf> {
    read_config()
        .get("download_dir")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
}

/// Сохраняет папку загрузок.
pub fn save_download_dir(path: &std::path::Path) {
    let mut value = read_config();
    value["download_dir"] = serde_json::json!(path.to_string_lossy().as_ref());
    write_config(&value);
}

/// Загружает предпочитаемое качество скачивания (`"best"`, `"1080p"`, `"720p"`, `"480p"`, `"360p"`).
pub fn load_download_quality() -> Option<String> {
    read_config()
        .get("download_quality")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// Сохраняет предпочитаемое качество скачивания.
pub fn save_download_quality(quality: &str) {
    let mut value = read_config();
    value["download_quality"] = serde_json::json!(quality);
    write_config(&value);
}
