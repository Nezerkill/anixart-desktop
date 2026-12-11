use std::path::PathBuf;

/// `~/.config/anixart/config.json` (или `$XDG_CONFIG_HOME`).
fn config_path() -> Option<PathBuf> {
    let dir = if let Ok(config) = std::env::var("XDG_CONFIG_HOME") {
        if config.is_empty() {
            return None;
        }
        PathBuf::from(config)
    } else {
        PathBuf::from(std::env::var("HOME").ok()?).join(".config")
    };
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
    let _ = std::fs::write(
        path,
        serde_json::to_string_pretty(value).unwrap_or_default(),
    );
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
