//! Система тем оформления: встроенные светлые/тёмные палитры и генерация из текущих обоев через `matugen`.
//!
//! Важно: на системах с пользовательским `~/.config/gtk-4.0/gtk.css` (например, DMS/Matugen)
//! цвета определены с приоритетом `STYLE_PROVIDER_PRIORITY_USER` (800), из-за чего простое
//! переключение `AdwStyleManager::set_color_scheme` не меняет палитру.
//! Поэтому выбранная тема приложения подключается отдельным `CssProvider` с приоритетом
//! `USER + 1`, а режим «Системная» снимает этот провайдер, возвращая системную тему.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;

use libadwaita as adw;

/// Набор цветов GTK4/libadwaita для одной темы.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub window_bg: String,
    pub window_fg: String,
    pub view_bg: String,
    pub sidebar_bg: String,
    pub card_bg: String,
    pub headerbar_bg: String,
    pub popover_bg: String,
    pub accent_bg: String,
    pub accent_fg: String,
    pub accent_color: String,
    pub destructive_bg: String,
    pub destructive_fg: String,
}

impl ThemePalette {
    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "is_dark": self.is_dark,
            "window_bg": self.window_bg,
            "window_fg": self.window_fg,
            "view_bg": self.view_bg,
            "sidebar_bg": self.sidebar_bg,
            "card_bg": self.card_bg,
            "headerbar_bg": self.headerbar_bg,
            "popover_bg": self.popover_bg,
            "accent_bg": self.accent_bg,
            "accent_fg": self.accent_fg,
            "accent_color": self.accent_color,
            "destructive_bg": self.destructive_bg,
            "destructive_fg": self.destructive_fg,
        })
    }

    fn from_json(v: &serde_json::Value) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_owned);
        Some(Self {
            is_dark: v.get("is_dark")?.as_bool()?,
            window_bg: s("window_bg")?,
            window_fg: s("window_fg")?,
            view_bg: s("view_bg")?,
            sidebar_bg: s("sidebar_bg")?,
            card_bg: s("card_bg")?,
            headerbar_bg: s("headerbar_bg")?,
            popover_bg: s("popover_bg")?,
            accent_bg: s("accent_bg")?,
            accent_fg: s("accent_fg")?,
            accent_color: s("accent_color")?,
            destructive_bg: s("destructive_bg")?,
            destructive_fg: s("destructive_fg")?,
        })
    }
}

/// Сохранённый результат генерации `matugen` (тёмная и светлая ветки сразу).
#[derive(Debug, Clone)]
pub struct MatugenBundle {
    pub wallpaper: String,
    pub scheme: String,
    pub dark: ThemePalette,
    pub light: ThemePalette,
}

impl MatugenBundle {
    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "wallpaper": self.wallpaper,
            "scheme": self.scheme,
            "dark": self.dark.to_json(),
            "light": self.light.to_json(),
        })
    }

    fn from_json(v: &serde_json::Value) -> Option<Self> {
        Some(Self {
            wallpaper: v.get("wallpaper")?.as_str()?.to_owned(),
            scheme: v.get("scheme")?.as_str()?.to_owned(),
            dark: ThemePalette::from_json(v.get("dark")?)?,
            light: ThemePalette::from_json(v.get("light")?)?,
        })
    }
}

/// Доступные темы приложения.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AppTheme {
    #[default]
    System,
    Light,
    Dark,
    Amoled,
    CatppuccinMocha,
    Nord,
    SakuraLight,
    MatugenDark,
    MatugenLight,
}

impl AppTheme {
    pub const ALL: [Self; 9] = [
        Self::System,
        Self::Light,
        Self::Dark,
        Self::Amoled,
        Self::CatppuccinMocha,
        Self::Nord,
        Self::SakuraLight,
        Self::MatugenDark,
        Self::MatugenLight,
    ];

    #[must_use]
    pub fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            "amoled" => Self::Amoled,
            "catppuccin" | "catppuccin-mocha" => Self::CatppuccinMocha,
            "nord" => Self::Nord,
            "sakura" | "sakura-light" => Self::SakuraLight,
            "matugen" | "matugen-dark" => Self::MatugenDark,
            "matugen-light" => Self::MatugenLight,
            _ => Self::System,
        }
    }

    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Amoled => "amoled",
            Self::CatppuccinMocha => "catppuccin",
            Self::Nord => "nord",
            Self::SakuraLight => "sakura",
            Self::MatugenDark => "matugen-dark",
            Self::MatugenLight => "matugen-light",
        }
    }

    #[must_use]
    pub const fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Light,
            2 => Self::Dark,
            3 => Self::Amoled,
            4 => Self::CatppuccinMocha,
            5 => Self::Nord,
            6 => Self::SakuraLight,
            7 => Self::MatugenDark,
            8 => Self::MatugenLight,
            _ => Self::System,
        }
    }

    #[must_use]
    pub const fn as_index(self) -> u32 {
        match self {
            Self::System => 0,
            Self::Light => 1,
            Self::Dark => 2,
            Self::Amoled => 3,
            Self::CatppuccinMocha => 4,
            Self::Nord => 5,
            Self::SakuraLight => 6,
            Self::MatugenDark => 7,
            Self::MatugenLight => 8,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "Системная",
            Self::Light => "Светлая",
            Self::Dark => "Тёмная",
            Self::Amoled => "AMOLED (Чёрная)",
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::Nord => "Nord",
            Self::SakuraLight => "Sakura (Светлая)",
            Self::MatugenDark => "Matugen · Тёмная (Обои)",
            Self::MatugenLight => "Matugen · Светлая (Обои)",
        }
    }

    #[must_use]
    pub const fn is_light_preference(self) -> bool {
        matches!(self, Self::Light | Self::SakuraLight | Self::MatugenLight)
    }
}

/// Поддерживаемые схемы `matugen -t`.
pub const MATUGEN_SCHEMES: [(&str, &str); 6] = [
    ("scheme-tonal-spot", "Tonal Spot (стандарт)"),
    ("scheme-vibrant", "Vibrant (насыщенная)"),
    ("scheme-expressive", "Expressive (выразительная)"),
    ("scheme-content", "Content (под цвета обоев)"),
    ("scheme-fidelity", "Fidelity (точная)"),
    ("scheme-neutral", "Neutral (спокойная)"),
];

fn palette_light() -> ThemePalette {
    ThemePalette {
        is_dark: false,
        window_bg: "#f4f5f8".into(),
        window_fg: "#1c1e26".into(),
        view_bg: "#ffffff".into(),
        sidebar_bg: "#ebeef4".into(),
        card_bg: "#ffffff".into(),
        headerbar_bg: "#f4f5f8".into(),
        popover_bg: "#ffffff".into(),
        accent_bg: "#4f6df5".into(),
        accent_fg: "#ffffff".into(),
        accent_color: "#3d5ae0".into(),
        destructive_bg: "#d93c3c".into(),
        destructive_fg: "#ffffff".into(),
    }
}

fn palette_dark() -> ThemePalette {
    ThemePalette {
        is_dark: true,
        window_bg: "#181920".into(),
        window_fg: "#eceef4".into(),
        view_bg: "#13141a".into(),
        sidebar_bg: "#1e2029".into(),
        card_bg: "#222430".into(),
        headerbar_bg: "#181920".into(),
        popover_bg: "#242634".into(),
        accent_bg: "#7c8cff".into(),
        accent_fg: "#0e122b".into(),
        accent_color: "#98a5ff".into(),
        destructive_bg: "#e56b6f".into(),
        destructive_fg: "#2a0608".into(),
    }
}

fn palette_amoled() -> ThemePalette {
    ThemePalette {
        is_dark: true,
        window_bg: "#000000".into(),
        window_fg: "#f0f2f7".into(),
        view_bg: "#050508".into(),
        sidebar_bg: "#0a0a0f".into(),
        card_bg: "#111218".into(),
        headerbar_bg: "#000000".into(),
        popover_bg: "#14151c".into(),
        accent_bg: "#8b7cf6".into(),
        accent_fg: "#0d0824".into(),
        accent_color: "#a79bfa".into(),
        destructive_bg: "#f06565".into(),
        destructive_fg: "#260404".into(),
    }
}

fn palette_catppuccin_mocha() -> ThemePalette {
    ThemePalette {
        is_dark: true,
        window_bg: "#1e1e2e".into(),
        window_fg: "#cdd6f4".into(),
        view_bg: "#181825".into(),
        sidebar_bg: "#181825".into(),
        card_bg: "#262639".into(),
        headerbar_bg: "#1e1e2e".into(),
        popover_bg: "#2a2b3d".into(),
        accent_bg: "#cba6f7".into(),
        accent_fg: "#1e1e2e".into(),
        accent_color: "#cba6f7".into(),
        destructive_bg: "#f38ba8".into(),
        destructive_fg: "#1e1e2e".into(),
    }
}

fn palette_nord() -> ThemePalette {
    ThemePalette {
        is_dark: true,
        window_bg: "#242933".into(),
        window_fg: "#eceff4".into(),
        view_bg: "#1f242d".into(),
        sidebar_bg: "#2e3440".into(),
        card_bg: "#2e3440".into(),
        headerbar_bg: "#242933".into(),
        popover_bg: "#343b49".into(),
        accent_bg: "#88c0d0".into(),
        accent_fg: "#1a242c".into(),
        accent_color: "#88c0d0".into(),
        destructive_bg: "#a8444e".into(),
        destructive_fg: "#eceff4".into(),
    }
}

fn palette_sakura_light() -> ThemePalette {
    ThemePalette {
        is_dark: false,
        window_bg: "#fdf6f8".into(),
        window_fg: "#2a1d24".into(),
        view_bg: "#ffffff".into(),
        sidebar_bg: "#f6eaee".into(),
        card_bg: "#ffffff".into(),
        headerbar_bg: "#fdf6f8".into(),
        popover_bg: "#ffffff".into(),
        accent_bg: "#b83c69".into(),
        accent_fg: "#ffffff".into(),
        accent_color: "#a82e5a".into(),
        destructive_bg: "#c02b3a".into(),
        destructive_fg: "#ffffff".into(),
    }
}

fn is_valid_hex_color(value: &str) -> bool {
    let Some(hex) = value.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

fn safe_color<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    if is_valid_hex_color(value) {
        value
    } else {
        fallback
    }
}

/// Генерирует CSS-переопределение палитры GTK4/libadwaita.
#[must_use]
pub fn palette_css(p: &ThemePalette) -> String {
    let fb = if p.is_dark {
        palette_dark()
    } else {
        palette_light()
    };
    let (success, warning, error_fg_text, tg_color, vk_color) = if p.is_dark {
        ("#57c27a", "#f5c211", "#ff7b72", "#4fc3f7", "#7ab0ea")
    } else {
        ("#1b7f3b", "#8a5a00", "#b42318", "#0b6ea8", "#2d5d96")
    };
    let accent_bg = safe_color(&p.accent_bg, &fb.accent_bg);
    let accent_fg = safe_color(&p.accent_fg, &fb.accent_fg);
    let accent_color = safe_color(&p.accent_color, &fb.accent_color);
    let destructive_bg = safe_color(&p.destructive_bg, &fb.destructive_bg);
    let destructive_fg = safe_color(&p.destructive_fg, &fb.destructive_fg);
    let window_bg = safe_color(&p.window_bg, &fb.window_bg);
    let window_fg = safe_color(&p.window_fg, &fb.window_fg);
    let view_bg = safe_color(&p.view_bg, &fb.view_bg);
    let headerbar_bg = safe_color(&p.headerbar_bg, &fb.headerbar_bg);
    let sidebar_bg = safe_color(&p.sidebar_bg, &fb.sidebar_bg);
    let card_bg = safe_color(&p.card_bg, &fb.card_bg);
    let popover_bg = safe_color(&p.popover_bg, &fb.popover_bg);
    format!(
        "\
@define-color accent_bg_color {accent_bg};
@define-color accent_fg_color {accent_fg};
@define-color accent_color {accent_color};
@define-color destructive_bg_color {destructive_bg};
@define-color destructive_fg_color {destructive_fg};
@define-color destructive_color {error_fg_text};
@define-color error_bg_color {destructive_bg};
@define-color error_fg_color {destructive_fg};
@define-color error_color {error_fg_text};
@define-color success_color {success};
@define-color warning_color {warning};
@define-color social_tg_color {tg_color};
@define-color social_vk_color {vk_color};
@define-color window_bg_color {window_bg};
@define-color window_fg_color {window_fg};
@define-color view_bg_color {view_bg};
@define-color view_fg_color {window_fg};
@define-color headerbar_bg_color {headerbar_bg};
@define-color headerbar_fg_color {window_fg};
@define-color headerbar_backdrop_color {headerbar_bg};
@define-color sidebar_bg_color {sidebar_bg};
@define-color sidebar_fg_color {window_fg};
@define-color sidebar_backdrop_color {sidebar_bg};
@define-color secondary_sidebar_bg_color {window_bg};
@define-color secondary_sidebar_fg_color {window_fg};
@define-color card_bg_color {card_bg};
@define-color card_fg_color {window_fg};
@define-color overview_bg_color {card_bg};
@define-color overview_fg_color {window_fg};
@define-color popover_bg_color {popover_bg};
@define-color popover_fg_color {window_fg};
@define-color dialog_bg_color {window_bg};
@define-color dialog_fg_color {window_fg};
"
    )
}

fn matugen_bundle_path() -> Option<PathBuf> {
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
    Some(dir.join("anixart").join("matugen-theme.json"))
}

/// Загружает ранее сгенерированную `matugen`-тему с диска.
#[must_use]
pub fn load_matugen_bundle() -> Option<MatugenBundle> {
    let path = matugen_bundle_path()?;
    let text = std::fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    MatugenBundle::from_json(&value)
}

/// Сохраняет `matugen`-тему атомарно на диск.
pub fn save_matugen_bundle(bundle: &MatugenBundle) -> Result<(), String> {
    let path = matugen_bundle_path()
        .ok_or_else(|| "не удалось определить каталог конфигурации".to_owned())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("ошибка создания каталога: {e}"))?;
    }
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.tmp.{}.{seq}", std::process::id()));
    let json = serde_json::to_string_pretty(&bundle.to_json()).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, json).map_err(|e| format!("не удалось записать тему: {e}"))?;
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("не удалось сохранить тему: {e}"));
    }
    Ok(())
}

/// Палитра для указанной темы (для `System` возвращает `None`).
#[must_use]
pub fn palette_for(theme: AppTheme) -> Option<ThemePalette> {
    match theme {
        AppTheme::System => None,
        AppTheme::Light => Some(palette_light()),
        AppTheme::Dark => Some(palette_dark()),
        AppTheme::Amoled => Some(palette_amoled()),
        AppTheme::CatppuccinMocha => Some(palette_catppuccin_mocha()),
        AppTheme::Nord => Some(palette_nord()),
        AppTheme::SakuraLight => Some(palette_sakura_light()),
        AppTheme::MatugenDark => Some(
            load_matugen_bundle()
                .map(|b| b.dark)
                .unwrap_or_else(palette_dark),
        ),
        AppTheme::MatugenLight => Some(
            load_matugen_bundle()
                .map(|b| b.light)
                .unwrap_or_else(palette_light),
        ),
    }
}

thread_local! {
    static THEME_PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

/// Применяет тему к текущему окну GTK4/libadwaita на лету (включая корректное переключение светлой темы).
pub fn apply(theme: AppTheme) {
    let manager = adw::StyleManager::default();
    let palette = palette_for(theme);

    let scheme = match &palette {
        None => adw::ColorScheme::Default,
        Some(p) if p.is_dark => adw::ColorScheme::ForceDark,
        Some(_) => adw::ColorScheme::ForceLight,
    };
    manager.set_color_scheme(scheme);

    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };

    THEME_PROVIDER.with(|slot| {
        if let Some(old) = slot.borrow_mut().take() {
            gtk::style_context_remove_provider_for_display(&display, &old);
        }
        if let Some(p) = palette {
            let provider = gtk::CssProvider::new();
            provider.load_from_string(&palette_css(&p));
            // Приоритет USER + 1 перекрывает системный ~/.config/gtk-4.0/gtk.css (приоритет USER = 800),
            // благодаря чему светлая и встроенные темы работают даже при активном dank-colors.css.
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
            );
            *slot.borrow_mut() = Some(provider);
        }
    });
}

fn home_dir() -> Option<PathBuf> {
    std::env::var("HOME").ok().filter(|s| !s.is_empty()).map(PathBuf::from)
}

fn existing_file(path: &str) -> Option<PathBuf> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let expanded = if let Some(rest) = trimmed.strip_prefix("~/") {
        home_dir()?.join(rest)
    } else {
        PathBuf::from(trimmed)
    };
    expanded.is_file().then_some(expanded)
}

/// Пытается автоматически найти текущие обои рабочего стола (DMS, swww, hyprpaper, waypaper, nitrogen).
#[must_use]
pub fn detect_current_wallpaper() -> Option<PathBuf> {
    if let Some(home) = home_dir() {
        // 1. DankMaterialShell (DMS): ~/.local/state/dms/session.json
        let dms_session = home.join(".local/state/dms/session.json");
        if let Ok(text) = std::fs::read_to_string(&dms_session) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(path) = json
                    .get("wallpaperPath")
                    .and_then(|v| v.as_str())
                    .and_then(existing_file)
                {
                    return Some(path);
                }
                if let Some(map) = json.get("monitorWallpapers").and_then(|v| v.as_object()) {
                    for val in map.values() {
                        if let Some(path) = val.as_str().and_then(existing_file) {
                            return Some(path);
                        }
                    }
                }
            }
        }

        // 2. DMS matugen seeds cache: последний использованный файл.
        let dms_seeds = home.join(".cache/dms/matugen-seeds.json");
        if let Ok(text) = std::fs::read_to_string(&dms_seeds) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(entries) = json.get("entries").and_then(|v| v.as_object()) {
                    let best = entries
                        .iter()
                        .filter_map(|(k, v)| {
                            let path_part = k.split('|').next()?;
                            let used = v.get("used").and_then(|u| u.as_i64()).unwrap_or(0);
                            Some((used, existing_file(path_part)?))
                        })
                        .max_by_key(|(used, _)| *used);
                    if let Some((_, path)) = best {
                        return Some(path);
                    }
                }
            }
        }

        // 3. Waypaper: ~/.config/waypaper/config.ini
        let waypaper = home.join(".config/waypaper/config.ini");
        if let Ok(text) = std::fs::read_to_string(&waypaper) {
            for line in text.lines() {
                if let Some(rest) = line.trim().strip_prefix("wallpaper") {
                    if let Some((_, val)) = rest.split_once('=') {
                        if let Some(path) = existing_file(val) {
                            return Some(path);
                        }
                    }
                }
            }
        }
    }

    // 4. swww query
    if let Ok(out) = Command::new("swww").arg("query").output() {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if let Some((_, right)) = line.split_once("image:") {
                    if let Some(path) = existing_file(right) {
                        return Some(path);
                    }
                }
            }
        }
    }

    // 5. hyprctl hyprpaper listactive
    if let Ok(out) = Command::new("hyprctl")
        .args(["hyprpaper", "listactive"])
        .output()
    {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if let Some((_, right)) = line.split_once('=') {
                    if let Some(path) = existing_file(right) {
                        return Some(path);
                    }
                }
            }
        }
    }

    None
}

/// Извлекает hex-цвет из JSON вывода `matugen` (поддерживает и matugen 4.x, и 2.x/3.x).
fn extract_matugen_color(colors: &serde_json::Value, mode: &str, token: &str) -> Option<String> {
    // matugen 4.x: colors.<token>.<mode>.color
    if let Some(hex) = colors
        .get(token)
        .and_then(|t| t.get(mode))
        .and_then(|m| m.get("color"))
        .and_then(|c| c.as_str())
        .filter(|c| is_valid_hex_color(c))
    {
        return Some(hex.to_owned());
    }
    // matugen 2.x/3.x: colors.<mode>.<token>
    colors
        .get(mode)
        .and_then(|m| m.get(token))
        .and_then(|c| c.as_str())
        .filter(|c| is_valid_hex_color(c))
        .map(str::to_owned)
}

/// Преобразует JSON-вывод `matugen image --json hex --dry-run` в готовую пару тем (тёмная + светлая).
pub fn parse_matugen_json(
    json_text: &str,
    wallpaper: &str,
    scheme: &str,
) -> Result<MatugenBundle, String> {
    let root: serde_json::Value =
        serde_json::from_str(json_text).map_err(|e| format!("некорректный JSON matugen: {e}"))?;
    let colors = root
        .get("colors")
        .ok_or_else(|| "в ответе matugen отсутствует блок colors".to_owned())?;

    let build_palette = |mode: &str, is_dark: bool, fallback: ThemePalette| -> ThemePalette {
        let get = |token: &str| extract_matugen_color(colors, mode, token);
        let window_bg = get("surface_container")
            .or_else(|| get("background"))
            .unwrap_or(fallback.window_bg);
        let window_fg = get("on_surface")
            .or_else(|| get("on_background"))
            .unwrap_or(fallback.window_fg);
        let view_bg = get("surface_container_low")
            .or_else(|| get("surface"))
            .unwrap_or(fallback.view_bg);
        let sidebar_bg = if is_dark {
            get("surface_container_high").or_else(|| get("surface_container"))
        } else {
            get("surface_container_low").or_else(|| get("surface_container"))
        }
        .unwrap_or(fallback.sidebar_bg);
        let card_bg = if is_dark {
            get("surface_container_high").or_else(|| get("surface_container_highest"))
        } else {
            get("surface_container_lowest").or_else(|| get("surface_bright"))
        }
        .unwrap_or(fallback.card_bg);
        let popover_bg = if is_dark {
            get("surface_container_highest").or_else(|| get("surface_container_high"))
        } else {
            get("surface_container_lowest").or_else(|| get("surface_bright"))
        }
        .unwrap_or(fallback.popover_bg);
        let accent_bg = get("primary").unwrap_or(fallback.accent_bg);
        let accent_fg = get("on_primary").unwrap_or(fallback.accent_fg);
        let destructive_bg = get("error").unwrap_or(fallback.destructive_bg);
        let destructive_fg = get("on_error").unwrap_or(fallback.destructive_fg);

        ThemePalette {
            is_dark,
            headerbar_bg: window_bg.clone(),
            accent_color: accent_bg.clone(),
            window_bg,
            window_fg,
            view_bg,
            sidebar_bg,
            card_bg,
            popover_bg,
            accent_bg,
            accent_fg,
            destructive_bg,
            destructive_fg,
        }
    };

    Ok(MatugenBundle {
        wallpaper: wallpaper.to_owned(),
        scheme: scheme.to_owned(),
        dark: build_palette("dark", true, palette_dark()),
        light: build_palette("light", false, palette_light()),
    })
}

/// Запускает `matugen` для указанных обоев (без изменения глобальных конфигов пользователя: `--dry-run --json hex`)
/// и сохраняет сгенерированные тёмную и светлую палитры в конфиг приложения.
pub fn generate_with_matugen(wallpaper: &Path, scheme: &str) -> Result<MatugenBundle, String> {
    if !wallpaper.is_file() {
        return Err(format!("файл обоев не найден: {}", wallpaper.display()));
    }
    let valid_scheme = MATUGEN_SCHEMES
        .iter()
        .find(|(k, _)| *k == scheme)
        .map(|(k, _)| *k)
        .unwrap_or(MATUGEN_SCHEMES[0].0);
    let output = Command::new("matugen")
        .args([
            "image",
            "--source-color-index",
            "0",
            "-t",
            valid_scheme,
            "--json",
            "hex",
            "--dry-run",
            "--",
        ])
        .arg(wallpaper)
        .output()
        .map_err(|e| format!("не удалось запустить matugen (установлен ли он в PATH?): {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr.trim();
        return Err(if msg.is_empty() {
            format!("matugen завершился с кодом {}", output.status)
        } else {
            format!("matugen: {msg}")
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let bundle = parse_matugen_json(&stdout, &wallpaper.to_string_lossy(), scheme)?;
    save_matugen_bundle(&bundle)?;
    Ok(bundle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_theme_keys_and_indices() {
        for theme in AppTheme::ALL {
            assert_eq!(AppTheme::from_key(theme.as_key()), theme);
            assert_eq!(AppTheme::from_index(theme.as_index()), theme);
        }
        assert_eq!(AppTheme::from_key("unknown"), AppTheme::System);
    }

    #[test]
    fn parses_matugen_v4_and_v3_json_formats() {
        let v4 = r##"{
            "colors": {
                "surface_container": {"dark": {"color": "#111111"}, "light": {"color": "#f5f5f5"}},
                "surface_container_low": {"dark": {"color": "#0c0c0c"}, "light": {"color": "#fafafa"}},
                "surface_container_high": {"dark": {"color": "#1e1e1e"}, "light": {"color": "#e8e8e8"}},
                "surface_container_lowest": {"dark": {"color": "#050505"}, "light": {"color": "#ffffff"}},
                "on_surface": {"dark": {"color": "#eeeeee"}, "light": {"color": "#151515"}},
                "primary": {"dark": {"color": "#aabbff"}, "light": {"color": "#2244cc"}},
                "on_primary": {"dark": {"color": "#101830"}, "light": {"color": "#ffffff"}},
                "error": {"dark": {"color": "#ff8888"}, "light": {"color": "#cc2222"}},
                "on_error": {"dark": {"color": "#330000"}, "light": {"color": "#ffffff"}}
            }
        }"##;
        let bundle = parse_matugen_json(v4, "/tmp/wall.jpg", "scheme-tonal-spot").unwrap();
        assert!(bundle.dark.is_dark);
        assert!(!bundle.light.is_dark);
        assert_eq!(bundle.dark.accent_bg, "#aabbff");
        assert_eq!(bundle.light.window_bg, "#f5f5f5");
        assert_eq!(bundle.light.card_bg, "#ffffff");

        let v3 = r##"{
            "colors": {
                "dark": {"surface_container": "#121212", "on_surface": "#ffffff", "primary": "#99ccff"},
                "light": {"surface_container": "#f0f0f0", "on_surface": "#111111", "primary": "#1144aa"}
            }
        }"##;
        let bundle3 = parse_matugen_json(v3, "/tmp/w.png", "scheme-vibrant").unwrap();
        assert_eq!(bundle3.dark.accent_bg, "#99ccff");
        assert_eq!(bundle3.light.accent_bg, "#1144aa");
    }

    #[test]
    fn palette_css_defines_core_adwaita_tokens() {
        let css = palette_css(&palette_light());
        assert!(css.contains("@define-color window_bg_color #f4f5f8;"));
        assert!(css.contains("@define-color card_bg_color #ffffff;"));
        assert!(css.contains("@define-color accent_bg_color #4f6df5;"));
    }
}
