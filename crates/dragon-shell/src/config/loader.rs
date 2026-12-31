//! Shell TOML configuration loader (theme, wallpaper/background, taskbar/dock + UI scale).

use super::{
    resolve_wallpaper_path, BesBackgroundState, BesTaskbarState, BesThemeState, BES_MODE_DOCK,
    BES_MODE_FLOATING, BES_MODE_TASKBAR, BES_POS_BOTTOM, BES_POS_LEFT, BES_POS_RIGHT, BES_POS_TOP,
    BES_SIZE_LARGE, BES_SIZE_MEDIUM, BES_SIZE_SMALL,
};
use dragon_common::accent::AccentColor;
use dragon_common::config::{find_besos_config_file_stamp, parse_hex_rgb, parse_toml_kv, FileStamp};
use dragon_common::display_ipc::{load_ui_scale, resolve_ui_scale_components};
use std::fs;

/// Fast `stat()` check detecting whether `active-theme.toml`, `background.toml`, or
/// `taskbar.toml` changed (by inode, size, or nanosecond mtime) since the last load.
pub fn shell_config_stamps_changed(
    last_theme_stamp: Option<FileStamp>,
    last_bg_stamp: Option<FileStamp>,
    last_taskbar_stamp: Option<FileStamp>,
) -> bool {
    let t = find_besos_config_file_stamp("active-theme.toml").map(|(_, s)| s);
    let b = find_besos_config_file_stamp("background.toml").map(|(_, s)| s);
    let k = find_besos_config_file_stamp("taskbar.toml").map(|(_, s)| s);
    t != last_theme_stamp || b != last_bg_stamp || k != last_taskbar_stamp
}

pub fn load_shell_configs(
    force: bool,
    last_theme_stamp: &mut Option<FileStamp>,
    last_bg_stamp: &mut Option<FileStamp>,
    last_taskbar_stamp: &mut Option<FileStamp>,
) -> Option<(BesThemeState, BesBackgroundState, BesTaskbarState)> {
    let tfile = find_besos_config_file_stamp("active-theme.toml");
    let bfile = find_besos_config_file_stamp("background.toml");
    let kfile = find_besos_config_file_stamp("taskbar.toml");

    let t_stamp = tfile.as_ref().map(|(_, s)| *s);
    let b_stamp = bfile.as_ref().map(|(_, s)| *s);
    let k_stamp = kfile.as_ref().map(|(_, s)| *s);

    if !force
        && t_stamp == *last_theme_stamp
        && b_stamp == *last_bg_stamp
        && k_stamp == *last_taskbar_stamp
    {
        return None;
    }

    let mut theme = BesThemeState::light_default();
    let mut bg = BesBackgroundState::dark_default();
    let mut taskbar = BesTaskbarState::default_floating_bar();

    *last_theme_stamp = t_stamp;
    if let Some((path, _)) = tfile {
        if let Ok(content) = fs::read_to_string(path) {
            apply_theme_toml(&content, &mut theme);
        }
    }

    *last_bg_stamp = b_stamp;
    if let Some((path, _)) = bfile {
        if let Ok(content) = fs::read_to_string(path) {
            apply_background_toml(&content, &mut bg);
        }
    }

    *last_taskbar_stamp = k_stamp;
    if let Some((path, _)) = kfile {
        if let Ok(content) = fs::read_to_string(path) {
            apply_taskbar_toml(&content, &mut taskbar);
        }
    }

    // Apply fractional UI scale (125% / 150% / 175%) to taskbar & shell chrome;
    // 200% uses native Weston integer output scale = 2 (shell multiplier = 1.0).
    let (_, _, ui_mult) = resolve_ui_scale_components(load_ui_scale());
    if (ui_mult - 1.0).abs() > 0.01 {
        taskbar.scale = (taskbar.scale * ui_mult).clamp(1.0, 2.5);
        taskbar.size_px = ((taskbar.size_px as f64) * ui_mult).round().clamp(36.0, 112.0) as i32;
        taskbar.icon_px = ((taskbar.icon_px as f64) * ui_mult).round().clamp(28.0, 92.0) as i32;
    }

    Some((theme, bg, taskbar))
}

fn apply_theme_toml(content: &str, theme: &mut BesThemeState) {
    let mut explicit_accent: Option<AccentColor> = None;
    let mut accent_hex_hint: Option<String> = None;
    for (k, v) in parse_toml_kv(content) {
        match k.as_str() {
            "id" => {
                let low = v.to_ascii_lowercase();
                if low.contains("glass") {
                    theme.is_glass = true;
                }
                theme.id = match low.as_str() {
                    "besos-light" | "light" => "solid-light".to_string(),
                    "besos-dark" | "dark" => "solid-dark".to_string(),
                    _ => v,
                };
            }
            "glass" => theme.is_glass = v.eq_ignore_ascii_case("true") || v == "1",
            "surface" => {
                if v.eq_ignore_ascii_case("glass") {
                    theme.is_glass = true;
                }
            }
            "accent_color" => explicit_accent = AccentColor::from_name(&v),
            "window_color" => theme.window_bg = parse_hex_rgb(&v, theme.window_bg),
            "taskbar_color" => theme.taskbar_bg = parse_hex_rgb(&v, theme.taskbar_bg),
            "menu_color" => theme.menu_bg = parse_hex_rgb(&v, theme.menu_bg),
            "window_border" => theme.border = parse_hex_rgb(&v, theme.border),
            "taskbar_accent" => {
                theme.accent = parse_hex_rgb(&v, theme.accent);
                accent_hex_hint = Some(v);
            }
            "menu_accent" => theme.menu_accent = parse_hex_rgb(&v, theme.menu_accent),
            _ => {}
        }
    }
    theme.is_dark = theme.window_bg.luma() <= 140.0;
    theme.accent_color = explicit_accent
        .or_else(|| accent_hex_hint.as_deref().and_then(AccentColor::from_hex_hint))
        .unwrap_or(AccentColor::Teal);
}

fn apply_background_toml(content: &str, bg: &mut BesBackgroundState) {
    for (k, v) in parse_toml_kv(content) {
        match k.as_str() {
            "wallpaper" if !v.is_empty() => bg.wallpaper_path = resolve_wallpaper_path(&v),
            "color" | "background_color" => bg.color = parse_hex_rgb(&v, bg.color),
            _ => {}
        }
    }
}

fn apply_taskbar_toml(content: &str, taskbar: &mut BesTaskbarState) {
    let mut explicit_preset: Option<i32> = None;
    let mut parsed_size: i32 = 0;
    let mut parsed_icon: i32 = 0;

    for (k, v) in parse_toml_kv(content) {
        match k.as_str() {
            "mode" => {
                let low = v.trim().to_ascii_lowercase();
                taskbar.mode = match low.as_str() {
                    "dock" => BES_MODE_DOCK,
                    "taskbar" => BES_MODE_TASKBAR,
                    _ => BES_MODE_FLOATING,
                };
            }
            "position" => {
                taskbar.position = if v.eq_ignore_ascii_case("top") {
                    BES_POS_TOP
                } else if v.eq_ignore_ascii_case("left") {
                    BES_POS_LEFT
                } else if v.eq_ignore_ascii_case("right") {
                    BES_POS_RIGHT
                } else {
                    BES_POS_BOTTOM
                };
            }
            "panel_size" => {
                explicit_preset = Some(if v.eq_ignore_ascii_case("medium") {
                    BES_SIZE_MEDIUM
                } else if v.eq_ignore_ascii_case("large") {
                    BES_SIZE_LARGE
                } else {
                    BES_SIZE_SMALL
                });
            }
            "auto_hide" => taskbar.auto_hide = v.eq_ignore_ascii_case("true") || v == "1",
            "size" => parsed_size = v.parse().unwrap_or(0),
            "icon_size" => parsed_icon = v.parse().unwrap_or(0),
            "opacity" => {
                if let Ok(op) = v.parse::<f64>() {
                    if (0.2..=1.0).contains(&op) {
                        taskbar.opacity = op;
                    }
                }
            }
            "corner_radius" => taskbar.corner_radius = v.parse().unwrap_or(0),
            _ => {}
        }
    }

    if taskbar.mode == BES_MODE_FLOATING {
        taskbar.size_preset = if let Some(p) = explicit_preset {
            p
        } else if parsed_size >= 68 {
            BES_SIZE_LARGE
        } else if (34..50).contains(&parsed_size) {
            BES_SIZE_SMALL
        } else {
            BES_SIZE_MEDIUM
        };
        if taskbar.size_preset == BES_SIZE_LARGE {
            taskbar.scale = 1.5;
            taskbar.size_px = if (64..=96).contains(&parsed_size) { parsed_size } else { 72 };
            taskbar.icon_px = if parsed_icon >= 42 { parsed_icon } else { 52 };
        } else if taskbar.size_preset == BES_SIZE_MEDIUM {
            taskbar.scale = 1.25;
            taskbar.size_px = if (50..68).contains(&parsed_size) { parsed_size } else { 56 };
            taskbar.icon_px = if parsed_icon >= 32 { parsed_icon } else { 38 };
        } else {
            taskbar.scale = 1.0;
            taskbar.size_px = if (34..50).contains(&parsed_size) { parsed_size } else { 42 };
            taskbar.icon_px = if (22..=36).contains(&parsed_icon) { parsed_icon } else { 28 };
        }
        if taskbar.corner_radius <= 0 {
            taskbar.corner_radius = 14;
        }
        return;
    }

    taskbar.size_preset = if let Some(p) = explicit_preset {
        p
    } else if parsed_size > 84 {
        BES_SIZE_LARGE
    } else if (36..60).contains(&parsed_size) {
        BES_SIZE_SMALL
    } else {
        BES_SIZE_MEDIUM
    };

    if taskbar.size_preset == BES_SIZE_LARGE {
        taskbar.scale = 2.0;
        taskbar.size_px = if (85..=96).contains(&parsed_size) { parsed_size } else { 96 };
        taskbar.icon_px = if parsed_icon >= 64 { parsed_icon } else { 80 };
    } else if taskbar.size_preset == BES_SIZE_MEDIUM {
        taskbar.scale = 1.5;
        taskbar.size_px = if (60..=84).contains(&parsed_size) { parsed_size } else { 72 };
        taskbar.icon_px = if parsed_icon >= 50 { parsed_icon } else { 60 };
    } else {
        taskbar.scale = 1.0;
        taskbar.size_px = if (36..60).contains(&parsed_size) { parsed_size } else { 48 };
        taskbar.icon_px = if (28..=48).contains(&parsed_icon) { parsed_icon } else { 40 };
    }
}
