//! Icon gradient palettes and color enum shared with Aronnax (`preferences.toml`).

use crate::config::{parse_hex_rgb, Rgb};

/// Palette triple (`light`, `dark`, `highlight`) applied to BesOS/Aronnax folder & main icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconColorPalette {
    pub light_hex: &'static str,
    pub dark_hex: &'static str,
    pub highlight_hex: &'static str,
}

impl IconColorPalette {
    const fn new(
        light_hex: &'static str,
        dark_hex: &'static str,
        highlight_hex: &'static str,
    ) -> Self {
        Self {
            light_hex,
            dark_hex,
            highlight_hex,
        }
    }

    pub fn light_rgb(self) -> Rgb {
        parse_hex_rgb(self.light_hex, Rgb::new(0.0, 0.66, 0.59))
    }

    pub fn dark_rgb(self) -> Rgb {
        parse_hex_rgb(self.dark_hex, Rgb::new(0.004, 0.30, 0.31))
    }

    pub fn highlight_rgb(self) -> Rgb {
        parse_hex_rgb(self.highlight_hex, Rgb::new(0.18, 0.83, 0.75))
    }
}

/// Selectable color themes shared with Aronnax (`preferences.toml` `icon_color`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AronnaxIconColor {
    #[default]
    Default,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
    Pink,
    LightGray,
    DarkGray,
}

impl AronnaxIconColor {
    pub const ALL: [Self; 10] = [
        Self::Default,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Purple,
        Self::Pink,
        Self::LightGray,
        Self::DarkGray,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
            Self::LightGray => "light_gray",
            Self::DarkGray => "dark_gray",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
            Self::LightGray => "Light Gray",
            Self::DarkGray => "Dark Gray",
        }
    }

    pub fn from_name(raw: &str) -> Option<Self> {
        let norm: String = raw
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .to_ascii_lowercase()
            .chars()
            .filter(|c| !matches!(c, '-' | '_' | ' '))
            .collect();
        match norm.as_str() {
            "default" | "teal" | "pine" | "pineteal" => Some(Self::Default),
            "red" => Some(Self::Red),
            "orange" => Some(Self::Orange),
            "yellow" | "gold" => Some(Self::Yellow),
            "green" => Some(Self::Green),
            "blue" => Some(Self::Blue),
            "purple" | "violet" => Some(Self::Purple),
            "pink" | "rose" => Some(Self::Pink),
            "lightgray" | "lightgrey" | "silver" => Some(Self::LightGray),
            "darkgray" | "darkgrey" | "charcoal" | "slate" => Some(Self::DarkGray),
            _ => None,
        }
    }

    pub const fn palette(self) -> IconColorPalette {
        match self {
            Self::Default => IconColorPalette::new("#00A896", "#014D4E", "#2DD4BF"),
            Self::Red => IconColorPalette::new("#EF4444", "#991B1B", "#FCA5A5"),
            Self::Orange => IconColorPalette::new("#F97316", "#9A3412", "#FDBA74"),
            Self::Yellow => IconColorPalette::new("#F5C518", "#A67804", "#FEF08A"),
            Self::Green => IconColorPalette::new("#22C55E", "#166534", "#86EFAC"),
            Self::Blue => IconColorPalette::new("#3B82F6", "#1E40AF", "#93C5FD"),
            Self::Purple => IconColorPalette::new("#A855F7", "#6B21A8", "#D8B4FE"),
            Self::Pink => IconColorPalette::new("#F472B6", "#BE185D", "#FBCFE8"),
            Self::LightGray => IconColorPalette::new("#C0C8D4", "#7E8896", "#E2E8F0"),
            Self::DarkGray => IconColorPalette::new("#5A6472", "#262C34", "#94A3B8"),
        }
    }
}
