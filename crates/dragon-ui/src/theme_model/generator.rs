//! Dragon Desktop theme, wallpaper, and opaque terminal manifest generators.

use std::fmt::Write;
use crate::color::ColorRgb;
use crate::theme_model::component::ComponentType;
use crate::theme_model::theme::BesTheme;

impl BesTheme {
    /// Generates the complete desktop theme specification TOML string.
    pub fn to_bes_theme_toml(&self) -> String {
        let is_dark = self.is_dark();
        let win_fg = self.get_component_color(ComponentType::Window).contrasting_text_hex();

        let (surface_hover, text_muted, focus, close_hover, close_hover_fg, glyph_fg) = if is_dark {
            ("#2B3340", "#94A3B8", "#00A896", "#00A896", "#000000", "#CBD5E1")
        } else {
            ("#DCE3EC", "#475569", "#014D4E", "#014D4E", "#FFFFFF", "#334155")
        };

        let mut out = String::with_capacity(1200);
        let _ = write!(
            out,
            "# Dragon Official {} Theme Specification\n\
            [theme]\n\
            name = \"{}\"\n\
            type = \"{}\"\n\
            style = \"flat\"\n\
            surface = \"{}\"\n\
            glass = {}\n\
            active_window_border = {}\n\
            \n\
            [colors]\n\
            accent = \"{}\"\n\
            background = \"{}\"\n\
            surface = \"{}\"\n\
            surface_hover = \"{}\"\n\
            border = \"{}\"\n\
            text = \"{}\"\n\
            text_muted = \"{}\"\n\
            focus = \"{}\"\n\
            \n\
            [window]\n\
            corner_radius = 12\n\
            border_width = 1\n\
            border = \"{}\"\n\
            button_corner_radius = 8\n\
            font_family = \"Bes Sans Serif\"\n\
            font_size = 11\n\
            \n\
            [window.controls]\n\
            placement = \"right\"\n\
            order = [\"minimize\", \"maximize\", \"close\"]\n\
            shape = \"ghost\"\n\
            dynamic_maximize_restore = true\n\
            \n\
            [window.controls.close]\n\
            background = \"transparent\"\n\
            hover_background = \"{}\"\n\
            foreground = \"{}\"\n\
            hover_foreground = \"{}\"\n\
            \n\
            [window.controls.minimize]\n\
            background = \"transparent\"\n\
            foreground = \"{}\"\n\
            \n\
            [window.controls.maximize]\n\
            background = \"transparent\"\n\
            foreground = \"{}\"\n\
            \n\
            [window.controls.restore]\n\
            background = \"transparent\"\n\
            foreground = \"{}\"\n\
            symbol = \"overlapping-squares\"\n",
            if is_dark { "Dark" } else { "Light" },
            self.name,
            if is_dark { "dark" } else { "light" },
            if self.is_glass() { "glass" } else { "solid" },
            self.is_glass(),
            self.active_window_border,
            self.taskbar_accent,
            self.window_color,
            self.taskbar_color,
            surface_hover,
            self.window_border,
            win_fg,
            text_muted,
            focus,
            self.window_border,
            close_hover,
            glyph_fg,
            close_hover_fg,
            glyph_fg,
            glyph_fg,
            glyph_fg,
        );
        out
    }

    /// Generates the desktop background wallpaper RON manifest (independent of theme).
    pub fn to_bes_background_ron(&self) -> String {
        let wp = self
            .wallpaper
            .as_deref()
            .unwrap_or("/usr/share/backgrounds/besos/besos-wallpaper-dark.svg");
        generate_bes_background_ron(Some(wp))
    }

    /// Generates the 100% solid flat opaque terminal appearance profile RON string.
    pub fn to_bes_terminal_profile_ron(&self) -> String {
        let term_rgb = self.get_component_color(ComponentType::Terminal);
        let r_f = (term_rgb.r as f64) / 255.0;
        let g_f = (term_rgb.g as f64) / 255.0;
        let b_f = (term_rgb.b as f64) / 255.0;
        format!(
            "// BesOS Terminal Appearance Profile (100% Solid Opaque)\n\
            (\n    \
                opacity: 1.00,\n    \
                background: (\n        \
                    red: {:.4},\n        \
                    green: {:.4},\n        \
                    blue: {:.4},\n        \
                    alpha: 1.00,\n    \
                ),\n    \
                font_size: 11.0,\n\
            )\n",
            r_f, g_f, b_f
        )
    }
}

/// Generates the canonical desktop background wallpaper RON manifest.
pub fn generate_bes_background_ron(wallpaper_path: Option<&str>) -> String {
    let path = wallpaper_path.unwrap_or("/usr/share/backgrounds/besos/besos-wallpaper-dark.svg");
    let safe_path = path.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "// ==============================================================================\n\
        // BesOS Desktop Wallpaper Configuration\n\
        // ==============================================================================\n\
        // Sets the official 4K abstract teal painting as the default desktop background.\n\
        // ==============================================================================\n\
        \n\
        (\n    \
            same_on_all: true,\n    \
            all: (\n        \
                filter_by_theme: false,\n        \
                filter_method: Lanczos,\n        \
                scaling_mode: Zoom,\n        \
                source: Path(\"{}\"),\n    \
            ),\n\
        )\n",
        safe_path
    )
}

/// Returns the canonical terminal default appearance configuration TOML string.
pub fn generate_bes_terminal_toml() -> &'static str {
    "# Dragon Terminal Default Appearance Configuration (100% Opaque Deep Ink-Slate)\n\
    [terminal]\n\
    background = \"#1A1F26\"\n\
    red = 26\n\
    green = 31\n\
    blue = 38\n\
    alpha = 100\n\
    opacity = 1.00\n"
}

const BESOS_DEFAULT_WALLPAPER_SVG: &str =
    include_str!("../../../../assets/backgrounds/besos-wallpaper-dark.svg");

/// Generates a customized 4K BesOS default wallpaper SVG with user-selected
/// solid background fill (`bg_hex`) and Bearded Dragon emblem fill (`logo_hex`).
pub fn generate_custom_default_background_svg(
    bg_hex: &str,
    logo_hex: &str,
) -> Result<String, String> {
    let norm_bg = ColorRgb::from_hex(bg_hex)
        .map_err(|e| format!("Invalid background color '{}': {}", bg_hex, e))?
        .to_hex();
    let norm_logo = ColorRgb::from_hex(logo_hex)
        .map_err(|e| format!("Invalid logo color '{}': {}", logo_hex, e))?
        .to_hex();

    // Single-pass scan over the template SVG replacing `#424952` -> `norm_bg` and `#00A896` -> `norm_logo`
    let src = BESOS_DEFAULT_WALLPAPER_SVG;
    let mut svg = String::with_capacity(src.len() + 16);
    let mut i = 0;
    let bytes = src.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'#' && i + 7 <= bytes.len() {
            let candidate = &src[i..i + 7];
            if candidate == "#424952" {
                svg.push_str(&norm_bg);
                i += 7;
                continue;
            } else if candidate == "#00A896" {
                svg.push_str(&norm_logo);
                i += 7;
                continue;
            }
        }
        let ch = src[i..].chars().next().unwrap();
        svg.push(ch);
        i += ch.len_utf8();
    }
    Ok(svg)
}
