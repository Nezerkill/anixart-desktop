use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use anixart_api::endpoints::{HistoryApi, ProfileApi};
use anixart_api::models::{
    Badge, Profile, ProfileInfoResponse, ProfilePreference, Release, WatchDynamic,
};
use libadwaita as adw;

use crate::ui::style;
use crate::{images, runtime, state::AppState};

const MONTHS_SHORT: [&str; 12] = [
    "янв.", "фев.", "мар.", "апр.", "май", "июн.", "июл.", "авг.", "сен.", "окт.", "нояб.", "дек.",
];

const MONTHS_GEN: [&str; 12] = [
    "янв.", "фев.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сен.", "окт.", "нояб.", "дек.",
];

const STAT_COLORS: [(f64, f64, f64); 5] = [
    (0.34, 0.76, 0.48), // Смотрю (#57c27a)
    (0.71, 0.49, 0.86), // В планах (#b57edc)
    (0.42, 0.51, 0.84), // Просмотрено (#6c83d6)
    (0.90, 0.64, 0.24), // Отложено (#e6a23c)
    (0.85, 0.33, 0.31), // Брошено (#d9534f)
];

fn plural_ru<'a>(n: i64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let abs = n.abs() % 100;
    let last = abs % 10;
    if (11..=19).contains(&abs) {
        many
    } else if last == 1 {
        one
    } else if (2..=4).contains(&last) {
        few
    } else {
        many
    }
}

fn format_friends_count(count: i64) -> String {
    if count <= 0 {
        "Друзья".to_owned()
    } else {
        format!("{count} {}", plural_ru(count, "друг", "друга", "друзей"))
    }
}

/// В AnixArt API `watched_time` хранится в минутах.
fn format_watch_time(minutes: i64) -> String {
    if minutes <= 0 {
        return "0 мин".to_owned();
    }
    let days = minutes / (60 * 24);
    let hours = (minutes % (60 * 24)) / 60;
    let mins = minutes % 60;
    if days > 0 {
        if hours > 0 {
            format!(
                "~ {days} {} {hours} {}",
                plural_ru(days, "день", "дня", "дней"),
                plural_ru(hours, "час", "часа", "часов"),
            )
        } else {
            format!("~ {days} {}", plural_ru(days, "день", "дня", "дней"))
        }
    } else if hours > 0 {
        if mins > 0 {
            format!(
                "~ {hours} {} {mins} мин",
                plural_ru(hours, "час", "часа", "часов")
            )
        } else {
            format!("~ {hours} {}", plural_ru(hours, "час", "часа", "часов"))
        }
    } else {
        format!("{mins} мин")
    }
}

fn format_register_date(epoch: i64) -> Option<String> {
    if epoch <= 0 {
        return None;
    }
    let dt = glib::DateTime::from_unix_local(epoch).ok()?;
    let month_idx = (dt.month() - 1).clamp(0, 11) as usize;
    Some(format!(
        "{} {} {}",
        dt.day_of_month(),
        MONTHS_SHORT[month_idx],
        dt.year()
    ))
}

fn format_recent_time(epoch: i64, now_epoch: i64) -> String {
    if epoch <= 0 {
        return String::new();
    }
    let diff = now_epoch.saturating_sub(epoch);
    if (0..60).contains(&diff) {
        return format!("{} сек назад", diff.max(1));
    }
    if (60..3600).contains(&diff) {
        return format!("{} мин назад", diff / 60);
    }
    if (3600..86400).contains(&diff) {
        let h = diff / 3600;
        return format!("{h} {} назад", plural_ru(h, "час", "часа", "часов"));
    }
    glib::DateTime::from_unix_local(epoch)
        .ok()
        .map(|dt| {
            let month_idx = (dt.month() - 1).clamp(0, 11) as usize;
            format!(
                "{} {} в {:02}:{:02}",
                dt.day_of_month(),
                MONTHS_GEN[month_idx],
                dt.hour(),
                dt.minute()
            )
        })
        .unwrap_or_default()
}

fn format_dynamic_date(item: &WatchDynamic) -> String {
    if item.timestamp > 0 {
        if let Ok(dt) = glib::DateTime::from_unix_local(item.timestamp) {
            return format!("{:02}.{:02}", dt.day_of_month(), dt.month());
        }
    }
    if item.day > 0 {
        format!("{:02}", item.day)
    } else {
        "—".to_owned()
    }
}

fn social_url(prefix: &str, allowed_hosts: &[&str], raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else {
        let handle = trimmed.trim_start_matches('@').trim_start_matches('/');
        if handle.is_empty() || handle.chars().any(char::is_whitespace) {
            return None;
        }
        format!("{prefix}{handle}")
    };
    let parsed = url::Url::parse(&candidate).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    let host_ok = allowed_hosts
        .iter()
        .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")));
    host_ok.then(|| parsed.to_string())
}

fn add_social_button(
    container: &adw::WrapBox,
    label: &str,
    css_class: Option<&str>,
    url: String,
    tooltip: &str,
) {
    let btn = gtk::Button::with_label(label);
    btn.add_css_class("social-btn");
    if let Some(class) = css_class {
        btn.add_css_class(class);
    }
    btn.set_tooltip_text(Some(tooltip));
    btn.connect_clicked(move |_| {
        let _ = style::open_http_url(&url);
    });
    container.append(&btn);
}

fn build_donut_chart(counts: [i64; 5]) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(142);
    area.set_content_height(142);
    area.set_valign(gtk::Align::Center);
    area.set_halign(gtk::Align::Center);
    area.set_draw_func(move |_, cr, width, height| {
        let w = f64::from(width);
        let h = f64::from(height);
        let cx = w / 2.0;
        let cy = h / 2.0;
        let thickness = 24.0;
        let radius = (w.min(h) / 2.0 - thickness / 2.0 - 4.0).max(10.0);

        let total: i64 = counts.iter().copied().filter(|&v| v > 0).sum();
        cr.set_line_width(thickness);

        if total <= 0 {
            let dark = adw::StyleManager::default().is_dark();
            if dark {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
            } else {
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.10);
            }
            cr.arc(cx, cy, radius, 0.0, 2.0 * PI);
            let _ = cr.stroke();
            return;
        }

        let gap = 0.028;
        let non_zero = counts.iter().filter(|&&v| v > 0).count();
        let mut angle = -PI / 2.0;
        for (value, (r, g, b)) in counts.into_iter().zip(STAT_COLORS) {
            if value <= 0 {
                continue;
            }
            let sweep = (value as f64 / total as f64) * 2.0 * PI;
            let draw_sweep = if non_zero > 1 {
                (sweep - gap).max(0.02)
            } else {
                sweep
            };
            cr.set_source_rgb(r, g, b);
            cr.new_sub_path();
            cr.arc(cx, cy, radius, angle, angle + draw_sweep);
            let _ = cr.stroke();
            angle += sweep;
        }
    });
    area
}

fn draw_rounded_bar(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
    let _ = cr.fill();
}

fn build_dynamics_chart(items: Vec<WatchDynamic>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_height(215);
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_draw_func(move |_, cr, width, height| {
        let w = f64::from(width);
        let h = f64::from(height);
        if items.is_empty() || w <= 20.0 || h <= 40.0 {
            return;
        }
        let dark = adw::StyleManager::default().is_dark();
        let bar_rgba = if dark {
            (0.92, 0.92, 0.94, 0.92)
        } else {
            (0.22, 0.24, 0.30, 0.88)
        };
        let zero_rgba = if dark {
            (1.0, 1.0, 1.0, 0.15)
        } else {
            (0.0, 0.0, 0.0, 0.14)
        };
        let text_rgba = if dark {
            (0.88, 0.88, 0.90, 0.92)
        } else {
            (0.15, 0.15, 0.18, 0.90)
        };
        let dim_rgba = if dark {
            (0.70, 0.70, 0.74, 0.70)
        } else {
            (0.35, 0.35, 0.40, 0.75)
        };

        let top_pad = 26.0;
        let bottom_pad = 34.0;
        let side_pad = 12.0;
        let chart_h = (h - top_pad - bottom_pad).max(20.0);
        let baseline_y = top_pad + chart_h;

        let max_count = items.iter().map(|i| i.count).max().unwrap_or(1).max(1);
        let n = items.len() as f64;
        let slot_w = (w - side_pad * 2.0) / n;
        let bar_w = (slot_w * 0.44).clamp(12.0, 32.0);

        // Тонкая базовая линия.
        cr.set_source_rgba(dim_rgba.0, dim_rgba.1, dim_rgba.2, 0.25);
        cr.set_line_width(1.0);
        cr.move_to(side_pad, baseline_y + 1.0);
        cr.line_to(w - side_pad, baseline_y + 1.0);
        let _ = cr.stroke();

        cr.select_font_face(
            "Sans",
            gtk::cairo::FontSlant::Normal,
            gtk::cairo::FontWeight::Normal,
        );

        for (idx, item) in items.iter().enumerate() {
            let cx = side_pad + slot_w * (idx as f64 + 0.5);
            let bar_h = if item.count > 0 {
                ((item.count as f64 / max_count as f64) * chart_h).max(10.0)
            } else {
                4.0
            };
            let x = cx - bar_w / 2.0;
            let y = baseline_y - bar_h;

            if item.count > 0 {
                cr.set_source_rgba(bar_rgba.0, bar_rgba.1, bar_rgba.2, bar_rgba.3);
            } else {
                cr.set_source_rgba(zero_rgba.0, zero_rgba.1, zero_rgba.2, zero_rgba.3);
            }
            draw_rounded_bar(cr, x, y, bar_w, bar_h, 6.0);

            // Число над столбиком.
            let count_text = item.count.to_string();
            cr.set_font_size(12.0);
            if item.count > 0 {
                cr.set_source_rgba(text_rgba.0, text_rgba.1, text_rgba.2, text_rgba.3);
            } else {
                cr.set_source_rgba(dim_rgba.0, dim_rgba.1, dim_rgba.2, dim_rgba.3);
            }
            if let Ok(ext) = cr.text_extents(&count_text) {
                cr.move_to(cx - ext.width() / 2.0, y - 7.0);
                let _ = cr.show_text(&count_text);
            }

            // Дата снизу.
            let date_text = format_dynamic_date(item);
            cr.set_font_size(11.0);
            cr.set_source_rgba(dim_rgba.0, dim_rgba.1, dim_rgba.2, dim_rgba.3);
            if let Ok(ext) = cr.text_extents(&date_text) {
                cr.move_to(cx - ext.width() / 2.0, baseline_y + 20.0);
                let _ = cr.show_text(&date_text);
            }
        }
    });
    area
}

fn stat_legend_row(dot_class: &str, name: &str, count: i64) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("stat-dot");
    dot.add_css_class(dot_class);
    dot.set_valign(gtk::Align::Center);

    let title = gtk::Label::new(Some(name));
    title.set_xalign(0.0);
    title.add_css_class("dim-label");

    let value = gtk::Label::new(Some(&count.to_string()));
    value.add_css_class("heading");
    value.set_xalign(0.0);

    row.append(&dot);
    row.append(&title);
    row.append(&value);
    row
}

fn append_preference_line(container: &gtk::Box, title: &str, items: &[ProfilePreference]) {
    if items.is_empty() {
        return;
    }
    let formatted: Vec<String> = items
        .iter()
        .take(5)
        .filter(|p| !p.name.is_empty())
        .map(|p| format!("{} {:.0}%", p.name, p.percentage))
        .collect();
    if formatted.is_empty() {
        return;
    }
    let line = gtk::Label::new(None);
    line.set_markup(&format!(
        "<b>{}:</b> {}",
        glib::markup_escape_text(title),
        glib::markup_escape_text(&formatted.join(", "))
    ));
    line.set_xalign(0.0);
    line.set_wrap(true);
    container.append(&line);
}

fn build_hero_card(profile: &Profile, refresh: &gtk::Button) -> gtk::Box {
    let avatar = adw::Avatar::new(92, Some(&profile.login), true);
    if let Some(url) = profile.avatar.clone() {
        let weak = avatar.downgrade();
        images::load_texture(&url, 184, 184, move |texture| {
            if let Some(av) = weak.upgrade() {
                av.set_custom_image(Some(&texture));
            }
        });
    }
    let avatar_overlay = gtk::Overlay::new();
    avatar_overlay.set_child(Some(&avatar));
    if profile.is_online {
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.add_css_class("online-dot");
        dot.set_halign(gtk::Align::End);
        dot.set_valign(gtk::Align::End);
        dot.set_margin_end(4);
        dot.set_margin_bottom(4);
        dot.set_tooltip_text(Some("В сети"));
        avatar_overlay.add_overlay(&dot);
    }

    let name_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let login = gtk::Label::new(Some(&profile.login));
    login.add_css_class("title-1");
    login.set_xalign(0.0);
    login.set_ellipsize(gtk::pango::EllipsizeMode::End);
    name_row.append(&login);

    if let Some(badge) = &profile.badge {
        if let Some(url) = badge.icon_url() {
            let pic = gtk::Picture::new();
            pic.set_size_request(26, 26);
            pic.set_content_fit(gtk::ContentFit::Contain);
            pic.set_valign(gtk::Align::Center);
            if !badge.name.is_empty() {
                pic.set_tooltip_text(Some(&badge.name));
            }
            images::load_sized(url, &pic, 26, 26);
            name_row.append(&pic);
        }
    }
    if profile.is_verified {
        let verified = gtk::Image::from_icon_name("emblem-ok-symbolic");
        verified.set_tooltip_text(Some("Подтверждённый профиль"));
        name_row.append(&verified);
    }
    if profile.is_sponsor {
        let sponsor = gtk::Label::new(Some("Спонсор"));
        sponsor.add_css_class("vote-pill");
        sponsor.set_valign(gtk::Align::Center);
        name_row.append(&sponsor);
    }

    let center = gtk::Box::new(gtk::Orientation::Vertical, 6);
    center.set_hexpand(true);
    center.set_valign(gtk::Align::Center);
    center.append(&name_row);

    if let Some(status_text) = profile.status.as_deref().filter(|s| !s.trim().is_empty()) {
        let status_label = gtk::Label::new(Some(status_text.trim()));
        status_label.set_xalign(0.0);
        status_label.set_wrap(true);
        status_label.add_css_class("dim-label");
        center.append(&status_label);
    }

    let meta_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let level = gtk::Label::new(Some(&profile.privilege_level.to_string()));
    level.add_css_class("level-badge");
    level.set_tooltip_text(Some("Уровень привилегий"));
    meta_row.append(&level);

    if let Some(date) = format_register_date(profile.register_date) {
        let joined = gtk::Label::new(Some(&format!("• на проекте с {date}")));
        joined.add_css_class("dim-label");
        joined.set_xalign(0.0);
        meta_row.append(&joined);
    }
    center.append(&meta_row);

    if let Some(reason) = profile.ban_reason.as_deref().filter(|s| !s.is_empty()) {
        let ban = gtk::Label::new(Some(&format!("Блокировка: {reason}")));
        ban.add_css_class("error");
        ban.set_xalign(0.0);
        ban.set_wrap(true);
        center.append(&ban);
    }

    let right_col = gtk::Box::new(gtk::Orientation::Vertical, 8);
    right_col.set_valign(gtk::Align::Center);
    right_col.set_halign(gtk::Align::End);

    let top_actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    top_actions.set_halign(gtk::Align::End);
    top_actions.append(refresh);
    right_col.append(&top_actions);

    let socials = adw::WrapBox::new();
    socials.set_child_spacing(6);
    socials.set_line_spacing(6);
    socials.set_halign(gtk::Align::End);
    if let Some(url) = social_url("https://t.me/", &["t.me", "telegram.me"], &profile.tg_page) {
        add_social_button(&socials, "Telegram", Some("social-tg"), url, &profile.tg_page);
    }
    if let Some(url) = social_url("https://vk.com/", &["vk.com", "vk.ru"], &profile.vk_page) {
        add_social_button(&socials, "VK", Some("social-vk"), url, &profile.vk_page);
    }
    if !profile.discord_page.trim().is_empty() {
        let badge = gtk::Label::new(Some(&format!("Discord: {}", profile.discord_page.trim())));
        badge.add_css_class("caption");
        badge.add_css_class("dim-label");
        socials.append(&badge);
    }
    if let Some(url) = social_url(
        "https://instagram.com/",
        &["instagram.com"],
        &profile.inst_page,
    ) {
        add_social_button(&socials, "Instagram", None, url, &profile.inst_page);
    }
    if let Some(url) = social_url("https://tiktok.com/@", &["tiktok.com"], &profile.tt_page) {
        add_social_button(&socials, "TikTok", None, url, &profile.tt_page);
    }
    if socials.first_child().is_some() {
        right_col.append(&socials);
    }

    let hero = gtk::Box::new(gtk::Orientation::Horizontal, 20);
    hero.add_css_class("card");
    hero.add_css_class("profile-hero");
    hero.append(&avatar_overlay);
    hero.append(&center);
    hero.append(&right_col);
    hero
}

fn build_friends_card(profile: &Profile) -> gtk::Box {
    let left = gtk::Box::new(gtk::Orientation::Vertical, 4);
    left.set_hexpand(true);
    left.set_valign(gtk::Align::Center);

    let title = gtk::Label::new(Some(&format_friends_count(profile.friend_count)));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    left.append(&title);

    let names = if profile.friends_preview.is_empty() {
        if profile.friend_count > 0 {
            "Список друзей скрыт".to_owned()
        } else {
            "Пока никого".to_owned()
        }
    } else {
        profile
            .friends_preview
            .iter()
            .map(|f| f.login.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let subtitle = gtk::Label::new(Some(&names));
    subtitle.add_css_class("dim-label");
    subtitle.set_xalign(0.0);
    subtitle.set_ellipsize(gtk::pango::EllipsizeMode::End);
    left.append(&subtitle);

    let avatars = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    avatars.set_valign(gtk::Align::Center);
    for friend in profile.friends_preview.iter().take(6) {
        let av = adw::Avatar::new(38, Some(&friend.login), true);
        av.set_tooltip_text(Some(&friend.login));
        if let Some(url) = friend.avatar.clone() {
            let weak = av.downgrade();
            images::load_texture(&url, 76, 76, move |texture| {
                if let Some(av) = weak.upgrade() {
                    av.set_custom_image(Some(&texture));
                }
            });
        }
        avatars.append(&av);
    }

    let card = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    card.add_css_class("card");
    card.add_css_class("profile-card");
    card.append(&left);
    card.append(&avatars);
    card
}

fn build_badges_tab(badges: &[Badge]) -> gtk::Widget {
    if badges.is_empty() {
        let empty = gtk::Label::new(Some("Значков пока нет"));
        empty.add_css_class("dim-label");
        empty.set_margin_top(16);
        empty.set_margin_bottom(16);
        return empty.upcast();
    }
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(3)
        .min_children_per_line(1)
        .row_spacing(8)
        .column_spacing(8)
        .build();
    for badge in badges.iter().take(12) {
        let chip = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        chip.add_css_class("badge-chip");
        if !badge.description.is_empty() {
            chip.set_tooltip_text(Some(&badge.description));
        }
        if let Some(url) = badge.icon_url() {
            let pic = gtk::Picture::new();
            pic.set_size_request(28, 28);
            pic.set_content_fit(gtk::ContentFit::Contain);
            images::load_sized(url, &pic, 28, 28);
            chip.append(&pic);
        }
        let label = gtk::Label::new(Some(&badge.name));
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_max_width_chars(18);
        chip.append(&label);
        flow.insert(&chip, -1);
    }
    flow.upcast()
}

fn build_votes_tab(votes: &[Release], on_open: &Rc<dyn Fn(i64)>) -> gtk::Widget {
    if votes.is_empty() {
        let empty = gtk::Label::new(Some("Оценок релизов пока нет"));
        empty.add_css_class("dim-label");
        empty.set_margin_top(16);
        empty.set_margin_bottom(16);
        return empty.upcast();
    }
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list.connect_row_activated({
        let on_open = on_open.clone();
        move |_, row| {
            if let Ok(id) = row.widget_name().parse() {
                on_open(id);
            }
        }
    });
    for release in votes.iter().take(8) {
        let row = gtk::ListBoxRow::new();
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        line.set_margin_top(6);
        line.set_margin_bottom(6);
        line.set_margin_start(8);
        line.set_margin_end(8);

        let poster = gtk::Picture::new();
        poster.set_size_request(36, 50);
        poster.set_content_fit(gtk::ContentFit::Cover);
        poster.set_overflow(gtk::Overflow::Hidden);
        poster.add_css_class("poster-rounded");
        images::load_sized(&release.image, &poster, 36, 50);

        let title_text = if release.title_ru.is_empty() {
            release.title_original.as_str()
        } else {
            release.title_ru.as_str()
        };
        let title = gtk::Label::new(Some(title_text));
        title.set_xalign(0.0);
        title.set_hexpand(true);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);

        line.append(&poster);
        line.append(&title);
        if release.your_vote > 0 {
            let vote = gtk::Label::new(Some(&format!("★ {}", release.your_vote)));
            vote.add_css_class("vote-pill");
            vote.set_valign(gtk::Align::Center);
            line.append(&vote);
        }
        row.set_child(Some(&line));
        row.set_widget_name(&release.id.to_string());
        list.append(&row);
    }
    list.upcast()
}

fn build_stats_card(profile: &Profile, on_open: &Rc<dyn Fn(i64)>) -> gtk::Box {
    let tab_stats = gtk::Button::with_label("Статистика");
    tab_stats.add_css_class("flat");
    tab_stats.add_css_class("profile-tab");
    tab_stats.add_css_class("profile-tab-active");

    let tab_votes = gtk::Button::with_label("Оценки релизов");
    tab_votes.add_css_class("flat");
    tab_votes.add_css_class("profile-tab");

    let tab_badges = gtk::Button::with_label("Значки");
    tab_badges.add_css_class("flat");
    tab_badges.add_css_class("profile-tab");

    let tabs_bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    tabs_bar.append(&tab_stats);
    tabs_bar.append(&tab_votes);
    tabs_bar.append(&tab_badges);

    // Вкладка «Статистика»: 5 статусов + кольцевая диаграмма + предпочтения + итоги.
    let legend = gtk::Box::new(gtk::Orientation::Vertical, 8);
    legend.set_hexpand(true);
    legend.set_valign(gtk::Align::Center);
    legend.append(&stat_legend_row(
        "dot-watching",
        "Смотрю",
        profile.watching_count,
    ));
    legend.append(&stat_legend_row("dot-plan", "В планах", profile.plan_count));
    legend.append(&stat_legend_row(
        "dot-completed",
        "Просмотрено",
        profile.completed_count,
    ));
    legend.append(&stat_legend_row(
        "dot-hold",
        "Отложено",
        profile.hold_on_count,
    ));
    legend.append(&stat_legend_row(
        "dot-dropped",
        "Брошено",
        profile.dropped_count,
    ));

    let donut = build_donut_chart([
        profile.watching_count,
        profile.plan_count,
        profile.completed_count,
        profile.hold_on_count,
        profile.dropped_count,
    ]);

    let chart_row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    chart_row.append(&legend);
    chart_row.append(&donut);

    let stats_tab = gtk::Box::new(gtk::Orientation::Vertical, 12);
    stats_tab.append(&chart_row);

    let prefs = gtk::Box::new(gtk::Orientation::Vertical, 4);
    append_preference_line(&prefs, "Жанры", &profile.preferred_genres);
    append_preference_line(&prefs, "Аудитория", &profile.preferred_audiences);
    append_preference_line(&prefs, "Тематика", &profile.preferred_themes);
    if prefs.first_child().is_some() {
        stats_tab.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        stats_tab.append(&prefs);
    }

    stats_tab.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

    let episodes_line = gtk::Label::new(None);
    episodes_line.set_markup(&format!(
        "Просмотрено серий: <b>{}</b>",
        profile.watched_episode_count
    ));
    episodes_line.set_xalign(0.0);

    let time_line = gtk::Label::new(None);
    time_line.set_markup(&format!(
        "Время просмотра: <b>{}</b>",
        glib::markup_escape_text(&format_watch_time(profile.watched_time))
    ));
    time_line.set_xalign(0.0);

    let extra_line = gtk::Label::new(Some(&format!(
        "Избранное: {} · Коллекции: {} · Комментарии: {} · Рейтинг: {:.0}",
        profile.favorite_count,
        profile.collection_count,
        profile.comment_count,
        profile.rating_score
    )));
    extra_line.add_css_class("caption");
    extra_line.add_css_class("dim-label");
    extra_line.set_xalign(0.0);
    extra_line.set_wrap(true);

    let totals = gtk::Box::new(gtk::Orientation::Vertical, 4);
    totals.append(&episodes_line);
    totals.append(&time_line);
    totals.append(&extra_line);
    stats_tab.append(&totals);

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(120);
    stack.add_named(&stats_tab, Some("stats"));
    stack.add_named(&build_votes_tab(&profile.votes, on_open), Some("votes"));
    stack.add_named(&build_badges_tab(&profile.badges_preview), Some("badges"));
    stack.set_visible_child_name("stats");

    let all_tabs = [tab_stats.clone(), tab_votes.clone(), tab_badges.clone()];
    for (btn, name) in [
        (&tab_stats, "stats"),
        (&tab_votes, "votes"),
        (&tab_badges, "badges"),
    ] {
        let stack = stack.clone();
        let all_tabs = all_tabs.clone();
        let active_btn = btn.clone();
        btn.connect_clicked(move |_| {
            for b in &all_tabs {
                b.remove_css_class("profile-tab-active");
            }
            active_btn.add_css_class("profile-tab-active");
            stack.set_visible_child_name(name);
        });
    }

    let card = gtk::Box::new(gtk::Orientation::Vertical, 14);
    card.add_css_class("card");
    card.add_css_class("profile-card");
    card.append(&tabs_bar);
    card.append(&stack);
    card
}

fn build_dynamics_card(profile: &Profile) -> gtk::Box {
    let title = gtk::Label::new(Some("Динамика просмотра серий"));
    title.add_css_class("title-4");
    title.set_xalign(0.0);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
    card.add_css_class("card");
    card.add_css_class("profile-card");
    card.append(&title);

    if profile.watch_dynamics.is_empty() {
        let empty = gtk::Label::new(Some("Нет данных о просмотрах за последние дни"));
        empty.add_css_class("dim-label");
        empty.set_vexpand(true);
        empty.set_valign(gtk::Align::Center);
        card.append(&empty);
    } else {
        let slice_start = profile.watch_dynamics.len().saturating_sub(10);
        let items: Vec<WatchDynamic> = profile.watch_dynamics[slice_start..].to_vec();
        let total: i64 = items.iter().map(|i| i.count).sum();
        let peak = items.iter().map(|i| i.count).max().unwrap_or(0);

        card.append(&build_dynamics_chart(items));

        let summary = gtk::Label::new(Some(&format!(
            "За период: {total} {} · максимум за день: {peak}",
            plural_ru(total, "серия", "серии", "серий")
        )));
        summary.add_css_class("caption");
        summary.add_css_class("dim-label");
        summary.set_xalign(0.0);
        card.append(&summary);
    }
    card
}

fn build_recent_card(history: &[Release], on_open: &Rc<dyn Fn(i64)>) -> gtk::Box {
    let title = gtk::Label::new(Some("Просмотрено недавно"));
    title.add_css_class("title-3");
    title.set_xalign(0.0);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
    card.add_css_class("card");
    card.add_css_class("profile-card");
    card.append(&title);

    if history.is_empty() {
        let empty = gtk::Label::new(Some("История просмотров пока пуста"));
        empty.add_css_class("dim-label");
        empty.set_xalign(0.0);
        card.append(&empty);
        return card;
    }

    let now_epoch = glib::DateTime::now_local()
        .map(|dt| dt.to_unix())
        .unwrap_or(0);

    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list.connect_row_activated({
        let on_open = on_open.clone();
        move |_, row| {
            if let Ok(id) = row.widget_name().parse() {
                on_open(id);
            }
        }
    });

    for release in history.iter().take(10) {
        let row = gtk::ListBoxRow::new();
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.set_margin_top(8);
        line.set_margin_bottom(8);
        line.set_margin_start(10);
        line.set_margin_end(10);

        let poster = gtk::Picture::new();
        poster.set_size_request(48, 68);
        poster.set_content_fit(gtk::ContentFit::Cover);
        poster.set_overflow(gtk::Overflow::Hidden);
        poster.add_css_class("poster-rounded");
        images::load_sized(&release.image, &poster, 48, 68);

        let title_text = if release.title_ru.is_empty() {
            release.title_original.as_str()
        } else {
            release.title_ru.as_str()
        };
        let name_label = gtk::Label::new(Some(title_text));
        name_label.add_css_class("heading");
        name_label.set_xalign(0.0);
        name_label.set_ellipsize(gtk::pango::EllipsizeMode::End);

        let ep_part = release.last_view_episode.as_ref().map(|ep| {
            let trimmed = ep.name.trim();
            if trimmed.is_empty() {
                format!("{} серия", ep.position)
            } else {
                trimmed.to_owned()
            }
        });
        let time_part = format_recent_time(release.last_view_timestamp, now_epoch);
        let subtitle_text = match (ep_part, time_part.is_empty()) {
            (Some(ep), false) => format!("{ep} · {time_part}"),
            (Some(ep), true) => ep,
            (None, false) => time_part,
            (None, true) => format!("{} · ★ {:.1}", release.year, release.grade),
        };
        let sub_label = gtk::Label::new(Some(&subtitle_text));
        sub_label.add_css_class("caption");
        sub_label.add_css_class("dim-label");
        sub_label.set_xalign(0.0);
        sub_label.set_ellipsize(gtk::pango::EllipsizeMode::End);

        let text_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
        text_col.set_hexpand(true);
        text_col.set_valign(gtk::Align::Center);
        text_col.append(&name_label);
        text_col.append(&sub_label);

        line.append(&poster);
        line.append(&text_col);
        row.set_child(Some(&line));
        row.set_widget_name(&release.id.to_string());
        list.append(&row);
    }

    card.append(&list);
    card
}

fn build_fallback_info_card(info: &ProfileInfoResponse, refresh: &gtk::Button) -> gtk::Box {
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = gtk::Label::new(Some("Профиль"));
    title.add_css_class("title-2");
    title.set_hexpand(true);
    title.set_xalign(0.0);
    header.append(&title);
    header.append(refresh);

    let details = gtk::Label::new(Some(&format!(
        "Уровень привилегий: {} · Рейтинг: {} · Спонсор: {}",
        info.privilege_level,
        info.rating_score,
        if info.is_sponsor { "да" } else { "нет" }
    )));
    details.add_css_class("dim-label");
    details.set_xalign(0.0);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("card");
    card.add_css_class("profile-card");
    card.append(&header);
    card.append(&details);
    card
}

struct ProfileBundle {
    profile: Option<Profile>,
    info: Option<ProfileInfoResponse>,
    history: Vec<Release>,
}

/// Вкладка «Профиль» в десктопной компоновке:
/// шапка с аватаром и статусом, друзья, статистика с кольцевой диаграммой,
/// динамика просмотра серий и список «Просмотрено недавно».
pub fn page(state: &AppState, on_open: Rc<dyn Fn(i64)>) -> gtk::Widget {
    let root_box = gtk::Box::new(gtk::Orientation::Vertical, 14);
    root_box.set_margin_top(16);
    root_box.set_margin_bottom(24);
    root_box.set_margin_start(16);
    root_box.set_margin_end(16);

    let status = gtk::Label::new(Some("Загрузка профиля…"));
    status.add_css_class("dim-label");
    status.set_wrap(true);
    status.set_xalign(0.0);
    root_box.append(&status);

    let clamp = adw::Clamp::builder()
        .maximum_size(1060)
        .tightening_threshold(700)
        .child(&root_box)
        .build();
    let scroller = gtk::ScrolledWindow::builder()
        .child(&clamp)
        .vexpand(true)
        .build();

    type WeakReloadSlot = Rc<RefCell<Option<Weak<dyn Fn()>>>>;
    let load_slot: WeakReloadSlot = Rc::new(RefCell::new(None));
    let load_gen = Rc::new(Cell::new(0u64));

    let render: Rc<dyn Fn(ProfileBundle)> = Rc::new({
        let root_box = root_box.clone();
        let on_open = on_open.clone();
        let load_slot = load_slot.clone();
        move |bundle| {
            while let Some(child) = root_box.first_child() {
                root_box.remove(&child);
            }

            let refresh = gtk::Button::builder()
                .icon_name("view-refresh-symbolic")
                .tooltip_text("Обновить профиль")
                .build();
            refresh.add_css_class("flat");
            refresh.connect_clicked({
                let load_slot = load_slot.clone();
                move |_| {
                    if let Some(load) = load_slot.borrow().as_ref().and_then(Weak::upgrade) {
                        load();
                    }
                }
            });

            if let Some(profile) = &bundle.profile {
                root_box.append(&build_hero_card(profile, &refresh));
                root_box.append(&build_friends_card(profile));

                // Адаптивная сетка: 2 колонки на широком экране, 1 колонка на узком.
                let grid = gtk::FlowBox::builder()
                    .selection_mode(gtk::SelectionMode::None)
                    .min_children_per_line(1)
                    .max_children_per_line(2)
                    .row_spacing(14)
                    .column_spacing(14)
                    .homogeneous(true)
                    .build();
                grid.insert(&build_stats_card(profile, &on_open), -1);
                grid.insert(&build_dynamics_card(profile), -1);
                root_box.append(&grid);

                let history = if !profile.history.is_empty() {
                    profile.history.as_slice()
                } else {
                    bundle.history.as_slice()
                };
                root_box.append(&build_recent_card(history, &on_open));
            } else if let Some(info) = &bundle.info {
                root_box.append(&build_fallback_info_card(info, &refresh));
                if !bundle.history.is_empty() {
                    root_box.append(&build_recent_card(&bundle.history, &on_open));
                }
            } else {
                let empty = adw::StatusPage::builder()
                    .title("Профиль недоступен")
                    .description("Выполните вход, чтобы увидеть статистику и историю просмотров")
                    .icon_name("avatar-default-symbolic")
                    .build();
                root_box.append(&empty);
            }
        }
    });

    let load: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let root_box = root_box.clone();
        let render = render.clone();
        let load_gen = load_gen.clone();
        let load_slot = load_slot.clone();
        move || {
            let expected_gen = load_gen.get().wrapping_add(1);
            load_gen.set(expected_gen);
            if !state.is_authed() {
                while let Some(child) = root_box.first_child() {
                    root_box.remove(&child);
                }
                let empty = adw::StatusPage::builder()
                    .title("Войдите в аккаунт")
                    .description("Профиль, статистика и история доступны после входа")
                    .icon_name("avatar-default-symbolic")
                    .build();
                root_box.append(&empty);
                return;
            }
            let expected_epoch = state.session_epoch();
            let client = state.client();
            let profile_id = state.profile_id();
            let (sender, receiver) = async_channel::bounded(1);
            runtime::spawn(async move {
                let result = match client {
                    Ok(client) => {
                        let api = ProfileApi::new(&client);
                        let (profile, info) = match profile_id {
                            Some(id) => match api.profile(id).await {
                                Ok(response) => (response.profile, None),
                                Err(error) => {
                                    let _ = sender.send(Err(error.to_string())).await;
                                    return;
                                }
                            },
                            None => match api.info().await {
                                Ok(info) => (None, Some(info)),
                                Err(error) => {
                                    let _ = sender.send(Err(error.to_string())).await;
                                    return;
                                }
                            },
                        };
                        let need_history = profile
                            .as_ref()
                            .map(|p| p.history.is_empty())
                            .unwrap_or(true);
                        let history = if need_history {
                            HistoryApi::new(&client)
                                .history(0)
                                .await
                                .map(|r| r.content)
                                .unwrap_or_default()
                        } else {
                            Vec::new()
                        };
                        Ok(ProfileBundle {
                            profile,
                            info,
                            history,
                        })
                    }
                    Err(error) => Err(error.to_string()),
                };
                let _ = sender.send(result).await;
            });
            glib::spawn_future_local({
                let state = state.clone();
                let root_box = root_box.clone();
                let render = render.clone();
                let load_gen = load_gen.clone();
                let load_slot = load_slot.clone();
                async move {
                    let received = receiver.recv().await;
                    if load_gen.get() != expected_gen
                        || state.session_epoch() != expected_epoch
                        || !state.is_authed()
                    {
                        return;
                    }
                    match received {
                        Ok(Ok(bundle)) => {
                            if let Some(profile) = &bundle.profile {
                                state.set_profile(Some(profile.clone()));
                            }
                            render(bundle);
                        }
                        Ok(Err(message)) => {
                            while let Some(child) = root_box.first_child() {
                                root_box.remove(&child);
                            }
                            let retry = gtk::Button::with_label("Повторить");
                            retry.add_css_class("pill");
                            retry.set_halign(gtk::Align::Center);
                            retry.connect_clicked({
                                let load_slot = load_slot.clone();
                                move |_| {
                                    if let Some(load) =
                                        load_slot.borrow().as_ref().and_then(Weak::upgrade)
                                    {
                                        load();
                                    }
                                }
                            });
                            let err = adw::StatusPage::builder()
                                .title("Не удалось загрузить профиль")
                                .description(&message)
                                .icon_name("dialog-error-symbolic")
                                .child(&retry)
                                .build();
                            root_box.append(&err);
                        }
                        Err(_) => {}
                    }
                }
            });
        }
    });
    *load_slot.borrow_mut() = Some(Rc::downgrade(&load));

    scroller.connect_map(move |_| load());
    scroller.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_watch_time_from_minutes() {
        assert_eq!(format_watch_time(0), "0 мин");
        assert_eq!(format_watch_time(45), "45 мин");
        assert_eq!(format_watch_time(125), "~ 2 часа 5 мин");
        assert_eq!(format_watch_time(15 * 24 * 60 + 20 * 60), "~ 15 дней 20 часов");
    }

    #[test]
    fn formats_russian_friend_plurals() {
        assert_eq!(format_friends_count(1), "1 друг");
        assert_eq!(format_friends_count(2), "2 друга");
        assert_eq!(format_friends_count(5), "5 друзей");
        assert_eq!(format_friends_count(11), "11 друзей");
        assert_eq!(format_friends_count(21), "21 друг");
    }

    #[test]
    fn formats_relative_recent_time() {
        assert_eq!(format_recent_time(1000, 1038), "38 сек назад");
        assert_eq!(format_recent_time(1000, 1600), "10 мин назад");
        assert_eq!(format_recent_time(1000, 8200), "2 часа назад");
    }
}
