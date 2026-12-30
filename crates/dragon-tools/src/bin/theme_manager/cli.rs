//! Clap argument definitions and GUI mode routing for `bes-theme-manager` / `bes-display`.

use std::path::{Path, PathBuf};
use clap::Parser;

/// Selects which graphical application window to present.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuiMode {
    /// Appearance app: Light/Dark toggle switch + image browser + background preview.
    Appearance,
    /// Display Settings app: Multi-monitor layout, resolution, refresh rate, rotation & scale.
    DisplaySettings,
}

/// Resolves the target GUI application from explicit CLI flags or the invoked binary name (`argv[0]`).
pub fn resolve_gui_mode(
    argv0: Option<&str>,
    flag_appearance: bool,
    flag_display_settings: bool,
) -> GuiMode {
    if flag_display_settings {
        return GuiMode::DisplaySettings;
    }
    if flag_appearance {
        return GuiMode::Appearance;
    }
    if let Some(raw) = argv0 {
        let bin = Path::new(raw)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(raw)
            .to_ascii_lowercase();
        if bin.contains("display") {
            return GuiMode::DisplaySettings;
        }
    }
    GuiMode::Appearance
}

#[derive(Parser, Debug)]
#[command(
    name = "bes-appearance",
    author = "BesOS Project",
    version = "0.2.0",
    about = "BesOS Appearance & Display Settings: Light/Dark theme, desktop backgrounds, and multi-monitor layout"
)]
pub struct Cli {
    /// Launch the Appearance window (Light/Dark theme toggle + background image browser & preview)
    #[arg(long)]
    pub appearance: bool,

    /// Launch the Display Settings window (multi-monitor layout, resolution, rotation & scaling)
    #[arg(long)]
    pub display_settings: bool,
    /// List all available themes (presets and custom)
    #[arg(short, long)]
    pub list: bool,

    /// Show current active theme and component color breakdown
    #[arg(short, long)]
    pub status: bool,

    /// Apply theme by name or ID (solid-light, solid-dark, glass-light, glass-dark)
    #[arg(long)]
    pub set: Option<String>,

    /// Toggle translucent glass surface style on or off (preserves Light/Dark mode)
    #[arg(long)]
    pub glass: Option<bool>,

    /// Flip Light <-> Dark color mode while preserving Solid/Glass surface and active-border state
    #[arg(long)]
    pub toggle_mode: bool,

    /// Flip Solid <-> Frosted Glass surface style while preserving Light/Dark mode and active-border state
    #[arg(long)]
    pub toggle_glass: bool,

    /// Toggle opt-in 2px accent active-window focus border (disabled by default)
    #[arg(long)]
    pub active_border: Option<bool>,

    /// Set system-wide accent color: teal, red, orange, yellow, green, blue, purple, pink, or gray
    #[arg(long)]
    pub accent: Option<String>,

    /// Change color of a specific component: "window", "taskbar", "menu", "terminal", or "accent"
    #[arg(long)]
    pub component: Option<String>,

    /// Color hex code to apply with --component (e.g. "#424952" or "00A896")
    #[arg(long)]
    pub hex: Option<String>,

    /// Save current configuration as a new custom theme with the given name
    #[arg(long)]
    pub save: Option<String>,

    /// Delete a user-created custom theme by ID
    #[arg(long)]
    pub delete: Option<String>,

    /// Reset current active theme to official factory defaults
    #[arg(long)]
    pub reset: bool,

    /// Set desktop wallpaper path
    #[arg(long)]
    pub wallpaper: Option<String>,

    /// Customize default background solid fill hex color (e.g. "#1E293B")
    #[arg(long)]
    pub bg_color: Option<String>,

    /// Customize default background Bearded Dragon logo hex color (e.g. "#00A896")
    #[arg(long)]
    pub logo_color: Option<String>,

    /// Check connected displays and print current layout and settings
    #[arg(long)]
    pub displays: bool,

    /// Choose multi-display layout mode: "mirrored" or "expanded"
    #[arg(long)]
    pub display_mode: Option<String>,

    /// Select display to inspect or configure (e.g. "eDP-1", "HDMI-A-1")
    #[arg(long)]
    pub display: Option<String>,

    /// Enable or disable video output on the specified display
    #[arg(long)]
    pub display_active: Option<bool>,

    /// Set the specified display as primary
    #[arg(long)]
    pub primary: Option<String>,

    /// Set resolution for the specified display (e.g. "1920x1080", "2560x1440")
    #[arg(long)]
    pub resolution: Option<String>,

    /// Set refresh rate in Hz for the specified display (e.g. 60, 120, 144)
    #[arg(long)]
    pub rate: Option<u32>,

    /// Set rotation: "normal", "clockwise" (90°), "inverted" (180°), "counter-clockwise" (270°)
    #[arg(long)]
    pub rotation: Option<String>,

    /// Set UI scale factor (e.g. 1.0, 1.25, 1.5, 2.0)
    #[arg(long)]
    pub scale: Option<f64>,

    /// Apply and persist all display settings to the desktop environment
    #[arg(long)]
    pub apply_displays: bool,

    /// Reconcile weston.ini, GTK stylesheets/DPI, and terminal configs from saved user settings on boot
    #[arg(long)]
    pub restore_session: bool,

    /// Restore persisted multi-monitor display settings (displays.toml) live into the active compositor
    #[arg(long)]
    pub restore_displays: bool,

    /// Set screen brightness percentage (10-100) via hardware backlight or compositor fallback
    #[arg(long, value_name = "PERCENT")]
    pub brightness: Option<u32>,

    /// Adjust screen brightness by a relative percentage step (e.g. -10 or +10)
    #[arg(long, value_name = "DELTA", allow_hyphen_values = true)]
    pub brightness_step: Option<i32>,

    /// Run in command-line mode without opening graphical window
    #[arg(long)]
    pub cli: bool,

    /// Deploy all desktop theme defaults (dark/light themes, active mode, background, terminal profile)
    #[arg(long, num_args = 0..=1, value_name = "TARGET_DIR")]
    pub deploy_defaults: Option<Option<PathBuf>>,

    /// Target desktop configuration directory for --deploy-defaults (defaults to active user ~/.config/besos)
    #[arg(long)]
    pub target_dir: Option<PathBuf>,

    /// Export canonical theme templates (dark.toml, light.toml, terminal.default.toml, background.ron) into specified directory
    #[arg(long)]
    pub export_defaults: Option<PathBuf>,
}
