//! Апскейлинг аниме в реальном времени для AMD GPU (Mesa / RDNA) через GLSL-шейдеры `libmpv`.
//!
//! Поддерживает:
//! - Официальные нейросетевые CNN-шейдеры **Anime4K v4** (через `ANIXART_ANIME4K_DIR` из `pkgs.anime4k`
//!   или локальные директории шейдеров):
//!   - Mode A (Быстрый): восстановление чётких линий + 2x CNN.
//!   - Mode A+A (Качество HQ): двойное CNN-восстановление и 2x/4x апскейл с суперсэмплингом.
//!   - Mode B+B (Мягкий HQ): бережное восстановление без перешарпа (для старого аниме).
//!   - Mode C+A (Денойз HQ): подавление шума/артефактов сжатия стримов + апскейл.
//! - Встроенный лёгкий 3-проходный пайплайн **AMD FSR + CAS** (также используется как фолбэк,
//!   если файлы Anime4K v4 недоступны).

use std::path::{Path, PathBuf};

/// Пресет апскейлинга видео.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UpscaleMode {
    #[default]
    Off,
    Anime4kFast,
    Anime4kHq,
    Anime4kSoft,
    Anime4kDenoise,
    AmdFsrCas,
}

/// Разрешённый набор GLSL-шейдеров и метаданные бэкенда для HUD/статуса.
#[derive(Debug, Clone)]
pub struct ResolvedUpscale {
    pub paths: Vec<PathBuf>,
    pub backend: &'static str,
}

impl ResolvedUpscale {
    #[must_use]
    pub fn mpv_glsl_shaders(&self) -> String {
        self.paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(":")
    }
}

impl UpscaleMode {
    pub const ALL: [Self; 6] = [
        Self::Off,
        Self::Anime4kFast,
        Self::Anime4kHq,
        Self::Anime4kSoft,
        Self::Anime4kDenoise,
        Self::AmdFsrCas,
    ];

    /// Разбирает сохранённый ключ конфига (с обратной совместимостью со старыми `1080p`/`2k`/`4k`).
    #[must_use]
    pub fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "anime4k-fast" | "anime4k_fast" | "1080p" | "1080" | "fhd" => Self::Anime4kFast,
            "anime4k-hq" | "anime4k_hq" | "2k" | "1440p" | "1440" | "qhd" | "4k" | "2160p"
            | "2160" | "uhd" => Self::Anime4kHq,
            "anime4k-soft" | "anime4k_soft" => Self::Anime4kSoft,
            "anime4k-denoise" | "anime4k_denoise" => Self::Anime4kDenoise,
            "fsr" | "amd-fsr" | "fsr-cas" => Self::AmdFsrCas,
            _ => Self::Off,
        }
    }

    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Anime4kFast => "anime4k-fast",
            Self::Anime4kHq => "anime4k-hq",
            Self::Anime4kSoft => "anime4k-soft",
            Self::Anime4kDenoise => "anime4k-denoise",
            Self::AmdFsrCas => "fsr-cas",
        }
    }

    #[must_use]
    pub const fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Anime4kFast,
            2 => Self::Anime4kHq,
            3 => Self::Anime4kSoft,
            4 => Self::Anime4kDenoise,
            5 => Self::AmdFsrCas,
            _ => Self::Off,
        }
    }

    #[must_use]
    pub const fn as_index(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Anime4kFast => 1,
            Self::Anime4kHq => 2,
            Self::Anime4kSoft => 3,
            Self::Anime4kDenoise => 4,
            Self::AmdFsrCas => 5,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Выкл",
            Self::Anime4kFast => "Anime4K Быстрый (Mode A)",
            Self::Anime4kHq => "Anime4K Качество (Mode A+A HQ)",
            Self::Anime4kSoft => "Anime4K Мягкий (Mode B+B HQ)",
            Self::Anime4kDenoise => "Anime4K Денойз (Mode C+A HQ)",
            Self::AmdFsrCas => "AMD FSR + CAS (Лёгкий)",
        }
    }

    #[must_use]
    pub const fn player_label(self) -> &'static str {
        match self {
            Self::Off => "Апскейл: Выкл",
            Self::Anime4kFast => "Anime4K: Быстрый",
            Self::Anime4kHq => "Anime4K: Качество",
            Self::Anime4kSoft => "Anime4K: Мягкий",
            Self::Anime4kDenoise => "Anime4K: Денойз",
            Self::AmdFsrCas => "AMD FSR + CAS",
        }
    }

    /// Официальные цепочки Anime4K v4 для пресета.
    #[must_use]
    pub const fn anime4k_files(self) -> &'static [&'static str] {
        match self {
            Self::Anime4kFast => &[
                "Anime4K_Clamp_Highlights.glsl",
                "Anime4K_Restore_CNN_M.glsl",
                "Anime4K_Upscale_CNN_x2_M.glsl",
                "Anime4K_AutoDownscalePre_x2.glsl",
                "Anime4K_AutoDownscalePre_x4.glsl",
                "Anime4K_Upscale_CNN_x2_S.glsl",
            ],
            Self::Anime4kHq => &[
                "Anime4K_Clamp_Highlights.glsl",
                "Anime4K_Restore_CNN_VL.glsl",
                "Anime4K_Upscale_CNN_x2_VL.glsl",
                "Anime4K_AutoDownscalePre_x2.glsl",
                "Anime4K_AutoDownscalePre_x4.glsl",
                "Anime4K_Restore_CNN_M.glsl",
                "Anime4K_Upscale_CNN_x2_M.glsl",
            ],
            Self::Anime4kSoft => &[
                "Anime4K_Clamp_Highlights.glsl",
                "Anime4K_Restore_CNN_Soft_VL.glsl",
                "Anime4K_Upscale_CNN_x2_VL.glsl",
                "Anime4K_AutoDownscalePre_x2.glsl",
                "Anime4K_AutoDownscalePre_x4.glsl",
                "Anime4K_Restore_CNN_Soft_M.glsl",
                "Anime4K_Upscale_CNN_x2_M.glsl",
            ],
            Self::Anime4kDenoise => &[
                "Anime4K_Clamp_Highlights.glsl",
                "Anime4K_Upscale_Denoise_CNN_x2_VL.glsl",
                "Anime4K_AutoDownscalePre_x2.glsl",
                "Anime4K_AutoDownscalePre_x4.glsl",
                "Anime4K_Restore_CNN_M.glsl",
                "Anime4K_Upscale_CNN_x2_M.glsl",
            ],
            Self::Off | Self::AmdFsrCas => &[],
        }
    }
}

/// Проход 1 (встроенный лёгкий пайплайн): восстановление размытых линий аниме по градиенту яркости.
const ANIME_DEBLUR_SHADER: &str = r#"//!DESC AnixArt Anime Line Deblur (AMD GPU)
//!HOOK MAIN
//!BIND HOOKED

float luma(vec3 c) {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

vec4 hook() {
    vec4 center = HOOKED_texOff(vec2(0.0, 0.0));
    vec3 tl = HOOKED_texOff(vec2(-1.0, -1.0)).rgb;
    vec3 tc = HOOKED_texOff(vec2( 0.0, -1.0)).rgb;
    vec3 tr = HOOKED_texOff(vec2( 1.0, -1.0)).rgb;
    vec3 ml = HOOKED_texOff(vec2(-1.0,  0.0)).rgb;
    vec3 mr = HOOKED_texOff(vec2( 1.0,  0.0)).rgb;
    vec3 bl = HOOKED_texOff(vec2(-1.0,  1.0)).rgb;
    vec3 bc = HOOKED_texOff(vec2( 0.0,  1.0)).rgb;
    vec3 br = HOOKED_texOff(vec2( 1.0,  1.0)).rgb;

    float l_tl = luma(tl);
    float l_tc = luma(tc);
    float l_tr = luma(tr);
    float l_ml = luma(ml);
    float l_mc = luma(center.rgb);
    float l_mr = luma(mr);
    float l_bl = luma(bl);
    float l_bc = luma(bc);
    float l_br = luma(br);

    // Градиент Собеля для выделения контуров аниме (отсекаем слабый шум сжатия).
    float gx = (l_tr + 2.0 * l_mr + l_br) - (l_tl + 2.0 * l_ml + l_bl);
    float gy = (l_bl + 2.0 * l_bc + l_br) - (l_tl + 2.0 * l_tc + l_tr);
    float grad = length(vec2(gx, gy));
    float edge_mask = smoothstep(0.05, 0.22, grad);

    vec3 avg = (tc + ml + mr + bc) * 0.25;
    vec3 min_c = min(center.rgb, min(min(tc, bc), min(ml, mr)));
    vec3 max_c = max(center.rgb, max(max(tc, bc), max(ml, mr)));

    vec3 detail = center.rgb - avg;
    vec3 sharpened = center.rgb + detail * (0.36 * edge_mask);
    float dark_line = clamp((l_mc - min(min(l_tc, l_bc), min(l_ml, l_mr))) * 2.0, 0.0, 1.0);
    sharpened = mix(sharpened, min_c, 0.08 * edge_mask * dark_line);

    vec3 out_rgb = clamp(sharpened, min_c, max_c);
    return vec4(out_rgb, center.a);
}
"#;

/// Проход 2 (встроенный лёгкий пайплайн): AMD FSR-подобный направленный 12-tap апскейлер
/// под текущее окно/монитор (`OUTPUT.h`), если видео меньше вывода.
const AMD_FSR_UPSCALE_SHADER: &str = r#"//!DESC AnixArt AMD Edge-Adaptive Upscaler (Output-Adaptive)
//!HOOK MAIN
//!BIND HOOKED
//!WHEN OUTPUT.h MAIN.h >
//!WIDTH MAIN.w OUTPUT.h * MAIN.h /
//!HEIGHT OUTPUT.h

float luma(vec3 c) {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

// Быстрая аппроксимация 2-дольного Lanczos-ядра в стиле AMD FSR EASU.
float fsr_weight(vec2 d, vec2 dir, vec2 scale, float lobe) {
    vec2 rot = vec2(d.x * dir.x + d.y * dir.y, -d.x * dir.y + d.y * dir.x);
    vec2 s = rot * scale;
    float d2 = min(dot(s, s), 4.0);
    float w1 = 0.4 * d2 - 1.0;
    float w2 = lobe * d2 - 1.0;
    w1 *= w1;
    w2 *= w2;
    return (1.5625 * w1 - 0.5625) * w2;
}

void accumulate_dir(
    inout vec2 dir,
    inout float len,
    float w,
    float lb, float ld, float le, float lf, float lh
) {
    float gx = lf - ld;
    float gy = lh - lb;
    float ax = abs(gx);
    float ay = abs(gy);
    float denom_x = max(abs(lf - le), abs(le - ld));
    float denom_y = max(abs(lh - le), abs(le - lb));
    float lx = denom_x > 1e-5 ? clamp(ax / denom_x, 0.0, 1.0) : 0.0;
    float ly = denom_y > 1e-5 ? clamp(ay / denom_y, 0.0, 1.0) : 0.0;
    dir += vec2(gx, gy) * w;
    len += max(lx, ly) * w;
}

vec4 hook() {
    vec2 pp = HOOKED_pos * HOOKED_size - 0.5;
    vec2 fp = floor(pp);
    vec2 f = pp - fp;
    vec2 base = (fp + 0.5) * HOOKED_pt;

    vec3 b = HOOKED_tex(base + vec2( 0.0, -1.0) * HOOKED_pt).rgb;
    vec3 c = HOOKED_tex(base + vec2( 1.0, -1.0) * HOOKED_pt).rgb;
    vec3 e = HOOKED_tex(base + vec2(-1.0,  0.0) * HOOKED_pt).rgb;
    vec3 f0 = HOOKED_tex(base + vec2( 0.0,  0.0) * HOOKED_pt).rgb;
    vec3 g = HOOKED_tex(base + vec2( 1.0,  0.0) * HOOKED_pt).rgb;
    vec3 h = HOOKED_tex(base + vec2( 2.0,  0.0) * HOOKED_pt).rgb;
    vec3 i = HOOKED_tex(base + vec2(-1.0,  1.0) * HOOKED_pt).rgb;
    vec3 j = HOOKED_tex(base + vec2( 0.0,  1.0) * HOOKED_pt).rgb;
    vec3 k = HOOKED_tex(base + vec2( 1.0,  1.0) * HOOKED_pt).rgb;
    vec3 l = HOOKED_tex(base + vec2( 2.0,  1.0) * HOOKED_pt).rgb;
    vec3 n = HOOKED_tex(base + vec2( 0.0,  2.0) * HOOKED_pt).rgb;
    vec3 o = HOOKED_tex(base + vec2( 1.0,  2.0) * HOOKED_pt).rgb;

    float lb = luma(b), lc = luma(c);
    float le = luma(e), lf = luma(f0), lg = luma(g), lh = luma(h);
    float li = luma(i), lj = luma(j), lk = luma(k), ll = luma(l);
    float ln = luma(n), lo = luma(o);

    vec2 dir = vec2(0.0);
    float len = 0.0;
    accumulate_dir(dir, len, (1.0 - f.x) * (1.0 - f.y), lb, le, lf, lg, lj);
    accumulate_dir(dir, len, f.x * (1.0 - f.y),         lc, lf, lg, lh, lk);
    accumulate_dir(dir, len, (1.0 - f.x) * f.y,         lf, li, lj, lk, ln);
    accumulate_dir(dir, len, f.x * f.y,                 lg, lj, lk, ll, lo);

    float dir_r = dot(dir, dir);
    if (dir_r < 1e-6) {
        dir = vec2(1.0, 0.0);
    } else {
        dir *= inversesqrt(dir_r);
    }

    len = clamp(len * len, 0.0, 1.0);
    float stretch = 1.0 / max(abs(dir.x), abs(dir.y));
    vec2 scale = vec2(
        1.0 + (stretch - 1.0) * len,
        1.0 - 0.5 * len
    );
    float lobe = 0.5 + (0.21 - 0.5) * len;

    vec3 acc = vec3(0.0);
    float wsum = 0.0;
    float w;

    w = fsr_weight(vec2( 0.0, -1.0) - f, dir, scale, lobe); acc += b  * w; wsum += w;
    w = fsr_weight(vec2( 1.0, -1.0) - f, dir, scale, lobe); acc += c  * w; wsum += w;
    w = fsr_weight(vec2(-1.0,  0.0) - f, dir, scale, lobe); acc += e  * w; wsum += w;
    w = fsr_weight(vec2( 0.0,  0.0) - f, dir, scale, lobe); acc += f0 * w; wsum += w;
    w = fsr_weight(vec2( 1.0,  0.0) - f, dir, scale, lobe); acc += g  * w; wsum += w;
    w = fsr_weight(vec2( 2.0,  0.0) - f, dir, scale, lobe); acc += h  * w; wsum += w;
    w = fsr_weight(vec2(-1.0,  1.0) - f, dir, scale, lobe); acc += i  * w; wsum += w;
    w = fsr_weight(vec2( 0.0,  1.0) - f, dir, scale, lobe); acc += j  * w; wsum += w;
    w = fsr_weight(vec2( 1.0,  1.0) - f, dir, scale, lobe); acc += k  * w; wsum += w;
    w = fsr_weight(vec2( 2.0,  1.0) - f, dir, scale, lobe); acc += l  * w; wsum += w;
    w = fsr_weight(vec2( 0.0,  2.0) - f, dir, scale, lobe); acc += n  * w; wsum += w;
    w = fsr_weight(vec2( 1.0,  2.0) - f, dir, scale, lobe); acc += o  * w; wsum += w;

    vec3 min4 = min(min(f0, g), min(j, k));
    vec3 max4 = max(max(f0, g), max(j, k));
    vec3 color = clamp(acc / max(wsum, 1e-5), min4, max4);
    return vec4(color, 1.0);
}
"#;

/// Проход 3 (встроенный лёгкий пайплайн): AMD FidelityFX CAS (Contrast Adaptive Sharpening).
const AMD_CAS_SHADER: &str = r#"//!DESC AnixArt AMD FidelityFX CAS
//!HOOK MAIN
//!BIND HOOKED

float luma(vec3 c) {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

vec4 hook() {
    vec4 center = HOOKED_texOff(vec2(0.0, 0.0));
    vec3 b = HOOKED_texOff(vec2( 0.0, -1.0)).rgb;
    vec3 d = HOOKED_texOff(vec2(-1.0,  0.0)).rgb;
    vec3 e = center.rgb;
    vec3 f = HOOKED_texOff(vec2( 1.0,  0.0)).rgb;
    vec3 h = HOOKED_texOff(vec2( 0.0,  1.0)).rgb;

    float lb = luma(b);
    float ld = luma(d);
    float le = luma(e);
    float lf = luma(f);
    float lh = luma(h);

    float mn = min(le, min(min(lb, lh), min(ld, lf)));
    float mx = max(le, max(max(lb, lh), max(ld, lf)));

    // Умеренная сила CAS (0.38): чёткие контуры аниме без усиления артефактов сжатия.
    float sharpness = 0.38;
    float peak = -1.0 / mix(8.0, 5.0, sharpness);
    float amp = clamp(min(mn, 1.0 - mx) / max(mx, 1e-5), 0.0, 1.0);
    float w = sqrt(amp) * peak;

    vec3 out_rgb = clamp((e + w * (b + d + f + h)) / (1.0 + 4.0 * w), 0.0, 1.0);
    return vec4(out_rgb, center.a);
}
"#;

fn xdg_cache_root() -> Option<PathBuf> {
    std::env::var("XDG_CACHE_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .filter(|s| !s.is_empty())
                .map(|home| PathBuf::from(home).join(".cache"))
        })
}

fn shader_dir() -> Option<PathBuf> {
    Some(xdg_cache_root()?.join("anixart").join("shaders"))
}

/// Директория дискового кеша скомпилированных GLSL-шейдеров `libmpv` (`gpu-shader-cache-dir`).
#[must_use]
pub fn mpv_shader_cache_dir() -> Option<PathBuf> {
    let dir = xdg_cache_root()?.join("anixart").join("mpv-shader-cache");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// Ищет каталог с файлами официального Anime4K v4 (`ANIXART_ANIME4K_DIR` или стандартные пути).
#[must_use]
pub fn anime4k_dir() -> Option<PathBuf> {
    if let Ok(env_dir) = std::env::var("ANIXART_ANIME4K_DIR") {
        let trimmed = env_dir.trim();
        if !trimmed.is_empty() {
            let candidate = PathBuf::from(trimmed);
            if candidate.join("Anime4K_Clamp_Highlights.glsl").is_file() {
                return Some(candidate);
            }
        }
    }
    let mut candidates = Vec::new();
    if let Ok(data_home) = std::env::var("XDG_DATA_HOME") {
        if !data_home.trim().is_empty() {
            candidates.push(PathBuf::from(data_home).join("anixart/shaders/anime4k"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            candidates.push(PathBuf::from(home).join(".local/share/anixart/shaders/anime4k"));
        }
    }
    candidates.push(PathBuf::from("/usr/share/anime4k"));
    candidates
        .into_iter()
        .find(|dir| dir.join("Anime4K_Clamp_Highlights.glsl").is_file())
}

/// Доступны ли официальные CNN-шейдеры Anime4K v4 в текущем окружении.
#[must_use]
pub fn has_anime4k() -> bool {
    anime4k_dir().is_some()
}

fn write_shader(dir: &Path, name: &str, source: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("не удалось создать каталог шейдеров: {e}"))?;
    let path = dir.join(name);
    let needs_write = std::fs::read_to_string(&path)
        .map(|existing| existing != source)
        .unwrap_or(true);
    if needs_write {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = dir.join(format!(".{name}.tmp.{}.{n}", std::process::id()));
        if let Err(err) = std::fs::write(&tmp, source).and_then(|()| std::fs::rename(&tmp, &path)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("не удалось записать шейдер: {err}"));
        }
    }
    Ok(path)
}

fn builtin_fsr_cas_paths() -> Result<Vec<PathBuf>, String> {
    let dir = shader_dir()
        .ok_or_else(|| "не удалось определить каталог кеша шейдеров".to_owned())?;
    let p1 = write_shader(&dir, "anixart_anime_deblur_v2.glsl", ANIME_DEBLUR_SHADER)?;
    let p2 = write_shader(&dir, "anixart_amd_fsr_v2.glsl", AMD_FSR_UPSCALE_SHADER)?;
    let p3 = write_shader(&dir, "anixart_amd_cas_v2.glsl", AMD_CAS_SHADER)?;
    Ok(vec![p1, p2, p3])
}

/// Возвращает пути к GLSL-шейдерам и название активного бэкенда для выбранного пресета.
pub fn resolve_upscale(mode: UpscaleMode) -> Result<ResolvedUpscale, String> {
    if mode == UpscaleMode::Off {
        return Ok(ResolvedUpscale {
            paths: Vec::new(),
            backend: "Выкл",
        });
    }

    let wanted = mode.anime4k_files();
    if !wanted.is_empty() {
        if let Some(dir) = anime4k_dir() {
            let paths: Vec<PathBuf> = wanted.iter().map(|name| dir.join(name)).collect();
            if paths.iter().all(|p| p.is_file()) {
                return Ok(ResolvedUpscale {
                    paths,
                    backend: "Anime4K v4 CNN",
                });
            }
        }
        // Фолбэк, если запущено вне Nix-пакета без установленного anime4k.
        return Ok(ResolvedUpscale {
            paths: builtin_fsr_cas_paths()?,
            backend: "AMD FSR+CAS (фолбэк)",
        });
    }

    Ok(ResolvedUpscale {
        paths: builtin_fsr_cas_paths()?,
        backend: "AMD FSR+CAS",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_upscale_mode_keys_and_indices() {
        for mode in UpscaleMode::ALL {
            assert_eq!(UpscaleMode::from_key(mode.as_key()), mode);
            assert_eq!(UpscaleMode::from_index(mode.as_index()), mode);
        }
        // Обратная совместимость со старыми ключами config.json.
        assert_eq!(UpscaleMode::from_key("1080p"), UpscaleMode::Anime4kFast);
        assert_eq!(UpscaleMode::from_key("2k"), UpscaleMode::Anime4kHq);
        assert_eq!(UpscaleMode::from_key("4k"), UpscaleMode::Anime4kHq);
        assert_eq!(UpscaleMode::from_key("unknown"), UpscaleMode::Off);
    }

    #[test]
    fn builtin_shaders_contain_valid_mpv_directives() {
        assert!(ANIME_DEBLUR_SHADER.contains("//!HOOK MAIN"));
        assert!(AMD_FSR_UPSCALE_SHADER.contains("//!WHEN OUTPUT.h MAIN.h >"));
        assert!(AMD_FSR_UPSCALE_SHADER.contains("//!HEIGHT OUTPUT.h"));
        assert!(AMD_CAS_SHADER.contains("//!HOOK MAIN"));
    }

    #[test]
    fn resolve_upscale_materializes_builtin_and_detects_anime4k() {
        let off = resolve_upscale(UpscaleMode::Off).unwrap();
        assert!(off.paths.is_empty());

        let fsr = resolve_upscale(UpscaleMode::AmdFsrCas).unwrap();
        assert_eq!(fsr.paths.len(), 3);
        assert_eq!(fsr.backend, "AMD FSR+CAS");
        for path in &fsr.paths {
            assert!(path.is_file(), "shader file missing: {}", path.display());
        }

        for mode in [
            UpscaleMode::Anime4kFast,
            UpscaleMode::Anime4kHq,
            UpscaleMode::Anime4kSoft,
            UpscaleMode::Anime4kDenoise,
        ] {
            let resolved = resolve_upscale(mode).unwrap();
            assert!(!resolved.paths.is_empty());
            for path in &resolved.paths {
                assert!(path.is_file(), "shader file missing: {}", path.display());
            }
            if has_anime4k() {
                assert_eq!(resolved.backend, "Anime4K v4 CNN");
                assert_eq!(resolved.paths.len(), mode.anime4k_files().len());
            }
        }
    }
}
