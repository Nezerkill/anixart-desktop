use std::rc::Rc;

use adw::prelude::*;
use anixart_api::models::Release;
use libadwaita as adw;

use crate::images;

const APP_CSS: &str = "
.card {
    border: 1px solid alpha(currentColor, 0.09);
    border-radius: 16px;
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.08);
}

.poster-rounded {
    border-radius: 12px;
}

.release-card {
    border-radius: 15px;
    padding: 8px;
    background-color: alpha(@card_bg_color, 0.65);
    border: 1px solid alpha(currentColor, 0.07);
    transition: background-color 160ms ease, border-color 160ms ease, box-shadow 160ms ease;
}

.release-card:hover {
    background-color: @card_bg_color;
    border-color: alpha(@accent_bg_color, 0.45);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.16);
}

.poster-scrim {
    background: linear-gradient(to top, rgba(10, 11, 16, 0.86) 0%, rgba(10, 11, 16, 0.0) 100%);
    border-bottom-left-radius: 12px;
    border-bottom-right-radius: 12px;
    padding: 18px 8px 6px 8px;
}

.poster-scrim-label {
    color: rgba(255, 255, 255, 0.94);
    font-weight: 600;
    font-size: 0.78em;
}

.rating-overlay {
    background-color: rgba(14, 15, 22, 0.84);
    color: #f6d32d;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 8px;
    padding: 2px 7px;
    font-weight: 700;
    font-size: 0.78em;
}

.ep-overlay {
    background-color: rgba(14, 15, 22, 0.82);
    color: #ffffff;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 8px;
    padding: 2px 7px;
    font-weight: 600;
    font-size: 0.75em;
}

.segmented-bar {
    background-color: alpha(currentColor, 0.06);
    border: 1px solid alpha(currentColor, 0.08);
    border-radius: 13px;
    padding: 4px;
}

.segmented-btn {
    border-radius: 9px;
    padding: 6px 15px;
    font-weight: 500;
    transition: background-color 140ms ease, color 140ms ease;
}

.segmented-btn:hover {
    background-color: alpha(currentColor, 0.07);
}

.segmented-btn-active {
    background-color: alpha(@accent_bg_color, 0.22);
    color: @accent_color;
    font-weight: 700;
}

.feed-card {
    padding: 16px 18px;
    border-radius: 16px;
    transition: border-color 150ms ease, box-shadow 150ms ease;
}

.feed-card:hover {
    border-color: alpha(@accent_bg_color, 0.28);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.12);
}

.feed-media {
    border-radius: 12px;
}

.release-hero {
    padding: 22px 24px;
    border-radius: 18px;
    background: linear-gradient(135deg, alpha(@accent_bg_color, 0.14), alpha(@card_bg_color, 0.98) 52%);
    border: 1px solid alpha(@accent_bg_color, 0.18);
}

.profile-hero {
    padding: 22px 24px;
    border-radius: 18px;
    background: linear-gradient(135deg, alpha(@accent_bg_color, 0.12), alpha(@card_bg_color, 0.98) 55%);
}

.profile-card {
    padding: 18px 20px;
    border-radius: 16px;
}

.sidebar-profile-btn {
    margin: 8px 10px 10px 10px;
    padding: 8px 10px;
    border-radius: 12px;
    background-color: alpha(currentColor, 0.05);
    border: 1px solid alpha(currentColor, 0.07);
    transition: background-color 150ms ease, border-color 150ms ease;
}

.sidebar-profile-btn:hover {
    background-color: alpha(@accent_bg_color, 0.14);
    border-color: alpha(@accent_bg_color, 0.30);
}

.login-card {
    padding: 28px 30px;
    border-radius: 20px;
    background: linear-gradient(160deg, alpha(@accent_bg_color, 0.10), @card_bg_color 48%);
    border: 1px solid alpha(currentColor, 0.10);
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.20);
}

.player-top-bar {
    background: linear-gradient(to bottom, rgba(8, 9, 14, 0.88), rgba(8, 9, 14, 0.0));
    padding: 14px 18px 44px 18px;
    color: #ffffff;
}

.player-bottom-bar {
    background: linear-gradient(to top, rgba(8, 9, 14, 0.92), rgba(8, 9, 14, 0.0));
    padding: 48px 18px 14px 18px;
    color: #ffffff;
}

.player-bottom-bar-pip {
    background: linear-gradient(to top, rgba(8, 9, 14, 0.90), rgba(8, 9, 14, 0.0));
    padding: 22px 10px 10px 10px;
    color: #ffffff;
}

.player-osd-pill {
    background-color: rgba(255, 255, 255, 0.10);
    color: #ffffff;
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 999px;
    min-height: 36px;
    min-width: 36px;
    transition: background-color 120ms ease;
}

.player-osd-pill:hover {
    background-color: rgba(255, 255, 255, 0.22);
}

.player-osd-pill-active {
    background-color: alpha(@accent_bg_color, 0.85);
    color: @accent_fg_color;
    border-color: @accent_bg_color;
}

.player-play-btn {
    background-color: @accent_bg_color;
    color: @accent_fg_color;
    border-radius: 999px;
    min-height: 44px;
    min-width: 44px;
}

.player-play-btn:hover {
    filter: brightness(1.08);
}

.player-time-pill {
    font-family: monospace;
    font-size: 0.86em;
    color: rgba(255, 255, 255, 0.90);
}

.online-dot {
    min-width: 14px;
    min-height: 14px;
    border-radius: 999px;
    background-color: #3ddc84;
    border: 2px solid @card_bg_color;
}

.level-badge {
    border: 1.5px solid @success_color;
    color: @success_color;
    border-radius: 6px;
    padding: 1px 8px;
    font-weight: 700;
    font-size: 0.85em;
}

.stat-dot {
    min-width: 10px;
    min-height: 10px;
    border-radius: 999px;
}

.dot-watching { background-color: #57c27a; }
.dot-plan { background-color: #b57edc; }
.dot-completed { background-color: #6c83d6; }
.dot-hold { background-color: #e6a23c; }
.dot-dropped { background-color: #d9534f; }

.social-btn {
    border-radius: 10px;
    padding: 5px 12px;
}

.social-tg {
    border: 1.5px solid @social_tg_color;
    color: @social_tg_color;
}

.social-vk {
    border: 1.5px solid @social_vk_color;
    color: @social_vk_color;
}

.notif-badge {
    background-color: @accent_bg_color;
    color: @accent_fg_color;
    border-radius: 999px;
    padding: 1px 7px;
    font-size: 0.78em;
    font-weight: 700;
}

.profile-tab {
    border-radius: 10px;
    padding: 6px 14px;
}

.profile-tab-active {
    background-color: alpha(currentColor, 0.14);
    font-weight: 700;
}

.badge-chip {
    padding: 8px 10px;
    border-radius: 12px;
    background-color: alpha(currentColor, 0.05);
}

.vote-pill {
    background-color: alpha(@warning_color, 0.16);
    color: @warning_color;
    border-radius: 999px;
    padding: 2px 9px;
    font-weight: 700;
    font-size: 0.85em;
}

.sub-pill {
    background-color: alpha(@success_color, 0.15);
    color: @success_color;
    border-radius: 999px;
    padding: 2px 10px;
    font-weight: 600;
    font-size: 0.80em;
}

.meta-pill {
    background-color: alpha(currentColor, 0.08);
    border-radius: 999px;
    padding: 2px 9px;
    font-size: 0.80em;
}

.navigation-sidebar row {
    border-radius: 11px;
    margin: 2px 8px;
    transition: background-color 140ms ease;
}

.navigation-sidebar row:selected {
    background-color: alpha(@accent_bg_color, 0.20);
    color: @accent_color;
    font-weight: 600;
}

.genre-chip {
    background-color: alpha(currentColor, 0.08);
    border-radius: 999px;
    padding: 3px 10px;
    font-size: 0.82em;
}

.episode-tile {
    border-radius: 10px;
    padding: 8px 12px;
    background-color: alpha(currentColor, 0.06);
    border: 1px solid alpha(currentColor, 0.08);
    transition: background-color 140ms ease, border-color 140ms ease;
}

.episode-tile:hover {
    background-color: alpha(@accent_bg_color, 0.16);
    border-color: alpha(@accent_bg_color, 0.45);
}

.episode-tile-watched {
    opacity: 0.62;
}

.episode-tile-row {
    border-radius: 10px;
    background-color: alpha(currentColor, 0.06);
    border: 1px solid alpha(currentColor, 0.08);
    transition: background-color 140ms ease, border-color 140ms ease;
}

.episode-tile-row:hover {
    background-color: alpha(@accent_bg_color, 0.14);
    border-color: alpha(@accent_bg_color, 0.40);
}

.episode-tile-main {
    border-radius: 9px 0 0 9px;
    padding: 8px 6px 8px 12px;
    background-color: transparent;
    border: none;
}

.episode-dl-btn {
    border-radius: 0 9px 9px 0;
    padding: 6px 8px;
    min-width: 32px;
    background-color: transparent;
    border-left: 1px solid alpha(currentColor, 0.07);
}

.episode-dl-done {
    color: @success_color;
}

.download-done-label {
    color: @success_color;
}

.player-overlay popover.background,
.player-overlay popover > contents,
.player-overlay popover > arrow {
    box-shadow: none;
    filter: none;
}

.player-status-info {
    color: rgba(255, 255, 255, 0.90);
}

.grid-card {
    padding: 14px;
    border-radius: 14px;
    transition: border-color 150ms ease, background-color 150ms ease;
}

.grid-card:hover {
    border-color: alpha(currentColor, 0.20);
    background-color: alpha(currentColor, 0.04);
}

.collection-banner {
    background: linear-gradient(135deg, alpha(@accent_bg_color, 0.24), alpha(currentColor, 0.06));
    border-radius: 10px;
}

.dev-hud {
    background-color: rgba(12, 13, 18, 0.78);
    color: #e6edf3;
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 10px;
    padding: 10px 14px;
    font-family: monospace;
    font-size: 0.84em;
}

.comment-card {
    padding: 14px 16px;
    border-radius: 14px;
}

.comment-reply {
    border-left: 2px solid alpha(currentColor, 0.16);
    padding-left: 14px;
    margin-top: 8px;
}

.comment-vote-btn {
    min-height: 28px;
    min-width: 28px;
    padding: 2px 6px;
    border-radius: 8px;
}

.comment-vote-up-active {
    color: @success_color;
    background-color: alpha(@success_color, 0.15);
}

.comment-vote-down-active {
    color: @error_color;
    background-color: alpha(@error_color, 0.15);
}

.comment-spoiler-btn {
    background-color: alpha(currentColor, 0.06);
    border: 1px dashed alpha(currentColor, 0.22);
    border-radius: 10px;
    padding: 8px 12px;
}

.comment-reply-banner {
    background-color: alpha(@accent_bg_color, 0.12);
    border-radius: 10px;
    padding: 6px 12px;
}
";

/// Регистрирует глобальные CSS-стили приложения (приоритет USER + 1 поверх dank-colors.css).
pub fn install() {
    if let Some(display) = gtk::gdk::Display::default() {
        let provider = gtk::CssProvider::new();
        let fallback_tokens = "\
@define-color success_color #2ec27e;
@define-color warning_color #e5a50a;
@define-color error_color #e01b24;
@define-color social_tg_color #2aabee;
@define-color social_vk_color #5181b8;
";
        provider.load_from_string(&format!("{fallback_tokens}{APP_CSS}"));
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
    }
}

/// Безопасно открывает внешний `http://` или `https://` URL через `xdg-open`.
pub fn open_http_url(url: &str) -> Result<(), String> {
    let parsed = url::Url::parse(url.trim()).map_err(|_| "Некорректная ссылка".to_owned())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("Открытие разрешено только для http/https ссылок".to_owned());
    }
    std::process::Command::new("xdg-open")
        .arg(parsed.as_str())
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Не удалось открыть браузер: {err}"))
}

/// Безопасно открывает локальный каталог в файловом менеджере через `file://` URI.
pub fn open_local_dir(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .map_err(|err| format!("Не удалось открыть каталог: {err}"))?;
    let canonical = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let uri = url::Url::from_directory_path(&canonical)
        .map_err(|()| "Некорректный путь к каталогу".to_owned())?;
    std::process::Command::new("xdg-open")
        .arg(uri.as_str())
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Не удалось открыть папку: {err}"))
}

/// Показывает диалог подтверждения перед деструктивным или массовым действием.
pub fn confirm_destructive(
    anchor: &impl IsA<gtk::Widget>,
    heading: &str,
    body: &str,
    confirm_label: &str,
    destructive: bool,
    on_confirm: impl Fn() + 'static,
) {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .default_response("cancel")
        .close_response("cancel")
        .build();
    dialog.add_response("cancel", "Отмена");
    dialog.add_response("confirm", confirm_label);
    if destructive {
        dialog.set_response_appearance("confirm", adw::ResponseAppearance::Destructive);
    } else {
        dialog.set_response_appearance("confirm", adw::ResponseAppearance::Suggested);
    }
    dialog.connect_response(Some("confirm"), move |_, _| on_confirm());
    let parent = anchor.root().and_downcast::<gtk::Window>();
    dialog.present(parent.as_ref());
}

/// Единая постер-карточка релиза для Главной и Закладок.
pub fn release_poster_card(release: &Release, on_open: &Rc<dyn Fn(i64)>) -> gtk::Widget {
    let picture = gtk::Picture::new();
    picture.set_size_request(164, 232);
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_overflow(gtk::Overflow::Hidden);
    picture.add_css_class("poster-rounded");
    images::load_sized(&release.image, &picture, 240, 340);

    let poster_overlay = gtk::Overlay::new();
    poster_overlay.set_child(Some(&picture));

    if release.grade > 0.0 {
        let rating = gtk::Label::new(Some(&format!("★ {:.1}", release.grade)));
        rating.add_css_class("rating-overlay");
        rating.set_halign(gtk::Align::End);
        rating.set_valign(gtk::Align::Start);
        rating.set_margin_top(6);
        rating.set_margin_end(6);
        poster_overlay.add_overlay(&rating);
    }

    let ep_badge_text = match (release.episodes_released, release.episodes_total) {
        (Some(rel), Some(tot)) if rel > 0 && tot > 0 => Some(format!("{rel}/{tot} эп.")),
        (Some(rel), _) if rel > 0 => Some(format!("{rel} эп.")),
        (_, Some(tot)) if tot > 0 => Some(format!("{tot} эп.")),
        _ => None,
    };
    if let Some(ep_text) = ep_badge_text {
        let ep_badge = gtk::Label::new(Some(&ep_text));
        ep_badge.add_css_class("ep-overlay");
        ep_badge.set_halign(gtk::Align::Start);
        ep_badge.set_valign(gtk::Align::Start);
        ep_badge.set_margin_top(6);
        ep_badge.set_margin_start(6);
        poster_overlay.add_overlay(&ep_badge);
    }

    let bottom_meta = {
        let mut parts = Vec::new();
        if !release.year.is_empty() {
            parts.push(release.year.as_str());
        }
        if let Some(st) = release.status.as_ref().filter(|s| !s.name.is_empty()) {
            parts.push(st.name.as_str());
        }
        parts.join(" · ")
    };
    if !bottom_meta.is_empty() {
        let scrim = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        scrim.add_css_class("poster-scrim");
        scrim.set_valign(gtk::Align::End);
        let meta = gtk::Label::new(Some(&bottom_meta));
        meta.add_css_class("poster-scrim-label");
        meta.set_xalign(0.0);
        meta.set_ellipsize(gtk::pango::EllipsizeMode::End);
        scrim.append(&meta);
        poster_overlay.add_overlay(&scrim);
    }

    let name = if release.title_ru.is_empty() {
        release.title_original.as_str()
    } else {
        release.title_ru.as_str()
    };
    let title = gtk::Label::new(Some(name));
    title.set_xalign(0.0);
    title.set_wrap(true);
    title.set_lines(2);
    title.set_max_width_chars(18);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.add_css_class("heading");
    title.set_margin_top(4);
    title.set_margin_start(2);
    title.set_margin_end(2);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
    card.append(&poster_overlay);
    card.append(&title);

    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.add_css_class("release-card");
    button.set_tooltip_text(Some(name));
    button.set_child(Some(&card));
    let id = release.id;
    let on_open = on_open.clone();
    button.connect_clicked(move |_| on_open(id));
    button.upcast()
}

/// Оборачивает содержимое вложенной страницы в `AdwToolbarView` с `HeaderBar` и `AdwClamp`,
/// чтобы `AdwNavigationView` автоматически показывал кнопку «Назад» и заголовок.
pub fn detail_page(title: &str, content: &impl IsA<gtk::Widget>) -> adw::NavigationPage {
    let clamp = adw::Clamp::builder()
        .maximum_size(1000)
        .tightening_threshold(650)
        .child(content)
        .build();
    let scroller = gtk::ScrolledWindow::builder()
        .child(&clamp)
        .vexpand(true)
        .build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&scroller));
    adw::NavigationPage::builder()
        .title(title)
        .child(&toolbar)
        .build()
}

/// Компактный центрированный переключатель вкладок для `gtk::Stack`.
pub fn segmented_switcher(stack: &gtk::Stack, tabs: &[(&str, &str)]) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    bar.add_css_class("segmented-bar");
    bar.set_halign(gtk::Align::Center);

    let mut buttons: Vec<(gtk::Button, String)> = Vec::with_capacity(tabs.len());
    for (index, (name, title)) in tabs.iter().enumerate() {
        let btn = gtk::Button::with_label(title);
        btn.add_css_class("flat");
        btn.add_css_class("segmented-btn");
        if index == 0 {
            btn.add_css_class("segmented-btn-active");
        }
        bar.append(&btn);
        buttons.push((btn, (*name).to_owned()));
    }

    let all_buttons: Vec<(gtk::Button, String)> = buttons.clone();
    for (btn, name) in buttons {
        let stack = stack.clone();
        btn.connect_clicked(move |_| {
            stack.set_visible_child_name(&name);
        });
    }

    stack.connect_visible_child_name_notify(move |st| {
        let visible = st.visible_child_name();
        for (btn, name) in &all_buttons {
            if visible.as_deref() == Some(name.as_str()) {
                btn.add_css_class("segmented-btn-active");
            } else {
                btn.remove_css_class("segmented-btn-active");
            }
        }
    });

    bar
}

fn decode_entity(entity: &str) -> Option<char> {
    if let Some(hex) = entity
        .strip_prefix("#x")
        .or_else(|| entity.strip_prefix("#X"))
    {
        return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
    }
    if let Some(dec) = entity.strip_prefix('#') {
        return dec.parse::<u32>().ok().and_then(char::from_u32);
    }
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        "mdash" => Some('—'),
        "ndash" => Some('–'),
        "laquo" => Some('«'),
        "raquo" => Some('»'),
        "hellip" => Some('…'),
        _ => None,
    }
}

/// Убирает HTML-теги из текста постов/статей AnixArt и декодирует HTML-сущности (включая эмодзи `&#x1f35c;`).
#[must_use]
pub fn clean_html(input: &str) -> String {
    let mut no_tags = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '<'
            && chars
                .peek()
                .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!'))
        {
            let mut tag = String::new();
            let mut closed = false;
            for next in chars.by_ref() {
                if next == '>' {
                    closed = true;
                    break;
                }
                tag.push(next);
                if tag.len() >= 256 {
                    break;
                }
            }
            if !closed {
                no_tags.push('<');
                no_tags.push_str(&tag);
            } else {
                let lower = tag.trim().to_ascii_lowercase();
                if lower.starts_with("br") || lower == "/p" || lower == "/div" {
                    no_tags.push('\n');
                }
            }
        } else {
            no_tags.push(ch);
        }
    }

    let mut decoded = String::with_capacity(no_tags.len());
    let mut idx = 0;
    let bytes = no_tags.as_bytes();
    while idx < bytes.len() {
        if bytes[idx] == b'&' {
            if let Some(rel_end) = no_tags[idx + 1..].find(';') {
                if rel_end > 0 && rel_end <= 12 {
                    let entity = &no_tags[idx + 1..idx + 1 + rel_end];
                    if let Some(ch) = decode_entity(entity) {
                        decoded.push(ch);
                        idx += rel_end + 2;
                        continue;
                    }
                }
            }
        }
        let ch = no_tags[idx..].chars().next().unwrap();
        decoded.push(ch);
        idx += ch.len_utf8();
    }

    // Убираем лишние пустые строки подряд.
    let mut out = String::with_capacity(decoded.len());
    let mut blank_run = 0u8;
    for line in decoded.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            blank_run = blank_run.saturating_add(1);
            if blank_run == 1 && !out.is_empty() {
                out.push('\n');
            }
        } else {
            blank_run = 0;
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(trimmed);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_anixart_feed_html_and_emoji_entities() {
        let raw = r#"&#x1f35c;Рамен со вкусом Аниме: Глава 7&#x1f642;<br><b>&#34;<a href="https://anixart-app.com/release/14316">Мастера Меча</a>&#34;</b>"#;
        let cleaned = clean_html(raw);
        assert_eq!(
            cleaned,
            "🍜Рамен со вкусом Аниме: Глава 7🙂\n\"Мастера Меча\""
        );
    }

    #[test]
    fn keeps_plain_text_and_angle_brackets_without_tags() {
        assert_eq!(clean_html("a &lt; b &amp; c"), "a < b & c");
        assert_eq!(clean_html("Просто текст"), "Просто текст");
    }
}
