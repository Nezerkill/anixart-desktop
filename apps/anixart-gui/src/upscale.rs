//! Апскейлинг аниме для AMD GPU (Mesa / RDNA) через GLSL-шейдеры `libmpv`.
//!
//! 3-проходный пайплайн реального времени:
//! 1. Anime Line Deblur — восстановление размытых контуров по градиенту яркости.
//! 2. AMD FSR-style Edge-Adaptive 12-tap Upscaler — направленный апскейл до 1080p / 2K / 4K
//!    с сохранением исходных пропорций и anti-ringing.
//! 3. AMD FidelityFX CAS — контрастно-адаптивная резкость без ореолов.

use std::path::{Path, PathBuf};

/// Целевой режим апскейлинга видео.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UpscaleMode {
    #[default]
    Off,
    Fhd1080,
    Qhd1440,
    Uhd2160,
}

impl UpscaleMode {
    pub const ALL: [Self; 4] = [Self::Off, Self::Fhd1080, Self::Qhd1440, Self::Uhd2160];

    #[must_use]
    pub fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "1080p" | "1080" | "fhd" => Self::Fhd1080,
            "2k" | "1440p" | "1440" | "qhd" => Self::Qhd1440,
            "4k" | "2160p" | "2160" | "uhd" => Self::Uhd2160,
            _ => Self::Off,
        }
    }

    #[must_use]
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Fhd1080 => "1080p",
            Self::Qhd1440 => "2k",
            Self::Uhd2160 => "4k",
        }
    }

    #[must_use]
    pub const fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Fhd1080,
            2 => Self::Qhd1440,
            3 => Self::Uhd2160,
            _ => Self::Off,
        }
    }

    #[must_use]
    pub const fn as_index(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Fhd1080 => 1,
            Self::Qhd1440 => 2,
            Self::Uhd2160 => 3,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Выкл",
            Self::Fhd1080 => "1080p (Full HD)",
            Self::Qhd1440 => "2K (1440p)",
            Self::Uhd2160 => "4K (2160p)",
        }
    }

    #[must_use]
    pub const fn player_label(self) -> &'static str {
        match self {
            Self::Off => "Апскейл: Выкл",
            Self::Fhd1080 => "Апскейл: 1080p",
            Self::Qhd1440 => "Апскейл: 2K",
            Self::Uhd2160 => "Апскейл: 4K",
        }
    }

    #[must_use]
    pub const fn target_height(self) -> Option<u32> {
        match self {
            Self::Off => None,
            Self::Fhd1080 => Some(1080),
            Self::Qhd1440 => Some(1440),
            Self::Uhd2160 => Some(2160),
        }
    }
}

/// Проход 1: восстановление размытых линий аниме по градиенту яркости с anti-ringing.
fn anime_deblur_shader(target_h: u32) -> String {
    format!(
        r#"//!DESC AnixArt Anime Line Deblur (AMD GPU)
//!HOOK MAIN
//!BIND HOOKED
//!WHEN MAIN.h {target_h} <

float luma(vec3 c) {{
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}}

vec4 hook() {{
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

    // Градиент Собеля для выделения контуров аниме (игнорируем плоский шум сжатия).
    float gx = (l_tr + 2.0 * l_mr + l_br) - (l_tl + 2.0 * l_ml + l_bl);
    float gy = (l_bl + 2.0 * l_bc + l_br) - (l_tl + 2.0 * l_tc + l_tr);
    float grad = length(vec2(gx, gy));
    float edge_mask = smoothstep(0.04, 0.20, grad);

    vec3 avg = (tc + ml + mr + bc) * 0.25;
    vec3 min_c = min(center.rgb, min(min(tc, bc), min(ml, mr)));
    vec3 max_c = max(center.rgb, max(max(tc, bc), max(ml, mr)));

    // Мягкое усиление чёткости контуров и подтягивание тёмных линий аниме.
    vec3 detail = center.rgb - avg;
    vec3 sharpened = center.rgb + detail * (0.42 * edge_mask);
    float dark_line = clamp((l_mc - min(min(l_tc, l_bc), min(l_ml, l_mr))) * 2.0, 0.0, 1.0);
    sharpened = mix(sharpened, min_c, 0.10 * edge_mask * dark_line);

    vec3 out_rgb = clamp(sharpened, min_c, max_c);
    return vec4(out_rgb, center.a);
}}
"#
    )
}

/// Проход 2: AMD FSR-подобный направленный 12-tap апскейлер до целевой высоты (1080 / 1440 / 2160)
/// с точным сохранением исходного соотношения сторон и защитой от ореолов.
fn amd_fsr_upscale_shader(target_h: u32) -> String {
    format!(
        r#"//!DESC AnixArt AMD Edge-Adaptive Upscaler ({target_h}p)
//!HOOK MAIN
//!BIND HOOKED
//!WHEN MAIN.h {target_h} <
//!WIDTH MAIN.w {target_h} * MAIN.h /
//!HEIGHT {target_h}

float luma(vec3 c) {{
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}}

// Быстрая аппроксимация 2-дольного Lanczos-ядра в стиле AMD FSR EASU.
float fsr_weight(vec2 d, vec2 dir, vec2 scale, float lobe) {{
    vec2 rot = vec2(d.x * dir.x + d.y * dir.y, -d.x * dir.y + d.y * dir.x);
    vec2 s = rot * scale;
    float d2 = min(dot(s, s), 4.0);
    float w1 = 0.4 * d2 - 1.0;
    float w2 = lobe * d2 - 1.0;
    w1 *= w1;
    w2 *= w2;
    return (1.5625 * w1 - 0.5625) * w2;
}}

void accumulate_dir(
    inout vec2 dir,
    inout float len,
    float w,
    float lb, float ld, float le, float lf, float lh
) {{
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
}}

vec4 hook() {{
    vec2 pp = HOOKED_pos * HOOKED_size - 0.5;
    vec2 fp = floor(pp);
    vec2 f = pp - fp;
    vec2 base = (fp + 0.5) * HOOKED_pt;

    // 12-tap окрестность AMD FSR EASU:
    //     b c
    //   e f g h
    //   i j k l
    //     n o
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
    if (dir_r < 1e-6) {{
        dir = vec2(1.0, 0.0);
    }} else {{
        dir *= inversesqrt(dir_r);
    }}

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
}}
"#
    )
}

/// Проход 3: AMD FidelityFX CAS (Contrast Adaptive Sharpening).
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

    // Сила CAS ~0.45: деликатная резкость под линии аниме без перешарпа.
    float sharpness = 0.45;
    float peak = -1.0 / mix(8.0, 5.0, sharpness);
    float amp = clamp(min(mn, 1.0 - mx) / max(mx, 1e-5), 0.0, 1.0);
    float w = sqrt(amp) * peak;

    vec3 out_rgb = clamp((e + w * (b + d + f + h)) / (1.0 + 4.0 * w), 0.0, 1.0);
    return vec4(out_rgb, center.a);
}
"#;

fn shader_dir() -> Option<PathBuf> {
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
    Some(base.join("anixart").join("shaders"))
}

fn write_shader(dir: &Path, name: &str, source: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("не удалось создать каталог шейдеров: {e}"))?;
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

/// Генерирует шейдеры на диске и возвращает список путей для опции `glsl-shaders` в `libmpv`.
pub fn shader_paths_for(mode: UpscaleMode) -> Result<Vec<PathBuf>, String> {
    let Some(target_h) = mode.target_height() else {
        return Ok(Vec::new());
    };
    let dir = shader_dir().ok_or_else(|| "не удалось определить каталог кеша шейдеров".to_owned())?;
    let p1 = write_shader(
        &dir,
        &format!("anixart_anime_deblur_{target_h}_v1.glsl"),
        &anime_deblur_shader(target_h),
    )?;
    let p2 = write_shader(
        &dir,
        &format!("anixart_amd_fsr_{target_h}_v1.glsl"),
        &amd_fsr_upscale_shader(target_h),
    )?;
    let p3 = write_shader(&dir, "anixart_amd_cas_v1.glsl", AMD_CAS_SHADER)?;
    Ok(vec![p1, p2, p3])
}

/// Строка для `mpv` свойства `glsl-shaders` (разделитель `:` на Unix).
pub fn glsl_shaders_value(mode: UpscaleMode) -> Result<String, String> {
    let paths = shader_paths_for(mode)?;
    let joined = paths
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(":");
    Ok(joined)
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
        assert_eq!(UpscaleMode::from_key("1440p"), UpscaleMode::Qhd1440);
        assert_eq!(UpscaleMode::from_key("2160p"), UpscaleMode::Uhd2160);
        assert_eq!(UpscaleMode::from_key("unknown"), UpscaleMode::Off);
    }

    #[test]
    fn generated_shaders_contain_valid_mpv_directives() {
        for target in [1080, 1440, 2160] {
            let deblur = anime_deblur_shader(target);
            assert!(deblur.contains("//!HOOK MAIN"));
            assert!(deblur.contains(&format!("//!WHEN MAIN.h {target} <")));

            let fsr = amd_fsr_upscale_shader(target);
            assert!(fsr.contains(&format!("//!WIDTH MAIN.w {target} * MAIN.h /")));
            assert!(fsr.contains(&format!("//!HEIGHT {target}")));
        }
        assert!(AMD_CAS_SHADER.contains("//!HOOK MAIN"));
    }

    #[test]
    fn shader_paths_materialize_to_disk() {
        assert!(shader_paths_for(UpscaleMode::Off).unwrap().is_empty());
        let paths = shader_paths_for(UpscaleMode::Uhd2160).unwrap();
        assert_eq!(paths.len(), 3);
        for path in &paths {
            assert!(path.exists(), "shader file missing: {}", path.display());
        }
    }
}
