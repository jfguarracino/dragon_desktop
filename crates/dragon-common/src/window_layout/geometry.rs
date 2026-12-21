//! Core window layout primitives (`AnchorZone`, `WmRect`, `PanelReserve`, `WmConfig`)
//! and `taskbar.toml` / `tiling.toml` config loading.

use crate::config::{besos_user_config_dir, find_besos_config_file, parse_toml_kv};
use crate::paths::runtime_file_path_any;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorZone {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Maximize,
}

impl AnchorZone {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
            Self::Maximize => "maximize",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "left" | "l" => Some(Self::Left),
            "right" | "r" => Some(Self::Right),
            "top" | "t" => Some(Self::Top),
            "bottom" | "b" => Some(Self::Bottom),
            "top-left" | "topleft" | "tl" | "nw" => Some(Self::TopLeft),
            "top-right" | "topright" | "tr" | "ne" => Some(Self::TopRight),
            "bottom-left" | "bottomleft" | "bl" | "sw" => Some(Self::BottomLeft),
            "bottom-right" | "bottomright" | "br" | "se" => Some(Self::BottomRight),
            "maximize" | "max" | "full" => Some(Self::Maximize),
            _ => None,
        }
    }
}

impl std::str::FromStr for AnchorZone {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepDir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WmRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelReserve {
    pub top: i32,
    pub bottom: i32,
    pub left: i32,
    pub right: i32,
}

impl PanelReserve {
    pub const fn default_bottom_taskbar() -> Self {
        Self {
            top: 0,
            bottom: 48,
            left: 0,
            right: 0,
        }
    }

    /// Default bottom Floating Bar reserve (`42px` bar + `8px` outer margin when floating,
    /// or `42px` flush edge-to-edge when auto-docked under a maximized window).
    pub const fn default_floating_bar(docked: bool) -> Self {
        Self {
            top: 0,
            bottom: if docked { 42 } else { 50 },
            left: 0,
            right: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WmConfig {
    pub auto_tile: bool,
    pub tile_gap: i32,
    /// Opt-in centered Dragon Spotlight launcher on `Super+Space` (disabled by default).
    pub spotlight_enabled: bool,
}

impl Default for WmConfig {
    fn default() -> Self {
        Self {
            auto_tile: false,
            tile_gap: 8,
            spotlight_enabled: false,
        }
    }
}

/// Returns the effective window gap for `zone`: `0px` for `AnchorZone::Maximize` (flush
/// edge-to-edge), otherwise `tile_gap` clamped to `0..=32`.
pub const fn effective_anchor_gap(zone: AnchorZone, tile_gap: i32) -> i32 {
    if matches!(zone, AnchorZone::Maximize) {
        return 0;
    }
    if tile_gap < 0 {
        0
    } else if tile_gap > 32 {
        32
    } else {
        tile_gap
    }
}

/// Runtime sequence file bumped by `dragon-wm` when `Super+Space` triggers Dragon Spotlight.
pub fn spotlight_trigger_path() -> PathBuf {
    runtime_file_path_any(
        &["DRAGON_SPOTLIGHT_PATH", "BESOS_SPOTLIGHT_PATH"],
        "dragon-spotlight.seq",
    )
}

/// Parses panel reservation `(top, bottom, left, right)` from `taskbar.toml` text.
/// When `docked_for_maximized` is `true`, Floating Bar mode collapses its outer margin so
/// maximized windows sit flush against the auto-docked panel edge.
pub fn parse_panel_reserve_toml(txt: &str, docked_for_maximized: bool) -> PanelReserve {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mode {
        Floating,
        Taskbar,
        Dock,
    }

    let mut mode = Mode::Floating;
    let mut pos = "bottom".to_string();
    let mut size_preset = String::new();
    let mut parsed_size: Option<i32> = None;
    let mut auto_hide = false;

    for (k, v) in parse_toml_kv(txt) {
        let vl = v.to_ascii_lowercase();
        match k.as_str() {
            "mode" => {
                mode = match vl.as_str() {
                    "dock" => Mode::Dock,
                    "taskbar" => Mode::Taskbar,
                    _ => Mode::Floating,
                };
            }
            "position" => pos = vl,
            "panel_size" => size_preset = vl,
            "size" => {
                if let Ok(n) = vl.parse::<i32>() {
                    parsed_size = Some(n.clamp(28, 128));
                }
            }
            "auto_hide" => auto_hide = vl == "true",
            _ => {}
        }
    }

    if auto_hide {
        return PanelReserve { top: 0, bottom: 0, left: 0, right: 0 };
    }

    let (scale, size_px) = match mode {
        Mode::Floating => {
            if size_preset == "large" || parsed_size.is_some_and(|n| n >= 68) {
                (1.5_f64, parsed_size.filter(|&n| n >= 64).unwrap_or(72))
            } else if size_preset == "medium" || parsed_size.is_some_and(|n| (50..68).contains(&n))
            {
                (1.25_f64, parsed_size.filter(|&n| (50..68).contains(&n)).unwrap_or(56))
            } else {
                (1.0_f64, parsed_size.filter(|&n| (32..50).contains(&n)).unwrap_or(42))
            }
        }
        Mode::Taskbar | Mode::Dock => {
            let p = parsed_size.unwrap_or(48);
            if size_preset == "large" || p >= 85 {
                (2.0_f64, if p >= 85 { p } else { 96 })
            } else if size_preset == "medium" || (60..=84).contains(&p) {
                (1.5_f64, if (60..=84).contains(&p) { p } else { 72 })
            } else {
                (1.0_f64, if (36..60).contains(&p) { p } else { 48 })
            }
        }
    };

    let margin = (8.0 * scale + 0.5) as i32;
    let thick = match mode {
        Mode::Dock => size_px + margin * 2,
        Mode::Floating if !docked_for_maximized => size_px + margin,
        Mode::Floating | Mode::Taskbar => size_px,
    };
    match pos.as_str() {
        "top" => PanelReserve { top: thick, bottom: 0, left: 0, right: 0 },
        "left" => PanelReserve { top: 0, bottom: 0, left: thick, right: 0 },
        "right" => PanelReserve { top: 0, bottom: 0, left: 0, right: thick },
        _ => PanelReserve { top: 0, bottom: thick, left: 0, right: 0 },
    }
}

/// Reads panel reservation `(top, bottom, left, right)` from `taskbar.toml`.
pub fn load_panel_reserve_ex(docked_for_maximized: bool) -> PanelReserve {
    let Some((path, _)) = find_besos_config_file("taskbar.toml") else {
        return PanelReserve::default_floating_bar(docked_for_maximized);
    };
    let Ok(txt) = fs::read_to_string(&path) else {
        return PanelReserve::default_floating_bar(docked_for_maximized);
    };
    parse_panel_reserve_toml(&txt, docked_for_maximized)
}

/// Reads normal (floating-aware) panel reservation from `taskbar.toml`.
pub fn load_panel_reserve() -> PanelReserve {
    load_panel_reserve_ex(false)
}

/// Computes usable desktop work area inside an output excluding the reserved panel margin.
pub fn compute_work_area(
    out_x: i32,
    out_y: i32,
    out_w: i32,
    out_h: i32,
    reserve: PanelReserve,
) -> WmRect {
    WmRect {
        x: out_x + reserve.left,
        y: out_y + reserve.top,
        width: (out_w - reserve.left - reserve.right).max(320),
        height: (out_h - reserve.top - reserve.bottom).max(240),
    }
}

/// Loads `tiling.toml` (defaults to `auto_tile = false`, `tile_gap = 8`, `spotlight_enabled = false`).
pub fn load_wm_config() -> WmConfig {
    let Some((path, _)) = find_besos_config_file("tiling.toml") else {
        return WmConfig::default();
    };
    let Ok(txt) = fs::read_to_string(&path) else {
        return WmConfig::default();
    };
    parse_wm_config_toml(&txt)
}

pub fn parse_wm_config_toml(txt: &str) -> WmConfig {
    let mut cfg = WmConfig::default();
    for (k, v) in parse_toml_kv(txt) {
        let vl = v.to_ascii_lowercase();
        match k.as_str() {
            "auto_tile" => cfg.auto_tile = vl == "true",
            "tile_gap" => {
                if let Ok(g) = vl.parse::<i32>() {
                    cfg.tile_gap = g.clamp(0, 32);
                }
            }
            "spotlight_enabled" => cfg.spotlight_enabled = vl == "true",
            _ => {}
        }
    }
    cfg
}

pub fn serialize_wm_config_toml(cfg: &WmConfig) -> String {
    format!(
        "auto_tile = {}\ntile_gap = {}\nspotlight_enabled = {}\n",
        if cfg.auto_tile { "true" } else { "false" },
        cfg.tile_gap.clamp(0, 32),
        if cfg.spotlight_enabled { "true" } else { "false" },
    )
}

/// Computes user config path for `tiling.toml`.
pub fn get_wm_config_save_path() -> PathBuf {
    besos_user_config_dir()
        .map(|d| d.join("tiling.toml"))
        .unwrap_or_else(|| PathBuf::from("/tmp/besos-tiling.toml"))
}

/// Saves `tiling.toml` cleanly into user BesOS config dir.
pub fn save_wm_config(cfg: &WmConfig) -> std::io::Result<()> {
    let p = get_wm_config_save_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(p, serialize_wm_config_toml(cfg))
}
