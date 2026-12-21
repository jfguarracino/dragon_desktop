//! Core window layout primitives (`AnchorZone`, `WmRect`, `PanelReserve`, `WmConfig`)
//! and `taskbar.toml` / `tiling.toml` config loading.

use crate::config::{besos_user_config_dir, find_besos_config_file, parse_toml_kv};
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WmConfig {
    pub auto_tile: bool,
    pub tile_gap: i32,
}

impl Default for WmConfig {
    fn default() -> Self {
        Self {
            auto_tile: false,
            tile_gap: 6,
        }
    }
}

/// Reads panel reservation `(top, bottom, left, right)` from `taskbar.toml`.
pub fn load_panel_reserve() -> PanelReserve {
    let Some((path, _)) = find_besos_config_file("taskbar.toml") else {
        return PanelReserve::default_bottom_taskbar();
    };
    let Ok(txt) = fs::read_to_string(&path) else {
        return PanelReserve::default_bottom_taskbar();
    };

    let mut is_dock = false;
    let mut pos = "bottom".to_string();
    let mut size_preset = String::new();
    let mut parsed_size: i32 = 48;
    let mut auto_hide = false;

    for (k, v) in parse_toml_kv(&txt) {
        let vl = v.to_ascii_lowercase();
        match k.as_str() {
            "mode" => is_dock = vl == "dock",
            "position" => pos = vl,
            "panel_size" => size_preset = vl,
            "size" => {
                if let Ok(n) = vl.parse::<i32>() {
                    parsed_size = n.clamp(28, 128);
                }
            }
            "auto_hide" => auto_hide = vl == "true",
            _ => {}
        }
    }

    if auto_hide {
        return PanelReserve {
            top: 0,
            bottom: 0,
            left: 0,
            right: 0,
        };
    }

    let (scale, size_px) = if size_preset == "large" || parsed_size >= 85 {
        (2.0_f64, if parsed_size >= 85 { parsed_size } else { 96 })
    } else if size_preset == "medium" || (60..=84).contains(&parsed_size) {
        (
            1.5_f64,
            if (60..=84).contains(&parsed_size) {
                parsed_size
            } else {
                72
            },
        )
    } else {
        (
            1.0_f64,
            if (36..60).contains(&parsed_size) {
                parsed_size
            } else {
                48
            },
        )
    };

    let dock_margin = if is_dock {
        (8.0 * scale + 0.5) as i32
    } else {
        0
    };
    let thick = size_px + dock_margin * 2;
    match pos.as_str() {
        "top" => PanelReserve { top: thick, bottom: 0, left: 0, right: 0 },
        "left" => PanelReserve { top: 0, bottom: 0, left: thick, right: 0 },
        "right" => PanelReserve { top: 0, bottom: 0, left: 0, right: thick },
        _ => PanelReserve { top: 0, bottom: thick, left: 0, right: 0 },
    }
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

/// Loads `tiling.toml` (defaults to `auto_tile = false`, `tile_gap = 6`).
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
            _ => {}
        }
    }
    cfg
}

pub fn serialize_wm_config_toml(cfg: &WmConfig) -> String {
    format!(
        "auto_tile = {}\ntile_gap = {}\n",
        if cfg.auto_tile { "true" } else { "false" },
        cfg.tile_gap.clamp(0, 32)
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
