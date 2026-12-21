//! Configuration, 100% solid-opaque palette resolution, and GTK3 CSS for `bes-terminal`.

use std::env;
use std::fs;
use std::path::PathBuf;

use dragon_ui::color::ColorRgb;
use dragon_ui::theme_model::BesTheme;
use serde::{Deserialize, Serialize};

pub const DEFAULT_FONT_FAMILY: &str = "DejaVu Sans Mono";
pub const DEFAULT_FONT_PT: u32 = 11;
pub const MIN_FONT_SCALE: f64 = 0.65;
pub const MAX_FONT_SCALE: f64 = 2.40;
pub const DEFAULT_SCROLLBACK_LINES: isize = 10_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TerminalConfig {
    pub font_family: String,
    pub font_size_pt: u32,
    /// Strictly 1.0 (100% solid opaque terminal interior invariant in BesOS).
    pub opacity: f64,
    pub scrollback_lines: isize,
    pub audible_bell: bool,
    pub custom_background: Option<String>,
}

impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            font_family: DEFAULT_FONT_FAMILY.to_string(),
            font_size_pt: DEFAULT_FONT_PT,
            opacity: 1.0,
            scrollback_lines: DEFAULT_SCROLLBACK_LINES,
            audible_bell: false,
            custom_background: None,
        }
    }
}

fn config_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(dir) = env::var("BESOS_CONFIG_DIR") {
        if !dir.trim().is_empty() {
            out.push(PathBuf::from(dir).join("terminal.toml"));
        }
    }
    if let Ok(home) = env::var("HOME") {
        if !home.trim().is_empty() {
            out.push(PathBuf::from(home).join(".config/besos/terminal.toml"));
        }
    }
    out.push(PathBuf::from("/etc/besos/terminal.toml"));
    out
}

/// Loads BesOS terminal appearance settings while enforcing the 100% solid opaque interior invariant.
pub fn load_config() -> TerminalConfig {
    let mut cfg = TerminalConfig::default();
    for path in config_candidates() {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        for line in raw.lines() {
            let trimmed = line.split('#').next().unwrap_or("").trim();
            let Some((k, v)) = trimmed.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim().trim_matches('"').trim_matches('\'');
            match key {
                "font_family" | "font" if !val.is_empty() => cfg.font_family = val.to_string(),
                "font_size" | "font_size_pt" => {
                    if let Ok(pt) = val.parse::<u32>() {
                        cfg.font_size_pt = pt.clamp(8, 28);
                    }
                }
                "background" if val.starts_with('#') && val.len() == 7 => {
                    cfg.custom_background = Some(val.to_string());
                }
                "scrollback_lines" => {
                    if let Ok(lines) = val.parse::<isize>() {
                        cfg.scrollback_lines = lines.clamp(500, 100_000);
                    }
                }
                "audible_bell" => {
                    cfg.audible_bell = val.eq_ignore_ascii_case("true") || val == "1";
                }
                _ => {}
            }
        }
        break;
    }
    cfg.opacity = 1.0;
    cfg
}

/// Resolves the preferred interactive shell on Debian/BesOS, preferring GNU `/bin/bash`.
pub fn detect_preferred_shell() -> String {
    for candidate in ["/bin/bash", "/usr/bin/bash"] {
        if PathBuf::from(candidate).is_file() {
            return candidate.to_string();
        }
    }
    if let Ok(shell_env) = env::var("SHELL") {
        let s = shell_env.trim();
        if !s.is_empty() && PathBuf::from(s).is_file() {
            return s.to_string();
        }
    }
    "/bin/sh".to_string()
}

/// Resolves child argv for `bes-terminal` (`--shell=<cmd>`, `-e <cmd...>`, or interactive GNU Bash).
pub fn resolve_launch_argv(shell_opt: Option<&str>, command: &[String]) -> Vec<String> {
    if !command.is_empty() {
        return command.to_vec();
    }
    if let Some(raw) = shell_opt {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            if trimmed.contains('\'')
                || trimmed.contains('"')
                || trimmed.contains("&&")
                || trimmed.contains(';')
                || trimmed.contains('|')
            {
                return vec!["/bin/sh".to_string(), "-c".to_string(), trimmed.to_string()];
            }
            let parts: Vec<String> = trimmed.split_whitespace().map(|s| s.to_string()).collect();
            if !parts.is_empty() {
                return parts;
            }
        }
    }
    vec![detect_preferred_shell()]
}

/// Computes the 100% solid opaque terminal interior background color (`#424952` Light / `#1E242B` Dark).
pub fn resolve_terminal_bg_hex(theme: &BesTheme, cfg: &TerminalConfig) -> String {
    if theme.is_dark() {
        "#1E242B".to_string()
    } else if let Some(ref bg) = cfg.custom_background {
        bg.clone()
    } else if theme.terminal_color.starts_with('#') && theme.terminal_color.len() == 7 {
        theme.terminal_color.clone()
    } else {
        "#424952".to_string()
    }
}

/// Returns the 16-color BesOS ANSI palette (high-contrast against both `#424952` and `#1E242B`).
pub fn besos_ansi_palette(is_dark: bool) -> [&'static str; 16] {
    if is_dark {
        [
            "#151A20", // 0 black
            "#F87171", // 1 red
            "#34D399", // 2 green
            "#FBBF24", // 3 yellow
            "#60A5FA", // 4 blue
            "#C084FC", // 5 magenta
            "#00A896", // 6 cyan (BesOS mint-teal)
            "#E2E8F0", // 7 white
            "#64748B", // 8 bright black
            "#FCA5A5", // 9 bright red
            "#6EE7B7", // 10 bright green
            "#FDE68A", // 11 bright yellow
            "#93C5FD", // 12 bright blue
            "#D8B4FE", // 13 bright magenta
            "#2DD4BF", // 14 bright cyan (luminous BesOS teal)
            "#F8FAFC", // 15 bright white
        ]
    } else {
        [
            "#1E242B", // 0 black
            "#FCA5A5", // 1 red
            "#6EE7B7", // 2 green
            "#FDE047", // 3 yellow
            "#93C5FD", // 4 blue
            "#E9D5FF", // 5 magenta
            "#2DD4BF", // 6 cyan (luminous BesOS teal)
            "#F1F5F9", // 7 white
            "#94A3B8", // 8 bright black
            "#FECACA", // 9 bright red
            "#A7F3D0", // 10 bright green
            "#FEF08A", // 11 bright yellow
            "#BFDBFE", // 12 bright blue
            "#F3E8FF", // 13 bright magenta
            "#5EEAD4", // 14 bright cyan
            "#FFFFFF", // 15 bright white
        ]
    }
}

/// Builds scoped BesOS GTK3 CSS for `bes-terminal` tabs, header action pills, and rounded interior shell.
pub fn build_terminal_css(theme: &BesTheme, cfg: &TerminalConfig) -> String {
    let is_dark = theme.is_dark();
    let term_bg = resolve_terminal_bg_hex(theme, cfg);
    let accent = &theme.taskbar_accent;
    let accent_fg = ColorRgb::from_hex(accent)
        .map(|c| c.contrasting_text_hex())
        .unwrap_or("#FFFFFF");
    let border = &theme.window_border;
    let tab_bar_bg = if is_dark { "#282D34" } else { "#C5CBD8" };
    let tab_active_bg = &term_bg;
    let tab_inactive_bg = if is_dark { "#323842" } else { "#D4D9E3" };
    let tab_inactive_fg = if is_dark { "#CBD5E1" } else { "#1E293B" };
    let hdr_btn_hover = if is_dark {
        "rgba(255, 255, 255, 0.16)"
    } else {
        "rgba(15, 23, 42, 0.16)"
    };
    let hdr_fg = ColorRgb::from_hex(&theme.taskbar_color)
        .map(|c| c.contrasting_text_hex())
        .unwrap_or(if is_dark { "#FFFFFF" } else { "#000000" });

    format!(
        "
        window.bes-term-window {{
            background-color: {term_bg};
        }}
        .bes-term-notebook,
        .bes-term-notebook > stack {{
            background-color: {term_bg};
            border: none;
            border-bottom-left-radius: 12px;
            border-bottom-right-radius: 12px;
        }}
        .bes-term-body {{
            background-color: {term_bg};
            border-bottom-left-radius: 12px;
            border-bottom-right-radius: 12px;
            padding: 4px 6px 6px 6px;
        }}
        window.maximized .bes-term-notebook,
        window.maximized .bes-term-notebook > stack,
        window.maximized .bes-term-body,
        window.tiled .bes-term-notebook,
        window.tiled .bes-term-notebook > stack,
        window.tiled .bes-term-body,
        window.fullscreen .bes-term-notebook,
        window.fullscreen .bes-term-notebook > stack,
        window.fullscreen .bes-term-body {{
            border-radius: 0px;
            padding: 0px;
        }}
        .bes-term-hdr-btn {{
            background-color: transparent;
            background-image: none;
            color: {hdr_fg};
            border: 1px solid transparent;
            border-radius: 8px;
            padding: 2px 8px;
            min-height: 22px;
            min-width: 24px;
            font-size: 12px;
            font-weight: 700;
            box-shadow: none;
        }}
        .bes-term-hdr-btn:hover {{
            background-color: {hdr_btn_hover};
            border-color: {accent};
        }}
        .bes-term-notebook > header {{
            background-color: {tab_bar_bg};
            border-bottom: 1px solid {border};
            padding: 3px 6px 0px 6px;
        }}
        .bes-term-notebook > header tab {{
            background-color: {tab_inactive_bg};
            color: {tab_inactive_fg};
            border: 1px solid {border};
            border-bottom: none;
            border-top-left-radius: 8px;
            border-top-right-radius: 8px;
            padding: 3px 8px;
            margin-right: 3px;
            font-size: 12px;
        }}
        .bes-term-notebook > header tab:checked {{
            background-color: {tab_active_bg};
            color: #F8FAFC;
            border-color: {accent};
            font-weight: 700;
        }}
        .bes-term-tab-close {{
            background-color: transparent;
            background-image: none;
            border: none;
            color: inherit;
            padding: 0px 4px;
            min-height: 16px;
            min-width: 16px;
            font-size: 12px;
            box-shadow: none;
        }}
        .bes-term-tab-close:hover {{
            background-color: {accent};
            color: {accent_fg};
            border-radius: 6px;
        }}
        "
    )
}
