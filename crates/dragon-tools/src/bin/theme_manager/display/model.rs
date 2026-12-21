//! Multi-monitor display models, standard modes, resolution/rate helpers, and layout calculation.

use dragon_common::display_ipc::resolve_ui_scale_components;
use serde::{Deserialize, Serialize};

/// Cardinal screen orientation transformations supported by DRM/KMS, Weston, and XRandR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayRotation {
    Normal,
    Clockwise90,
    Inverted180,
    CounterClockwise270,
}

impl DisplayRotation {
    pub fn all() -> &'static [DisplayRotation] {
        &[
            DisplayRotation::Normal,
            DisplayRotation::Clockwise90,
            DisplayRotation::Inverted180,
            DisplayRotation::CounterClockwise270,
        ]
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            DisplayRotation::Normal => "Normal (0°)",
            DisplayRotation::Clockwise90 => "90° Clockwise (Portrait)",
            DisplayRotation::Inverted180 => "180° Inverted (Flipped)",
            DisplayRotation::CounterClockwise270 => "270° Counter-Clockwise",
        }
    }

    pub fn to_xrandr_str(self) -> &'static str {
        match self {
            DisplayRotation::Normal => "normal",
            DisplayRotation::Clockwise90 => "right",
            DisplayRotation::Inverted180 => "inverted",
            DisplayRotation::CounterClockwise270 => "left",
        }
    }

    /// Wayland `wl_output_transform` integer expected by `weston_output_set_transform`.
    /// Per Wayland spec, `WL_OUTPUT_TRANSFORM_90` (1) is 90° CCW and `270` (3) is 90° CW.
    pub fn to_wl_transform(self) -> u32 {
        match self {
            DisplayRotation::Normal => 0,
            DisplayRotation::Clockwise90 => 3,
            DisplayRotation::Inverted180 => 2,
            DisplayRotation::CounterClockwise270 => 1,
        }
    }

    pub fn from_wl_transform(tf: u32) -> Self {
        match tf & 3 {
            1 => DisplayRotation::CounterClockwise270,
            2 => DisplayRotation::Inverted180,
            3 => DisplayRotation::Clockwise90,
            _ => DisplayRotation::Normal,
        }
    }

    /// Weston `[output]` `transform=` string for persistent `weston.ini` sections.
    pub fn to_weston_transform_str(self) -> &'static str {
        match self {
            DisplayRotation::Normal => "normal",
            DisplayRotation::Clockwise90 => "rotate-270",
            DisplayRotation::Inverted180 => "rotate-180",
            DisplayRotation::CounterClockwise270 => "rotate-90",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "right" | "90" | "rotate-270" | "clockwise90" | "clockwise" => {
                DisplayRotation::Clockwise90
            }
            "inverted" | "180" | "rotate-180" | "inverted180" => DisplayRotation::Inverted180,
            "left" | "270" | "rotate-90" | "counterclockwise270" | "counter-clockwise" => {
                DisplayRotation::CounterClockwise270
            }
            _ => DisplayRotation::Normal,
        }
    }
}

/// Desktop multi-monitor layout topology mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayLayoutMode {
    Single,
    Mirrored,
    Expanded,
}

impl DisplayLayoutMode {
    #[allow(dead_code)]
    pub fn all() -> &'static [DisplayLayoutMode] {
        &[DisplayLayoutMode::Expanded, DisplayLayoutMode::Mirrored]
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            DisplayLayoutMode::Single => "Single Display",
            DisplayLayoutMode::Mirrored => "Mirrored (Duplicate Displays)",
            DisplayLayoutMode::Expanded => "Expanded (Extend Desktop Across Displays)",
        }
    }

    pub fn as_ipc_str(self) -> &'static str {
        match self {
            DisplayLayoutMode::Single => "single",
            DisplayLayoutMode::Mirrored => "mirrored",
            DisplayLayoutMode::Expanded => "expanded",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "mirrored" | "mirror" | "clone" | "duplicate" => DisplayLayoutMode::Mirrored,
            "expanded" | "expand" | "extend" | "extended" => DisplayLayoutMode::Expanded,
            _ => DisplayLayoutMode::Single,
        }
    }
}

/// Metadata and hardware operating modes for an individual display monitor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub name: String,
    pub connected: bool,
    pub enabled: bool,
    pub is_primary: bool,
    pub resolution: (u32, u32),
    pub available_resolutions: Vec<(u32, u32)>,
    pub refresh_rate: u32,
    pub available_refresh_rates: Vec<u32>,
    pub rotation: DisplayRotation,
    pub scale: f64,
    pub position: (i32, i32),
    #[serde(default)]
    pub make_model: String,
    #[serde(default)]
    pub available_modes: Vec<(u32, u32, u32)>,
    #[serde(default)]
    pub preferred_resolution: Option<(u32, u32)>,
    #[serde(default)]
    pub managed_by_compositor: bool,
}

/// Complete configuration schema for all system display outputs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayConfig {
    pub mode: DisplayLayoutMode,
    pub primary: String,
    pub displays: Vec<DisplayInfo>,
}

pub const STANDARD_RESOLUTIONS: &[(u32, u32, &str)] = &[
    (3840, 2160, "3840 × 2160 (4K UHD 16:9)"),
    (2560, 1440, "2560 × 1440 (2K QHD 16:9)"),
    (1920, 1200, "1920 × 1200 (WUXGA 16:10)"),
    (1920, 1080, "1920 × 1080 (Full HD 16:9)"),
    (1680, 1050, "1680 × 1050 (WSXGA+ 16:10)"),
    (1600, 900, "1600 × 900 (HD+ 16:9)"),
    (1440, 900, "1440 × 900 (WXGA+ 16:10)"),
    (1366, 768, "1366 × 768 (HD 16:9)"),
    (1280, 800, "1280 × 800 (WXGA 16:10)"),
    (1280, 720, "1280 × 720 (720p HD 16:9)"),
    (1024, 768, "1024 × 768 (XGA 4:3)"),
];

pub const STANDARD_REFRESH_RATES: &[u32] = &[60, 75, 90, 120, 144, 165, 240];

pub const STANDARD_SCALES: &[(f64, &str)] = &[
    (1.00, "100% (Standard - 1.0x)"),
    (1.25, "125% (Compact HiDPI - 1.25x)"),
    (1.50, "150% (Comfortable - 1.50x)"),
    (1.75, "175% (Large - 1.75x)"),
    (2.00, "200% (HiDPI 2.0x)"),
];

/// Formats a resolution label cleanly, including aspect ratio / name and `(Recommended)` tag.
pub fn format_resolution_label(w: u32, h: u32, preferred: Option<(u32, u32)>) -> String {
    let base = STANDARD_RESOLUTIONS
        .iter()
        .find(|&&(sw, sh, _)| sw == w && sh == h)
        .map(|&(_, _, desc)| desc.to_string())
        .unwrap_or_else(|| {
            let aspect = compute_aspect_label(w, h);
            if aspect.is_empty() {
                format!("{w} × {h}")
            } else {
                format!("{w} × {h} ({aspect})")
            }
        });
    if preferred == Some((w, h)) {
        format!("{base} — Recommended")
    } else {
        base
    }
}

fn compute_aspect_label(w: u32, h: u32) -> String {
    if w == 0 || h == 0 {
        return String::new();
    }
    let mut a = w;
    let mut b = h;
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    let rw = w / a;
    let rh = h / a;
    match (rw, rh) {
        (16, 9) | (683, 384) => "16:9".to_string(),
        (16, 10) | (8, 5) => "16:10".to_string(),
        (4, 3) => "4:3".to_string(),
        (5, 4) => "5:4".to_string(),
        (21, 9) | (64, 27) => "21:9".to_string(),
        (3, 2) => "3:2".to_string(),
        _ if rw <= 32 && rh <= 32 => format!("{rw}:{rh}"),
        _ => String::new(),
    }
}

/// Parses a `/sys/class/drm/card*-*/modes` line (e.g. `1920x1080`, `1920x1080i`, `1366x768@60`).
pub fn parse_drm_mode_line(line: &str) -> Option<(u32, u32)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let before_at = trimmed.split('@').next().unwrap_or(trimmed);
    let (w_part, h_raw) = before_at.split_once('x')?;
    let h_digits: String = h_raw.chars().take_while(|c| c.is_ascii_digit()).collect();
    let w = w_part.parse::<u32>().ok()?;
    let h = h_digits.parse::<u32>().ok()?;
    (w >= 320 && h >= 200).then_some((w, h))
}

/// Returns the deduplicated list of resolutions available on `d`, always including `d.resolution`.
pub fn resolutions_for_display(d: &DisplayInfo) -> Vec<(u32, u32)> {
    let mut list: Vec<(u32, u32)> = Vec::new();
    if !d.available_resolutions.is_empty() {
        for &(w, h) in &d.available_resolutions {
            if w > 0 && h > 0 && !list.contains(&(w, h)) {
                list.push((w, h));
            }
        }
    } else {
        for &(w, h, _) in STANDARD_RESOLUTIONS {
            list.push((w, h));
        }
    }
    if d.resolution.0 > 0 && d.resolution.1 > 0 && !list.contains(&d.resolution) {
        list.insert(0, d.resolution);
    }
    list.sort_by(|a, b| {
        let area_a = (a.0 as u64) * (a.1 as u64);
        let area_b = (b.0 as u64) * (b.1 as u64);
        area_b.cmp(&area_a).then_with(|| b.0.cmp(&a.0))
    });
    list
}

/// Returns the supported refresh rates (in Hz) for a specific `(width, height)` on display `d`.
pub fn refresh_rates_for_resolution(d: &DisplayInfo, w: u32, h: u32) -> Vec<u32> {
    let mut rates: Vec<u32> = Vec::new();
    for &(mw, mh, hz) in &d.available_modes {
        if mw == w && mh == h && hz > 0 && !rates.contains(&hz) {
            rates.push(hz);
        }
    }
    if rates.is_empty() {
        for &hz in &d.available_refresh_rates {
            if hz > 0 && !rates.contains(&hz) {
                rates.push(hz);
            }
        }
    }
    if d.resolution == (w, h) && d.refresh_rate > 0 && !rates.contains(&d.refresh_rate) {
        rates.push(d.refresh_rate);
    }
    if rates.is_empty() {
        rates.push(60);
    }
    rates.sort_by(|a, b| b.cmp(a));
    rates
}

/// Computes effective logical width & height in compositor space accounting for rotation & scale.
pub fn effective_logical_size(d: &DisplayInfo) -> (i32, i32) {
    let (ws_scale, _, _) = resolve_ui_scale_components(d.scale);
    let scale = ws_scale.max(1) as u32;
    let (raw_w, raw_h) = match d.rotation {
        DisplayRotation::Clockwise90 | DisplayRotation::CounterClockwise270 => {
            (d.resolution.1, d.resolution.0)
        }
        DisplayRotation::Normal | DisplayRotation::Inverted180 => d.resolution,
    };
    (((raw_w / scale).max(1)) as i32, ((raw_h / scale).max(1)) as i32)
}

/// Calculates virtual framebuffer coordinate offsets for all active displays.
pub fn recalculate_positions(config: &mut DisplayConfig) {
    if config.mode == DisplayLayoutMode::Mirrored {
        for d in &mut config.displays {
            d.position = (0, 0);
        }
        return;
    }

    let mut current_x = 0;
    if let Some(primary) = config.displays.iter_mut().find(|d| d.name == config.primary) {
        if primary.enabled {
            primary.position = (0, 0);
            let (lw, _) = effective_logical_size(primary);
            current_x += lw;
        }
    }

    for d in &mut config.displays {
        if d.name != config.primary {
            if d.enabled {
                d.position = (current_x, 0);
                let (lw, _) = effective_logical_size(d);
                current_x += lw;
            } else {
                d.position = (0, 0);
            }
        }
    }
}

pub(super) fn sanitize_connector_label(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect()
}
