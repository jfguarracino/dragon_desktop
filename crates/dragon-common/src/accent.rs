//! System-wide Dragon/BesOS accent color palette (Light & lighter Dark shades)
//! and single-pass SVG recoloring for native system icons and wallpapers.

use crate::config::{find_besos_config_file, parse_hex_rgb, parse_toml_kv, Rgb};
use std::borrow::Cow;
use std::fs;
use std::path::Path;

/// Five-stop accent palette for a selectable system color.
///
/// - Light Mode uses deep, rich `light_hex` for primary accents (white foreground).
/// - Dark Mode uses luminous, lighter `dark_hex` for primary accents (black/dark foreground).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccentPalette {
    /// Deepest shadow tone for 3D SVG icons (e.g. Store bag base) and deep abstract waves.
    pub shadow_hex: &'static str,
    /// Deep rich shade for Light Mode UI chrome, buttons, switches, and dark SVG stops.
    pub light_hex: &'static str,
    /// Mid-tone bridge for gradients, hover states, and Dark Mode SVG shadow stops.
    pub mid_hex: &'static str,
    /// Lighter luminous shade for Dark Mode UI chrome, buttons, switches, and mid SVG stops.
    pub dark_hex: &'static str,
    /// Extra-bright pastel highlight for Dark Mode SVG highlights, terminal cursor, and rings.
    pub highlight_hex: &'static str,
}

impl AccentPalette {
    const fn new(
        shadow_hex: &'static str,
        light_hex: &'static str,
        mid_hex: &'static str,
        dark_hex: &'static str,
        highlight_hex: &'static str,
    ) -> Self {
        Self {
            shadow_hex,
            light_hex,
            mid_hex,
            dark_hex,
            highlight_hex,
        }
    }
}

/// Selectable system-wide accent color replacing all default BesOS/Dragon teal instances.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AccentColor {
    #[default]
    Teal,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
    Pink,
    Gray,
}

impl AccentColor {
    /// All 9 selectable accent colors in canonical Appearance Color Picker order (3×3 grid).
    pub const ALL: [Self; 9] = [
        Self::Teal,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Purple,
        Self::Pink,
        Self::Gray,
    ];

    /// Canonical TOML / CLI identifier (`"teal"`, `"red"`, ..., `"gray"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Teal => "teal",
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
            Self::Gray => "gray",
        }
    }

    /// Full human-friendly display label for color picker cards and dialogs.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Teal => "Teal (default)",
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
            Self::Gray => "Gray",
        }
    }

    /// Compact single-word label for badges and the Appearance Color button.
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Teal => "Teal",
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
            Self::Gray => "Gray",
        }
    }

    /// Parses an accent color name or alias (case-insensitive).
    pub fn from_name(raw: &str) -> Option<Self> {
        let norm: String = raw
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .to_ascii_lowercase()
            .chars()
            .filter(|c| !matches!(c, '-' | '_' | ' '))
            .collect();
        match norm.as_str() {
            "teal" | "default" | "pine" | "pineteal" | "mint" => Some(Self::Teal),
            "red" | "crimson" => Some(Self::Red),
            "orange" | "amber" => Some(Self::Orange),
            "yellow" | "gold" => Some(Self::Yellow),
            "green" | "emerald" => Some(Self::Green),
            "blue" | "cobalt" | "sky" => Some(Self::Blue),
            "purple" | "violet" => Some(Self::Purple),
            "pink" | "rose" | "magenta" => Some(Self::Pink),
            "gray" | "grey" | "slate" | "silver" => Some(Self::Gray),
            _ => None,
        }
    }

    /// Infers an [`AccentColor`] from a known Light/Dark hex accent value.
    pub fn from_hex_hint(hex: &str) -> Option<Self> {
        let norm = hex.trim().to_ascii_uppercase();
        for color in Self::ALL {
            let p = color.palette();
            if norm == p.light_hex || norm == p.dark_hex || norm == p.mid_hex || norm == p.highlight_hex {
                return Some(color);
            }
        }
        None
    }

    /// Returns the 5-stop contrast-tuned palette for this color.
    pub const fn palette(self) -> AccentPalette {
        match self {
            Self::Teal => AccentPalette::new("#012C2D", "#014D4E", "#0F766E", "#00A896", "#2DD4BF"),
            Self::Red => AccentPalette::new("#7F1D1D", "#B91C1C", "#DC2626", "#F87171", "#FCA5A5"),
            Self::Orange => AccentPalette::new("#7C2D12", "#C2410C", "#EA580C", "#FB923C", "#FDBA74"),
            Self::Yellow => AccentPalette::new("#713F12", "#A16207", "#CA8A04", "#FACC15", "#FEF08A"),
            Self::Green => AccentPalette::new("#14532D", "#15803D", "#16A34A", "#4ADE80", "#86EFAC"),
            Self::Blue => AccentPalette::new("#1E3A8A", "#1D4ED8", "#2563EB", "#60A5FA", "#93C5FD"),
            Self::Purple => AccentPalette::new("#581C87", "#7E22CE", "#9333EA", "#C084FC", "#D8B4FE"),
            Self::Pink => AccentPalette::new("#831843", "#BE185D", "#DB2777", "#F472B6", "#FBCFE8"),
            Self::Gray => AccentPalette::new("#1E293B", "#475569", "#64748B", "#CBD5E1", "#E2E8F0"),
        }
    }

    /// Primary UI accent hex for the given theme polarity (lighter shade in Dark Mode).
    pub const fn hex_for_theme(self, is_dark: bool) -> &'static str {
        let p = self.palette();
        if is_dark { p.dark_hex } else { p.light_hex }
    }

    /// Hover/secondary UI accent hex for the given theme polarity.
    pub const fn hover_hex_for_theme(self, is_dark: bool) -> &'static str {
        let p = self.palette();
        if is_dark { p.highlight_hex } else { p.mid_hex }
    }

    /// Luminous highlight hex (terminal cursor, focus glow, dark-mode SVG accent).
    pub const fn highlight_hex(self) -> &'static str {
        self.palette().highlight_hex
    }

    /// Normalized `[0.0, 1.0]` RGB tuple for Cairo rendering.
    pub fn rgb_for_theme(self, is_dark: bool) -> Rgb {
        parse_hex_rgb(self.hex_for_theme(is_dark), Rgb::new(0.0, 0.66, 0.59))
    }
}

/// Returns `true` when `path_or_stem` refers to a native BesOS/Dragon SVG icon or built-in
/// SVG wallpaper whose default teal palette should follow the system [`AccentColor`].
/// Third-party brand icons (`app-firefox`, `app-vlc`, etc.) return `false`.
pub fn is_system_accent_svg(path_or_stem: &str) -> bool {
    let stem = Path::new(path_or_stem.trim())
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(path_or_stem.trim())
        .to_ascii_lowercase();
    if stem.is_empty() || stem.starts_with("app-") {
        return false;
    }
    stem.starts_with("icon-")
        || stem.starts_with("besos-")
        || stem.starts_with("dragon-")
        || stem.starts_with("cat-")
        || stem.starts_with("folder")
        || stem.starts_with("user-")
        || stem.starts_with("drive-")
        || matches!(
            stem.as_str(),
            "aronnax"
                | "bes-store"
                | "install-besos"
                | "inode-directory"
                | "system-file-manager"
                | "system-software-install"
                | "io.github.jfguarracino.aronnax"
        )
}

/// Single-pass, zero-collision SVG hex token recolorer translating all default BesOS teal
/// shades to the active [`AccentColor`] (elevated to lighter shades when `is_dark` is `true`).
pub fn recolor_system_svg_bytes<'a>(
    svg_bytes: &'a [u8],
    accent: AccentColor,
    is_dark: bool,
) -> Cow<'a, [u8]> {
    if accent == AccentColor::Teal {
        return Cow::Borrowed(svg_bytes);
    }
    let Ok(src) = std::str::from_utf8(svg_bytes) else {
        return Cow::Borrowed(svg_bytes);
    };
    let pal = accent.palette();
    let core_tint = match accent {
        AccentColor::Teal => "#5EEAD4",
        AccentColor::Red => "#FEE2E2",
        AccentColor::Orange => "#FFEDD5",
        AccentColor::Yellow => "#FEF9C3",
        AccentColor::Green => "#DCFCE7",
        AccentColor::Blue => "#DBEAFE",
        AccentColor::Purple => "#F3E8FF",
        AccentColor::Pink => "#FCE7F3",
        AccentColor::Gray => "#F1F5F9",
    };
    let (shadow, deep, mid, bright, core) = if is_dark {
        (pal.light_hex, pal.mid_hex, pal.dark_hex, pal.highlight_hex, core_tint)
    } else {
        (pal.shadow_hex, pal.light_hex, pal.mid_hex, pal.dark_hex, pal.highlight_hex)
    };

    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut changed = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' && i + 7 <= bytes.len() && src.is_char_boundary(i + 7) {
            let tok = &src[i..i + 7];
            let rep = if tok.eq_ignore_ascii_case("#012425")
                || tok.eq_ignore_ascii_case("#012829")
                || tok.eq_ignore_ascii_case("#012C2D")
                || tok.eq_ignore_ascii_case("#013132")
                || tok.eq_ignore_ascii_case("#013334")
                || tok.eq_ignore_ascii_case("#003536")
                || tok.eq_ignore_ascii_case("#023132")
            {
                Some(shadow)
            } else if tok.eq_ignore_ascii_case("#014D4E")
                || tok.eq_ignore_ascii_case("#013A3B")
                || tok.eq_ignore_ascii_case("#025859")
                || tok.eq_ignore_ascii_case("#006D67")
                || tok.eq_ignore_ascii_case("#0B5563")
                || tok.eq_ignore_ascii_case("#0B6B6B")
                || tok.eq_ignore_ascii_case("#0F766E")
                || tok.eq_ignore_ascii_case("#115E59")
                || tok.eq_ignore_ascii_case("#134E4A")
            {
                Some(deep)
            } else if tok.eq_ignore_ascii_case("#00A896")
                || tok.eq_ignore_ascii_case("#026B6C")
                || tok.eq_ignore_ascii_case("#027F7E")
                || tok.eq_ignore_ascii_case("#028283")
                || tok.eq_ignore_ascii_case("#008376")
                || tok.eq_ignore_ascii_case("#0D8A7E")
                || tok.eq_ignore_ascii_case("#14B8A6")
                || tok.eq_ignore_ascii_case("#0D9488")
            {
                Some(mid)
            } else if tok.eq_ignore_ascii_case("#5EEAD4")
                || tok.eq_ignore_ascii_case("#99F6E4")
            {
                Some(core)
            } else if tok.eq_ignore_ascii_case("#2DD4BF")
                || tok.eq_ignore_ascii_case("#00D2A0")
            {
                Some(bright)
            } else {
                None
            };
            if let Some(r) = rep {
                out.push_str(r);
                changed = true;
                i += 7;
                continue;
            }
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    if changed {
        Cow::Owned(out.into_bytes())
    } else {
        Cow::Borrowed(svg_bytes)
    }
}

/// Builds a crisp circular gradient SVG swatch for `accent` in the requested theme mode.
pub fn color_swatch_svg(accent: AccentColor, is_dark: bool, selected: bool) -> String {
    let pal = accent.palette();
    let (top_hex, bot_hex) = if is_dark {
        (pal.highlight_hex, pal.dark_hex)
    } else {
        (pal.mid_hex, pal.light_hex)
    };
    let ring = if selected {
        if is_dark { "#FFFFFF" } else { "#0F172A" }
    } else if is_dark {
        "rgba(255,255,255,0.28)"
    } else {
        "rgba(15,23,42,0.22)"
    };
    let sw = if selected { "3.2" } else { "1.6" };
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 48 48\">\
         <defs><linearGradient id=\"g\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\">\
         <stop offset=\"0%\" stop-color=\"{top_hex}\"/>\
         <stop offset=\"100%\" stop-color=\"{bot_hex}\"/>\
         </linearGradient></defs>\
         <circle cx=\"24\" cy=\"24\" r=\"20\" fill=\"url(#g)\" stroke=\"{ring}\" stroke-width=\"{sw}\"/>\
         </svg>"
    )
}

/// Reads the currently active system `(AccentColor, is_dark)` from `active-theme.toml`.
pub fn load_active_system_accent() -> (AccentColor, bool) {
    let Some((path, _)) = find_besos_config_file("active-theme.toml") else {
        return (AccentColor::Teal, false);
    };
    let Ok(content) = fs::read_to_string(path) else {
        return (AccentColor::Teal, false);
    };
    let mut explicit: Option<AccentColor> = None;
    let mut accent_hex: Option<String> = None;
    let mut win_hex: Option<String> = None;
    for (k, v) in parse_toml_kv(&content) {
        match k.as_str() {
            "accent_color" => explicit = AccentColor::from_name(&v),
            "taskbar_accent" => accent_hex = Some(v),
            "window_color" => win_hex = Some(v),
            _ => {}
        }
    }
    let is_dark = win_hex
        .as_deref()
        .map(|h| parse_hex_rgb(h, Rgb::new(0.96, 0.96, 0.98)).luma() <= 140.0)
        .unwrap_or(false);
    let accent = explicit
        .or_else(|| accent_hex.as_deref().and_then(AccentColor::from_hex_hint))
        .unwrap_or(AccentColor::Teal);
    (accent, is_dark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_accent_dark_shades_are_lighter_than_light_shades() {
        for color in AccentColor::ALL {
            let light_luma = color.rgb_for_theme(false).luma();
            let dark_luma = color.rgb_for_theme(true).luma();
            assert!(
                dark_luma > light_luma + 25.0,
                "{:?} dark shade ({} luma={dark_luma:.1}) must be lighter than light shade ({} luma={light_luma:.1})",
                color,
                color.hex_for_theme(true),
                color.hex_for_theme(false)
            );
            assert_eq!(AccentColor::from_name(color.as_str()), Some(color));
        }
    }

    #[test]
    fn test_recolor_system_svg_replaces_all_teal_stops_without_collision() {
        let sample = br##"<svg><stop stop-color="#00A896"/><stop stop-color="#014D4E"/><path fill="#2DD4BF"/></svg>"##;
        let red_light = String::from_utf8(
            recolor_system_svg_bytes(sample, AccentColor::Red, false).into_owned(),
        )
        .unwrap();
        assert!(red_light.contains("#B91C1C"));
        assert!(red_light.contains("#DC2626"));
        assert!(red_light.contains("#F87171"));
        assert!(!red_light.contains("#00A896"));
        assert!(!red_light.contains("#014D4E"));

        let red_dark = String::from_utf8(
            recolor_system_svg_bytes(sample, AccentColor::Red, true).into_owned(),
        )
        .unwrap();
        assert!(red_dark.contains("#DC2626"));
        assert!(red_dark.contains("#F87171"));
        assert!(red_dark.contains("#FCA5A5"));

        // Preserve all 3 distinct concentric shades on besos-wallpaper-dark.svg & Dragon logo (#0B5563).
        let wp = br##"<svg><path fill="#00A896"/><path fill="#2DD4BF"/><path fill="#5EEAD4"/><rect fill="#0B5563"/></svg>"##;
        for is_dark in [false, true] {
            let out = String::from_utf8(
                recolor_system_svg_bytes(wp, AccentColor::Blue, is_dark).into_owned(),
            )
            .unwrap();
            assert!(!out.contains("#00A896") && !out.contains("#2DD4BF") && !out.contains("#5EEAD4") && !out.contains("#0B5563"));
            let shades: Vec<&str> = out.split("fill=\"").skip(1).map(|s| &s[..7]).collect();
            assert_eq!(shades.len(), 4);
            assert_ne!(shades[0], shades[1]);
            assert_ne!(shades[1], shades[2]);
            assert_ne!(shades[0], shades[2]);
        }
    }

    #[test]
    fn test_system_accent_svg_filter_preserves_third_party_brand_icons() {
        assert!(is_system_accent_svg("/usr/share/icons/besos/besos-logo-dark.svg"));
        assert!(is_system_accent_svg("/usr/share/icons/besos/icon-bes-store.svg"));
        assert!(is_system_accent_svg("/usr/share/backgrounds/besos/besos-wallpaper-dark.svg"));
        assert!(!is_system_accent_svg("/usr/share/icons/besos/app-firefox.svg"));
        assert!(!is_system_accent_svg("/usr/share/icons/besos/app-vlc.svg"));
    }
}
