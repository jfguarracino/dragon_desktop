//! Declarative Dragon Desktop theme specification, contrast assessment,
//! canonical tonal palettes, and safe input slugification.

use serde::{Deserialize, Serialize};
use dragon_common::accent::AccentColor;
use crate::color::ColorRgb;
use crate::theme_model::component::ComponentType;

/// Declarative desktop theme specification serialized to TOML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BesTheme {
    /// User-visible display name (e.g., "Solid Light", "Solid Dark", "Glass Light", "Glass Dark")
    pub name: String,
    /// Filesystem-safe identifier used for directory and configuration naming
    pub id: String,
    /// Flag indicating whether this is an immutable built-in system preset
    #[serde(default)]
    pub is_preset: bool,
    /// Primary window canvas and unified borderless titlebar background color (#RRGGBB)
    pub window_color: String,
    /// Recessed chrome and panel surface background color (#RRGGBB)
    pub taskbar_color: String,
    /// Elevated card, popup, and menu surface color (#RRGGBB)
    pub menu_color: String,
    /// Terminal background color (#RRGGBB)
    pub terminal_color: String,
    /// Terminal opacity factor: strictly 1.00 (100% solid opaque)
    #[serde(default = "default_terminal_opacity")]
    pub terminal_opacity: f64,
    /// Window frame hairline outline border color (#RRGGBB)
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
    /// Opt-in 2px active-window focus border (disabled by default; quiet 1px hairline when off)
    #[serde(default)]
    pub active_window_border: bool,
    /// Named system-wide accent color (`"teal"`, `"red"`, `"orange"`, `"yellow"`, `"green"`,
    /// `"blue"`, `"purple"`, `"pink"`, `"gray"`). Defaults to `"teal"`.
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
}

fn default_accent_color() -> String {
    AccentColor::Teal.as_str().to_string()
}

fn default_terminal_opacity() -> f64 {
    1.00
}
fn default_window_border() -> String {
    "#343D4B".to_string()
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

    /// Returns a copy of this theme with the opt-in 2px active-window focus border toggled.
    pub fn with_active_window_border(mut self, enabled: bool) -> Self {
        self.active_window_border = enabled;
        self
    }

    /// Resolves the active named system [`AccentColor`] (falling back cleanly to hex inference or `Teal`).
    pub fn accent_color(&self) -> AccentColor {
        if let Some(c) = AccentColor::from_name(&self.accent_color) {
            if c != AccentColor::Teal || self.accent_color.trim().eq_ignore_ascii_case("teal") {
                return c;
            }
        }
        AccentColor::from_hex_hint(&self.taskbar_accent).unwrap_or(AccentColor::Teal)
    }

    /// Applies `color` across `accent_color`, `taskbar_accent`, `menu_accent`, and `terminal_prompt`,
    /// automatically selecting the lighter luminous shade when this theme is in Dark Mode.
    pub fn with_accent_color(mut self, color: AccentColor) -> Self {
        let primary = color.hex_for_theme(self.is_dark()).to_string();
        self.accent_color = color.as_str().to_string();
        self.taskbar_accent = primary.clone();
        self.menu_accent = primary;
        self.terminal_prompt = color.hex_for_theme(true).to_string();
        self
    }

    /// Returns the four canonical Dragon Desktop themes:
    /// 1. `solid-light` (default): Alabaster mist `#F4F6F9` base, `#FFFFFF` cards, `#E7ECF2` chrome, Pine Teal `#014D4E`.
    /// 2. `solid-dark`: Deep ink-slate `#1A1F26` base, `#222832` cards, `#2B3340` controls, Mint Teal `#00A896`.
    /// 3. `glass-light`: High-legibility translucent frosted alabaster surfaces with Pine Teal `#014D4E`.
    /// 4. `glass-dark`: High-legibility translucent frosted ink-slate surfaces with Mint Teal `#00A896`.
    pub fn built_in_presets() -> Vec<BesTheme> {
        vec![
            Self::solid_light(),
            Self::solid_dark(),
            Self::glass_light(),
            Self::glass_dark(),
        ]
    }

    /// Canonical default Dragon Solid Light preset (`solid-light` / `dragon-light`).
    pub fn solid_light() -> Self {
        BesTheme {
            name: "Solid Light".to_string(),
            id: "solid-light".to_string(),
            is_preset: true,
            window_color: "#F4F6F9".to_string(),
            taskbar_color: "#E7ECF2".to_string(),
            menu_color: "#FFFFFF".to_string(),
            terminal_color: "#1A1F26".to_string(),
            terminal_opacity: 1.00,
            window_border: "#D4DCE6".to_string(),
            taskbar_accent: "#014D4E".to_string(),
            menu_accent: "#014D4E".to_string(),
            terminal_prompt: "#00A896".to_string(),
            wallpaper: None,
            glass: false,
            active_window_border: false,
            accent_color: AccentColor::Teal.as_str().to_string(),
        }
    }

    /// Canonical Dragon Solid Dark preset (`solid-dark` / `dragon-dark`).
    pub fn solid_dark() -> Self {
        BesTheme {
            name: "Solid Dark".to_string(),
            id: "solid-dark".to_string(),
            is_preset: true,
            window_color: "#1A1F26".to_string(),
            taskbar_color: "#222832".to_string(),
            menu_color: "#2B3340".to_string(),
            terminal_color: "#14181E".to_string(),
            terminal_opacity: 1.00,
            window_border: "#343D4B".to_string(),
            taskbar_accent: "#00A896".to_string(),
            menu_accent: "#00A896".to_string(),
            terminal_prompt: "#00A896".to_string(),
            wallpaper: None,
            glass: false,
            active_window_border: false,
            accent_color: AccentColor::Teal.as_str().to_string(),
        }
    }

    /// Canonical Dragon Glass Light preset (`glass-light` / `dragon-glass-light`).
    pub fn glass_light() -> Self {
        BesTheme {
            name: "Glass Light".to_string(),
            id: "glass-light".to_string(),
            is_preset: true,
            window_color: "#F4F6F9".to_string(),
            taskbar_color: "#E7ECF2".to_string(),
            menu_color: "#FFFFFF".to_string(),
            terminal_color: "#1A1F26".to_string(),
            terminal_opacity: 1.00,
            window_border: "#D4DCE6".to_string(),
            taskbar_accent: "#014D4E".to_string(),
            menu_accent: "#014D4E".to_string(),
            terminal_prompt: "#00A896".to_string(),
            wallpaper: None,
            glass: true,
            active_window_border: false,
            accent_color: AccentColor::Teal.as_str().to_string(),
        }
    }

    /// Canonical Dragon Glass Dark preset (`glass-dark` / `dragon-glass-dark`).
    pub fn glass_dark() -> Self {
        BesTheme {
            name: "Glass Dark".to_string(),
            id: "glass-dark".to_string(),
            is_preset: true,
            window_color: "#1A1F26".to_string(),
            taskbar_color: "#222832".to_string(),
            menu_color: "#2B3340".to_string(),
            terminal_color: "#14181E".to_string(),
            terminal_opacity: 1.00,
            window_border: "#343D4B".to_string(),
            taskbar_accent: "#00A896".to_string(),
            menu_accent: "#00A896".to_string(),
            terminal_prompt: "#00A896".to_string(),
            wallpaper: None,
            glass: true,
            active_window_border: false,
            accent_color: AccentColor::Teal.as_str().to_string(),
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

    /// Selects one of the four official themes with the requested system [`AccentColor`].
    pub fn for_mode_with_accent(dark: bool, glass: bool, accent: AccentColor) -> Self {
        Self::for_mode(dark, glass).with_accent_color(accent)
    }

    /// Resolves a theme preset by canonical ID (`solid-light`, `solid-dark`, `glass-light`,
    /// `glass-dark`), Dragon alias (`dragon-light`, `dragon-dark`, `dragon-glass-light`,
    /// `dragon-glass-dark`), display name, or legacy BesOS alias.
    pub fn resolve_preset(query: &str) -> Option<Self> {
        match query.trim().to_ascii_lowercase().as_str() {
            "solid-light"
            | "solid light"
            | "dragon-light"
            | "dragon light"
            | "besos-light"
            | "besos light"
            | "besos solid light"
            | "light" => Some(Self::solid_light()),
            "solid-dark"
            | "solid dark"
            | "dragon-dark"
            | "dragon dark"
            | "besos-dark"
            | "besos dark"
            | "besos solid dark"
            | "dark" => Some(Self::solid_dark()),
            "glass-light"
            | "glass light"
            | "dragon-glass-light"
            | "dragon glass light"
            | "besos-glass-light"
            | "besos glass light" => Some(Self::glass_light()),
            "glass-dark"
            | "glass dark"
            | "dragon-glass-dark"
            | "dragon glass dark"
            | "besos-glass-dark"
            | "besos glass dark" => Some(Self::glass_dark()),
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
