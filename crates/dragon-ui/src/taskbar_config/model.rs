//! ==============================================================================
//! BesOS Taskbar & Dock Configuration Data Models (`model.rs`)
//! ==============================================================================
//!
//! Encapsulates the visual paradigm (Windows-style Taskbar vs macOS-style Dock),
//! screen border placement, dimensions, opacity, and persistence serialization.
//! ==============================================================================

use serde::{Deserialize, Serialize};

/// Visual paradigm defining the panel's presentation geometry and applet layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskbarMode {
    /// Full-width edge-to-edge taskbar with traditional start menu, task list, and system tray.
    Taskbar,
    /// Floating, rounded dock centered along the selected screen border.
    Dock,
}

impl std::fmt::Display for TaskbarMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TaskbarMode::Taskbar => write!(f, "Taskbar (Windows-Style)"),
            TaskbarMode::Dock => write!(f, "Dock (macOS-Style)"),
        }
    }
}

/// Physical display edge where the navigation panel is anchored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScreenBorder {
    /// Bottom of the screen (default for Windows-style and macOS docks)
    Bottom,
    /// Top of the screen (traditional menu bar position)
    Top,
    /// Left vertical edge
    Left,
    /// Right vertical edge
    Right,
}

impl std::fmt::Display for ScreenBorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScreenBorder::Bottom => write!(f, "Bottom"),
            ScreenBorder::Top => write!(f, "Top"),
            ScreenBorder::Left => write!(f, "Left"),
            ScreenBorder::Right => write!(f, "Right"),
        }
    }
}

/// Size preset controlling taskbar/dock thickness and icon scaling:
/// - `Small`  (1.0x): 48px bar, 40px icons (baseline)
/// - `Medium` (1.5x): 72px bar, 60px icons
/// - `Large`  (2.0x): 96px bar, 80px icons
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelSize {
    #[default]
    Small,
    Medium,
    Large,
}

impl PanelSize {
    /// Returns the icon and bar multiplier relative to the baseline (`Small = 1.0x`).
    pub const fn scale_factor(self) -> f64 {
        match self {
            PanelSize::Small => 1.0,
            PanelSize::Medium => 1.5,
            PanelSize::Large => 2.0,
        }
    }

    /// Returns panel thickness in pixels (`48`, `72`, `96`).
    pub const fn panel_px(self) -> u32 {
        match self {
            PanelSize::Small => 48,
            PanelSize::Medium => 72,
            PanelSize::Large => 96,
        }
    }

    /// Returns launcher icon size in pixels (`40`, `60`, `80`).
    pub const fn icon_px(self) -> u32 {
        match self {
            PanelSize::Small => 40,
            PanelSize::Medium => 60,
            PanelSize::Large => 80,
        }
    }

    /// Parses size preset strings (`small`, `medium`, `large`, `1x`, `1.5x`, `2x`).
    pub fn from_str_lossy(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "small" | "sm" | "s" | "1x" | "1.0x" | "1" => Some(PanelSize::Small),
            "medium" | "med" | "m" | "1.5x" | "1.5" => Some(PanelSize::Medium),
            "large" | "lg" | "l" | "2x" | "2.0x" | "2" => Some(PanelSize::Large),
            _ => None,
        }
    }

    /// Maps an arbitrary pixel thickness to the nearest canonical preset.
    pub fn from_pixels(px: u32) -> Self {
        if px < 60 {
            PanelSize::Small
        } else if px <= 84 {
            PanelSize::Medium
        } else {
            PanelSize::Large
        }
    }
}

impl std::fmt::Display for PanelSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PanelSize::Small => write!(f, "Small (1.0x)"),
            PanelSize::Medium => write!(f, "Medium (1.5x)"),
            PanelSize::Large => write!(f, "Large (2.0x)"),
        }
    }
}

/// Persistent configuration model representing user taskbar preferences.
/// Serialized to TOML under `~/.config/besos/taskbar.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskbarConfig {
    /// Visual style: Windows-style Taskbar or macOS-style Dock
    pub mode: TaskbarMode,
    /// Screen border where the panel is docked
    pub position: ScreenBorder,
    /// Whether the panel automatically hides when windows overlap or pointer leaves
    pub auto_hide: bool,
    /// Size preset (`Small = 1.0x`, `Medium = 1.5x`, `Large = 2.0x`)
    #[serde(default)]
    pub panel_size: PanelSize,
    /// Panel thickness / height in pixels (48px Small, 72px Medium, 96px Large)
    #[serde(default = "default_size")]
    pub size: u32,
    /// Launcher icon size in pixels (40px Small, 60px Medium, 80px Large)
    #[serde(default = "default_icon_size")]
    pub icon_size: u32,
    /// Background opacity factor [0.0, 1.0]
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    /// Corner curvature radius in pixels (0 for edge-to-edge, 18 for floating dock)
    #[serde(default = "default_corner_radius")]
    pub corner_radius: u32,
    /// Flag indicating whether panel spans the full border length
    #[serde(default = "default_expand_to_edges")]
    pub expand_to_edges: bool,
    /// Timestamp string tracking configuration modifications
    #[serde(default)]
    pub last_updated: Option<String>,
}

fn default_size() -> u32 {
    48
}

fn default_icon_size() -> u32 {
    40
}

fn default_opacity() -> f64 {
    0.95
}

fn default_corner_radius() -> u32 {
    0
}

fn default_expand_to_edges() -> bool {
    true
}

impl Default for TaskbarConfig {
    /// Canonical default: Bottom-docked, Small (48px / 40px icons), edge-to-edge Windows-style taskbar
    fn default() -> Self {
        Self {
            mode: TaskbarMode::Taskbar,
            position: ScreenBorder::Bottom,
            auto_hide: false,
            panel_size: PanelSize::Small,
            size: 48,
            icon_size: 40,
            opacity: 0.95,
            corner_radius: 0,
            expand_to_edges: true,
            last_updated: None,
        }
    }
}

impl TaskbarConfig {
    /// Switches the visual mode and applies the corresponding recommended geometry:
    /// - `Taskbar`: `expand_to_edges = true`, `corner_radius = 0`, keeps active `panel_size`.
    /// - `Dock`: `expand_to_edges = false`, `corner_radius = 18`, keeps active `panel_size`.
    pub fn set_mode(&mut self, mode: TaskbarMode) {
        self.mode = mode;
        self.size = self.panel_size.panel_px();
        self.icon_size = self.panel_size.icon_px();
        match mode {
            TaskbarMode::Taskbar => {
                self.expand_to_edges = true;
                self.corner_radius = 0;
            }
            TaskbarMode::Dock => {
                self.expand_to_edges = false;
                self.corner_radius = 18;
            }
        }
    }

    /// Updates panel thickness and launcher icon dimensions from a canonical size preset.
    pub fn set_panel_size(&mut self, panel_size: PanelSize) {
        self.panel_size = panel_size;
        self.size = panel_size.panel_px();
        self.icon_size = panel_size.icon_px();
    }

    /// Applies an explicit pixel size (clamped cleanly) and derives matching icon dimensions.
    pub fn set_custom_size(&mut self, px: u32) {
        let clamped = px.clamp(32, 96);
        self.panel_size = PanelSize::from_pixels(clamped);
        self.size = clamped;
        self.icon_size = ((clamped as f64) * (40.0 / 48.0)).round() as u32;
    }
}
