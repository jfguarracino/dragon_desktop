//! BesOS Theme, Taskbar/Dock Layout Configuration & Geometry Hit-Testing.

mod geometry;
mod loader;
#[cfg(test)]
mod tests;

pub use geometry::{
    compute_panel_dimensions, compute_panel_dimensions_full, get_desktop_reserved_margins,
    get_panel_slot_rect, get_panel_slot_rect_full, hit_test_panel_slot, hit_test_panel_slot_full,
    is_in_dock_transparent_panel_bluetooth_tray, is_in_dock_transparent_panel_network_tray,
    is_in_panel_bluetooth_tray, is_in_panel_network_tray, is_in_trash_region,
    workspace_pills_reserve,
};
pub use loader::{load_shell_configs, shell_config_stamps_changed};

use dragon_common::accent::AccentColor;
use dragon_common::config::{parse_hex_rgb, Rgb};
use std::fs;
use std::path::Path;

pub const BES_MODE_TASKBAR: i32 = 0;
pub const BES_MODE_DOCK: i32 = 1;
pub const BES_MODE_FLOATING: i32 = 2;

pub const BES_POS_TOP: i32 = 0;
pub const BES_POS_BOTTOM: i32 = 1;
pub const BES_POS_LEFT: i32 = 2;
pub const BES_POS_RIGHT: i32 = 3;

pub const BES_SIZE_SMALL: i32 = 0;
pub const BES_SIZE_MEDIUM: i32 = 1;
pub const BES_SIZE_LARGE: i32 = 2;

pub const DEFAULT_WALLPAPER_SVG: &str = "/usr/share/backgrounds/besos/besos-wallpaper-dark.svg";

#[derive(Clone)]
pub struct BesThemeState {
    pub id: String,
    pub is_dark: bool,
    pub is_glass: bool,
    pub accent_color: AccentColor,
    pub window_bg: Rgb,
    pub taskbar_bg: Rgb,
    pub menu_bg: Rgb,
    pub border: Rgb,
    pub accent: Rgb,
    pub menu_accent: Rgb,
}

impl BesThemeState {
    pub fn light_default() -> Self {
        let fb = Rgb::new(0.96, 0.96, 0.98);
        Self {
            id: "solid-light".to_string(),
            is_dark: false,
            is_glass: false,
            accent_color: AccentColor::Teal,
            window_bg: parse_hex_rgb("#F4F6F9", fb),
            taskbar_bg: parse_hex_rgb("#E7ECF2", fb),
            menu_bg: parse_hex_rgb("#FFFFFF", fb),
            border: parse_hex_rgb("#D4DCE6", fb),
            accent: parse_hex_rgb("#014D4E", fb),
            menu_accent: parse_hex_rgb("#014D4E", fb),
        }
    }

    pub fn dark_default() -> Self {
        let fb = Rgb::new(0.10, 0.12, 0.15);
        Self {
            id: "solid-dark".to_string(),
            is_dark: true,
            is_glass: false,
            accent_color: AccentColor::Teal,
            window_bg: parse_hex_rgb("#1A1F26", fb),
            taskbar_bg: parse_hex_rgb("#222832", fb),
            menu_bg: parse_hex_rgb("#2B3340", fb),
            border: parse_hex_rgb("#343D4B", fb),
            accent: parse_hex_rgb("#00A896", fb),
            menu_accent: parse_hex_rgb("#00A896", fb),
        }
    }
}

/// Normalizes a configured desktop wallpaper path while preserving native `.svg`
/// assets (zero `.png` duplication) and migrating legacy missing `.png` references
/// for built-in BesOS wallpapers transparently to their `.svg` originals.
pub fn resolve_wallpaper_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return DEFAULT_WALLPAPER_SVG.to_string();
    }
    if let Some(stem) = trimmed.strip_suffix(".png") {
        let p = Path::new(trimmed);
        if !p.is_file() {
            let svg_candidate = format!("{}.svg", stem);
            if Path::new(&svg_candidate).is_file()
                || trimmed.starts_with("/usr/share/backgrounds/besos/")
            {
                return svg_candidate;
            }
        }
    }
    trimmed.to_string()
}

#[derive(Clone)]
pub struct BesBackgroundState {
    pub wallpaper_path: String,
    pub color: Rgb,
}

impl BesBackgroundState {
    pub fn dark_default() -> Self {
        let fb = Rgb::new(0.26, 0.29, 0.32);
        Self {
            wallpaper_path: DEFAULT_WALLPAPER_SVG.to_string(),
            color: parse_hex_rgb("#424952", fb),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BesTaskbarState {
    pub mode: i32,
    pub position: i32,
    pub size_preset: i32,
    pub auto_hide: bool,
    pub size_px: i32,
    pub icon_px: i32,
    pub corner_radius: i32,
    pub opacity: f64,
    pub scale: f64,
}

impl BesTaskbarState {
    /// Canonical Dragon default: Floating Bottom Bar (`56px` Medium height, `38px` icons, `14px` radius),
    /// auto-docking edge-to-edge whenever a window is maximized on the active workspace.
    pub const fn default_floating_bar() -> Self {
        Self {
            mode: BES_MODE_FLOATING,
            position: BES_POS_BOTTOM,
            size_preset: BES_SIZE_MEDIUM,
            auto_hide: false,
            size_px: 56,
            icon_px: 38,
            corner_radius: 14,
            opacity: 0.96,
            scale: 1.25,
        }
    }

    pub const fn default_small_taskbar() -> Self {
        Self {
            mode: BES_MODE_TASKBAR,
            position: BES_POS_BOTTOM,
            size_preset: BES_SIZE_SMALL,
            auto_hide: false,
            size_px: 48,
            icon_px: 40,
            corner_radius: 0,
            opacity: 0.95,
            scale: 1.0,
        }
    }

    /// Returns `true` for full-bar modes (`FloatingBar` and classic `Taskbar`), `false` for `Dock`.
    #[inline]
    pub const fn is_bar_mode(self) -> bool {
        self.mode != BES_MODE_DOCK
    }

    /// Returns `true` when configured in Dragon's detached `FloatingBar` mode.
    #[inline]
    pub const fn is_floating_bar(self) -> bool {
        self.mode == BES_MODE_FLOATING
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelDimensions {
    pub pw: i32,
    pub ph: i32,
    pub px: i32,
    pub py: i32,
    pub dw: i32,
    pub dh: i32,
}

/// Exact rendered hit bounding boxes `(x0, y0, x1, y1)` for clickable tray indicators
/// (unified Quick Settings status pill + individual Bluetooth, Volume, and Network slots).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrayHitRects {
    pub pill: Option<(f64, f64, f64, f64)>,
    pub bt: Option<(f64, f64, f64, f64)>,
    pub vol: Option<(f64, f64, f64, f64)>,
    pub net: Option<(f64, f64, f64, f64)>,
}

impl TrayHitRects {
    pub const fn empty() -> Self {
        Self {
            pill: None,
            bt: None,
            vol: None,
            net: None,
        }
    }

    fn contains(rect: Option<(f64, f64, f64, f64)>, x: i32, y: i32) -> bool {
        rect.is_some_and(|(x0, y0, x1, y1)| {
            let (fx, fy) = (x as f64, y as f64);
            fx >= x0 && fx <= x1 && fy >= y0 && fy <= y1
        })
    }

    pub fn hit_pill(self, x: i32, y: i32) -> bool {
        Self::contains(self.pill, x, y)
    }

    pub fn hit_bt(self, x: i32, y: i32) -> bool {
        Self::contains(self.bt, x, y)
    }

    pub fn hit_vol(self, x: i32, y: i32) -> bool {
        Self::contains(self.vol, x, y)
    }

    pub fn hit_net(self, x: i32, y: i32) -> bool {
        Self::contains(self.net, x, y)
    }

    pub fn hit_any(self, x: i32, y: i32) -> bool {
        self.hit_pill(x, y) || self.hit_bt(x, y) || self.hit_vol(x, y) || self.hit_net(x, y)
    }
}

pub fn is_live_iso() -> bool {
    let home_live = std::env::var("HOME")
        .ok()
        .map(|h| Path::new(&h).join("Desktop/install-besos.desktop").exists())
        .unwrap_or(false);
    Path::new("/run/besos-live").exists()
        || home_live
        || Path::new("/root/Desktop/install-besos.desktop").exists()
}

pub fn is_trash_non_empty() -> bool {
    let home = std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/root".to_string());
    let trash_dir = Path::new(&home).join(".local/share/Trash/files");
    let Ok(rd) = fs::read_dir(trash_dir) else {
        return false;
    };
    for ent in rd.flatten() {
        if let Some(name) = ent.file_name().to_str() {
            if !name.starts_with('.') {
                return true;
            }
        }
    }
    false
}
