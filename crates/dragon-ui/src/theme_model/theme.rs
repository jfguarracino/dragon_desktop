//! ==============================================================================
//! BesOS Desktop Theme Specification & Palettes (`theme.rs`)
//! ==============================================================================
//!
//! Encapsulates the declarative theme specification, contrast assessment,
//! preset definitions, and safe input slugification.
//! ==============================================================================

use serde::{Deserialize, Serialize};
use crate::color::ColorRgb;
use crate::theme_model::component::ComponentType;

/// Declarative desktop theme specification serialized to TOML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BesTheme {
    /// User-visible display name (e.g., "BesOS Dark", "Custom Studio Theme")
    pub name: String,
    /// Filesystem-safe identifier used for directory and configuration naming
    pub id: String,
    /// Flag indicating whether this is an immutable built-in system preset
    #[serde(default)]
    pub is_preset: bool,
    /// Primary window canvas and titlebar background color (#RRGGBB)
    pub window_color: String,
    /// Taskbar dock background color (#RRGGBB)
    pub taskbar_color: String,
    /// Start menu canvas background color (#RRGGBB)
    pub menu_color: String,
    /// Terminal background color (#RRGGBB)
    pub terminal_color: String,
    /// Terminal opacity factor: strictly 1.00 (100% solid opaque)
    #[serde(default = "default_terminal_opacity")]
    pub terminal_opacity: f64,
    /// Window frame outline border color (#RRGGBB)
    #[serde(default = "default_window_border")]
    pub window_border: String,
    /// Taskbar running-app accent indicator color (#RRGGBB)
    #[serde(default = "default_taskbar_accent")]
    pub taskbar_accent: String,
    /// Start menu active item highlight color (#RRGGBB)
    #[serde(default = "default_menu_accent")]
    pub menu_accent: String,
    /// Shell command prompt foreground color (#RRGGBB)
    #[serde(default = "default_terminal_prompt")]
    pub terminal_prompt: String,
    /// Absolute filesystem path to the desktop wallpaper asset
    #[serde(default)]
    pub wallpaper: Option<String>,
    /// Enables translucent frosted-glass window, card, and panel surfaces (`glass-light` / `glass-dark`)
    #[serde(default)]
    pub glass: bool,
}

fn default_terminal_opacity() -> f64 {
    1.00
}
fn default_window_border() -> String {
    "#525A65".to_string()
}
fn default_taskbar_accent() -> String {
    "#00A896".to_string()
}
fn default_menu_accent() -> String {
    "#00A896".to_string()
}
fn default_terminal_prompt() -> String {
    "#00A896".to_string()
}

impl BesTheme {
    /// Retrieves the current RGB color of a requested component.
    /// Falls back to default slate gray (#424952) if hex parsing fails.
    pub fn get_component_color(&self, comp: ComponentType) -> ColorRgb {
        let hex = match comp {
            ComponentType::Window => &self.window_color,
            ComponentType::Taskbar => &self.taskbar_color,
            ComponentType::Menu => &self.menu_color,
            ComponentType::Terminal => &self.terminal_color,
            ComponentType::Accent => &self.taskbar_accent,
        };
        ColorRgb::from_hex(hex).unwrap_or_else(|_| ColorRgb::new(66, 73, 82))
    }

    /// Sets the color of a specific component and enforces core design invariants.
    ///
    /// Specifically:
    /// - Setting `ComponentType::Terminal` guarantees `terminal_opacity = 1.00`.
    /// - Setting `ComponentType::Accent` cascades to taskbar accents, menu selection
    ///   highlights, and terminal prompt badges for visual harmony.
    pub fn set_component_color(&mut self, comp: ComponentType, color: ColorRgb) {
        let hex = color.to_hex();
        match comp {
            ComponentType::Window => self.window_color = hex,
            ComponentType::Taskbar => self.taskbar_color = hex,
            ComponentType::Menu => self.menu_color = hex,
            ComponentType::Terminal => {
                self.terminal_color = hex;
                // Core Invariant: Terminal is always 100% opaque (no transparency)
                self.terminal_opacity = 1.00;
            }
            ComponentType::Accent => {
                self.taskbar_accent = hex.clone();
                self.menu_accent = hex.clone();
                self.terminal_prompt = hex;
            }
        }
    }

    /// Determines if this theme is classified as a dark theme based on window luminance.
    /// Calculates luminance using ITU-R BT.601 coefficients. Values <= 140.0 denote dark mode.
    pub fn is_dark(&self) -> bool {
        let win_rgb = self.get_component_color(ComponentType::Window);
        let lum = 0.299 * (win_rgb.r as f64) + 0.587 * (win_rgb.g as f64) + 0.114 * (win_rgb.b as f64);
        lum <= 140.0
    }

    /// Returns `true` when this theme uses translucent frosted-glass surfaces.
    pub fn is_glass(&self) -> bool {
        self.glass || self.id.to_ascii_lowercase().contains("glass")
    }

    /// Generates a safe, sanitized filesystem slug from a user-supplied theme name.
    pub fn slugify(name: &str) -> String {
        let trimmed = name.trim();
        let mut clean = String::with_capacity(trimmed.len());
        let mut prev_dash = false;
        for c in trimmed.chars() {
            if c.is_alphanumeric() {
                clean.push(c.to_ascii_lowercase());
                prev_dash = false;
            } else if !prev_dash && !clean.is_empty() {
                clean.push('-');
                prev_dash = true;
            }
        }
        if clean.ends_with('-') {
            clean.pop();
        }
        if clean.is_empty() {
            "custom-theme".to_string()
        } else {
            clean
        }
    }

    /// Returns the four canonical official BesOS desktop themes:
    /// 1. `solid-light` (default): Solid periwinkle-slate light palette with deep pine-teal accent.
    /// 2. `solid-dark`: Solid dark slate palette with luminous pine-teal accent.
    /// 3. `glass-light`: Translucent frosted light glass surfaces with crisp white specular highlights.
    /// 4. `glass-dark`: Translucent smoky obsidian-slate dark glass surfaces with mint-teal accents.
    pub fn built_in_presets() -> Vec<BesTheme> {
        vec![
            Self::solid_light(),
            Self::solid_dark(),
            Self::glass_light(),
            Self::glass_dark(),
        ]
    }

    /// Canonical default BesOS Solid Light preset (`solid-light`).
    pub fn solid_light() -> Self {
        BesTheme {
            name: "Solid Light".to_string(),
            id: "solid-light".to_string(),
            is_preset: true,
            window_color: "#A3AABE".to_string(),
            taskbar_color: "#B4BACB".to_string(),
            menu_color: "#E8EAEF".to_string(),
            terminal_color: "#424952".to_string(),
            terminal_opacity: 1.00,
            window_border: "#8B92A6".to_string(),
            taskbar_accent: "#014D4E".to_string(),
            menu_accent: "#014D4E".to_string(),
            terminal_prompt: "#00A896".to_string(),
            wallpaper: None,
            glass: false,
        }
    }

    /// Canonical BesOS Solid Dark preset (`solid-dark`).
    pub fn solid_dark() -> Self {
        BesTheme {
            name: "Solid Dark".to_string(),
            id: "solid-dark".to_string(),
            is_preset: true,
            window_color: "#424952".to_string(),
            taskbar_color: "#363C44".to_string(),
            menu_color: "#2C323A".to_string(),
            terminal_color: "#1E242B".to_string(),
            terminal_opacity: 1.00,
            window_border: "#525A65".to_string(),
            taskbar_accent: "#00A896".to_string(),
            menu_accent: "#00A896".to_string(),
            terminal_prompt: "#00A896".to_string(),
            wallpaper: None,
            glass: false,
        }
    }

    /// Canonical BesOS Glass Light preset (`glass-light`).
    pub fn glass_light() -> Self {
        BesTheme {
            name: "Glass Light".to_string(),
            id: "glass-light".to_string(),
            is_preset: true,
            window_color: "#A3AABE".to_string(),
            taskbar_color: "#B4BACB".to_string(),
            menu_color: "#E8EAEF".to_string(),
            terminal_color: "#424952".to_string(),
            terminal_opacity: 1.00,
            window_border: "#8B92A6".to_string(),
            taskbar_accent: "#014D4E".to_string(),
            menu_accent: "#014D4E".to_string(),
            terminal_prompt: "#00A896".to_string(),
            wallpaper: None,
            glass: true,
        }
    }

    /// Canonical BesOS Glass Dark preset (`glass-dark`).
    pub fn glass_dark() -> Self {
        BesTheme {
            name: "Glass Dark".to_string(),
            id: "glass-dark".to_string(),
            is_preset: true,
            window_color: "#424952".to_string(),
            taskbar_color: "#363C44".to_string(),
            menu_color: "#2C323A".to_string(),
            terminal_color: "#1E242B".to_string(),
            terminal_opacity: 1.00,
            window_border: "#525A65".to_string(),
            taskbar_accent: "#00A896".to_string(),
            menu_accent: "#00A896".to_string(),
            terminal_prompt: "#00A896".to_string(),
            wallpaper: None,
            glass: true,
        }
    }

    /// Selects one of the four official themes from `(dark, glass)` toggle states.
    pub fn for_mode(dark: bool, glass: bool) -> Self {
        match (dark, glass) {
            (false, false) => Self::solid_light(),
            (true, false) => Self::solid_dark(),
            (false, true) => Self::glass_light(),
            (true, true) => Self::glass_dark(),
        }
    }

    /// Resolves a theme preset by canonical ID (`solid-light`, `solid-dark`, `glass-light`,
    /// `glass-dark`), display name, or legacy alias (`besos-light`, `besos-dark`, `light`, `dark`).
    pub fn resolve_preset(query: &str) -> Option<Self> {
        match query.trim().to_ascii_lowercase().as_str() {
            "solid-light" | "solid light" | "besos-light" | "besos light" | "besos solid light" | "light" => {
                Some(Self::solid_light())
            }
            "solid-dark" | "solid dark" | "besos-dark" | "besos dark" | "besos solid dark" | "dark" => {
                Some(Self::solid_dark())
            }
            "glass-light" | "glass light" | "besos-glass-light" | "besos glass light" => {
                Some(Self::glass_light())
            }
            "glass-dark" | "glass dark" | "besos-glass-dark" | "besos glass dark" => {
                Some(Self::glass_dark())
            }
            _ => None,
        }
    }

    /// Returns the official BesOS Solid Dark preset (`solid-dark`).
    pub fn dark() -> Self {
        Self::solid_dark()
    }
}

impl Default for BesTheme {
    /// Defaults to the official BesOS Solid Light preset (`solid-light`).
    fn default() -> Self {
        Self::solid_light()
    }
}
