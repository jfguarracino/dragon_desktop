//! Dragon terminal theme palette loading and minimalist ghost control/menu colors.

use dragon_common::config::{find_besos_config_file, parse_hex_rgb, parse_toml_kv, Rgb};
use std::fs;
use std::time::SystemTime;

const fn rgb_u8(r: u8, g: u8, b: u8) -> Rgb {
    Rgb::new(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0)
}

#[derive(Clone, Copy)]
pub(crate) struct TermTheme {
    pub(crate) window_bg: Rgb,
    pub(crate) header_bg: Rgb,
    pub(crate) border: Rgb,
    pub(crate) accent: Rgb,
    pub(crate) term_bg: Rgb,
    pub(crate) is_dark: bool,
    pub(crate) is_glass: bool,
}

impl TermTheme {
    pub(crate) const fn light_default() -> Self {
        Self {
            window_bg: rgb_u8(0xF4, 0xF6, 0xF9),
            header_bg: rgb_u8(0xF4, 0xF6, 0xF9),
            border: rgb_u8(0xD4, 0xDC, 0xE6),
            accent: rgb_u8(0x01, 0x4D, 0x4E),
            term_bg: rgb_u8(0x1A, 0x1F, 0x26),
            is_dark: false,
            is_glass: false,
        }
    }
}

/// High-contrast rollout context menu palette for `weston-terminal` right-click menus:
/// black text on white in Light Mode, white text on black in Dark Mode.
#[derive(Clone, Copy, Debug)]
pub struct TermMenuPalette {
    pub bg: Rgb,
    pub bg_alpha: f64,
    pub fg: Rgb,
    pub border: Rgb,
    pub border_alpha: f64,
    pub hover_bg: Rgb,
    pub hover_fg: Rgb,
}

pub fn terminal_menu_palette(is_dark: bool, is_glass: bool, accent: Rgb) -> TermMenuPalette {
    let white = Rgb::new(1.0, 1.0, 1.0);
    let black = Rgb::new(0.0, 0.0, 0.0);
    let hover_fg = if accent.luma() > 110.0 { black } else { white };
    if is_dark {
        TermMenuPalette {
            bg: black,
            bg_alpha: if is_glass { 0.92 } else { 1.0 },
            fg: white,
            border: if is_glass {
                white
            } else {
                parse_hex_rgb("#343D4B", white)
            },
            border_alpha: if is_glass { 0.30 } else { 0.96 },
            hover_bg: accent,
            hover_fg,
        }
    } else {
        TermMenuPalette {
            bg: white,
            bg_alpha: if is_glass { 0.94 } else { 1.0 },
            fg: black,
            border: parse_hex_rgb("#D4DCE6", black),
            border_alpha: if is_glass { 0.72 } else { 0.96 },
            hover_bg: accent,
            hover_fg,
        }
    }
}

/// Selects Dragon minimalist ghost window control colors (`bg`, `bg_alpha`, `fg`).
/// `kind`: `0 = minimize`, `1 = maximize/restore`, `2 = close` (active system accent on hover).
pub fn control_colors(kind: usize, hovered: bool, is_dark: bool, accent: Rgb) -> (Rgb, f64, Rgb) {
    if !hovered {
        let fg_hex = if is_dark { "#CBD5E1" } else { "#334155" };
        return (accent, 0.0, parse_hex_rgb(fg_hex, accent));
    }
    if kind == 2 {
        let fg = if accent.luma() > 110.0 {
            Rgb::new(0.0, 0.0, 0.0)
        } else {
            Rgb::new(1.0, 1.0, 1.0)
        };
        return (accent, 1.0, fg);
    }
    let (bg_hex, bg_alpha, fg_hex) = if is_dark {
        ("#FFFFFF", 0.11, "#F8FAFC")
    } else {
        ("#0F172A", 0.08, "#0F172A")
    };
    (
        parse_hex_rgb(bg_hex, accent),
        bg_alpha,
        parse_hex_rgb(fg_hex, accent),
    )
}

/// Reloads `active-theme.toml` and `terminal.toml` when either file's mtime changes.
pub(crate) fn reload_theme_if_needed(
    theme: &mut TermTheme,
    last_theme_mtime: &mut Option<SystemTime>,
    last_term_mtime: &mut Option<SystemTime>,
    theme_inited: &mut bool,
) {
    let tfile = find_besos_config_file("active-theme.toml");
    let mfile = find_besos_config_file("terminal.toml");

    let t_mtime = tfile.as_ref().and_then(|(_, m)| *m);
    let m_mtime = mfile.as_ref().and_then(|(_, m)| *m);

    if *theme_inited
        && (tfile.is_none() || t_mtime == *last_theme_mtime)
        && (mfile.is_none() || m_mtime == *last_term_mtime)
    {
        return;
    }

    *theme = TermTheme::light_default();
    *theme_inited = true;

    if let Some((path, mt)) = tfile {
        *last_theme_mtime = mt;
        if let Ok(content) = fs::read_to_string(path) {
            for (k, v) in parse_toml_kv(&content) {
                match k.as_str() {
                    "id" if v.to_ascii_lowercase().contains("glass") => theme.is_glass = true,
                    "glass" => theme.is_glass = v.eq_ignore_ascii_case("true") || v == "1",
                    "surface" if v.eq_ignore_ascii_case("glass") => theme.is_glass = true,
                    "window_color" => {
                        theme.window_bg = parse_hex_rgb(&v, theme.window_bg);
                        theme.header_bg = theme.window_bg;
                    }
                    "window_border" => theme.border = parse_hex_rgb(&v, theme.border),
                    "taskbar_accent" => theme.accent = parse_hex_rgb(&v, theme.accent),
                    "terminal_color" => theme.term_bg = parse_hex_rgb(&v, theme.term_bg),
                    _ => {}
                }
            }
        }
    }

    if let Some((path, mt)) = mfile {
        *last_term_mtime = mt;
        if let Ok(content) = fs::read_to_string(path) {
            for (k, v) in parse_toml_kv(&content) {
                if k == "background" {
                    theme.term_bg = parse_hex_rgb(&v, theme.term_bg);
                }
            }
        }
    }

    theme.is_dark = theme.window_bg.luma() <= 140.0;
}
