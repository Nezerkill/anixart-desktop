use std::path::PathBuf;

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
    config_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| serde_json::json!({}))
}

fn write_config(value: &serde_json::Value) {
    let Some(path) = config_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    let content = serde_json::to_string_pretty(value).unwrap_or_default();
    if std::fs::write(&tmp, content).is_ok() && std::fs::rename(&tmp, &path).is_err() {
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
