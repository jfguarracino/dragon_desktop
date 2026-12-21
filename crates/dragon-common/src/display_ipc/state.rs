//! Live Weston display head & mode snapshot serialization (`besos-displays-state.tsv`).

use crate::config::write_sanitized_tsv;
use std::fmt::Write as _;

/// A single hardware display mode reported by Weston's DRM/KMS backend (`struct weston_mode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveDisplayMode {
    pub width: u32,
    pub height: u32,
    /// Vertical refresh rate in millihertz (e.g. `60000` = 60.000 Hz, `59940` = 59.94 Hz).
    pub refresh_mhz: u32,
}

impl LiveDisplayMode {
    /// Rounds millihertz to the nearest whole Hertz (minimum 1 Hz).
    pub fn refresh_hz(self) -> u32 {
        ((self.refresh_mhz + 500) / 1000).max(1)
    }
}

/// Live compositor snapshot of a single physical or virtual display connector (`weston_head`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveDisplayHead {
    pub name: String,
    pub connected: bool,
    pub enabled: bool,
    /// Name of the `weston_output` currently driving this head (empty if disabled).
    pub output_name: String,
    pub x: i32,
    pub y: i32,
    /// Active physical pixel width of `current_mode` (pre-rotation, pre-scale).
    pub width: u32,
    /// Active physical pixel height of `current_mode` (pre-rotation, pre-scale).
    pub height: u32,
    /// Active logical width in compositor space (post-rotation, post-scale).
    pub logical_width: u32,
    /// Active logical height in compositor space (post-rotation, post-scale).
    pub logical_height: u32,
    /// Active vertical refresh rate in millihertz.
    pub refresh_mhz: u32,
    /// Active Weston integer output scale (`1`, `2`, ...).
    pub scale: i32,
    /// Wayland `wl_output_transform` value (`0`=Normal, `1`=90°, `2`=180°, `3`=270°).
    pub transform: u32,
    pub make: String,
    pub model: String,
    pub modes: Vec<LiveDisplayMode>,
}

pub fn serialize_live_displays(heads: &[LiveDisplayHead]) -> String {
    let mut out = String::with_capacity(heads.len() * 256);
    for h in heads {
        write_sanitized_tsv(&mut out, &h.name);
        out.push('\t');
        out.push(if h.connected { '1' } else { '0' });
        out.push('\t');
        out.push(if h.enabled { '1' } else { '0' });
        out.push('\t');
        write_sanitized_tsv(&mut out, &h.output_name);
        let _ = write!(
            out,
            "\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t",
            h.x,
            h.y,
            h.width,
            h.height,
            h.logical_width,
            h.logical_height,
            h.refresh_mhz,
            h.scale.max(1),
            h.transform,
        );
        write_sanitized_tsv(&mut out, &h.make);
        out.push('\t');
        write_sanitized_tsv(&mut out, &h.model);
        out.push('\t');
        for (idx, m) in h.modes.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            let _ = write!(out, "{}x{}@{}", m.width, m.height, m.refresh_mhz);
        }
        out.push('\n');
    }
    out
}

fn parse_modes_list(modes_s: &str) -> Vec<LiveDisplayMode> {
    let trimmed = modes_s.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut modes = Vec::with_capacity(trimmed.bytes().filter(|&b| b == b',').count() + 1);
    for tok in trimmed.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let (res_part, mhz_part) = tok.split_once('@').unwrap_or((tok, "60000"));
        if let Some((w_s, h_s)) = res_part.split_once('x') {
            if let (Ok(w), Ok(h)) = (w_s.parse::<u32>(), h_s.parse::<u32>()) {
                if w > 0 && h > 0 {
                    modes.push(LiveDisplayMode {
                        width: w,
                        height: h,
                        refresh_mhz: mhz_part.parse::<u32>().unwrap_or(60000),
                    });
                }
            }
        }
    }
    modes
}

pub fn parse_live_displays(raw: &str) -> Vec<LiveDisplayHead> {
    let mut out = Vec::with_capacity(4);
    for line in raw.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut cols = line.split('\t');
        let (
            Some(name_raw), Some(conn_s), Some(en_s), Some(out_s),
            Some(x_s), Some(y_s), Some(w_s), Some(h_s),
            Some(lw_s), Some(lh_s), Some(mhz_s), Some(scale_s),
            Some(tf_s), Some(make_s), Some(model_s), Some(modes_s),
        ) = (
            cols.next(), cols.next(), cols.next(), cols.next(),
            cols.next(), cols.next(), cols.next(), cols.next(),
            cols.next(), cols.next(), cols.next(), cols.next(),
            cols.next(), cols.next(), cols.next(), cols.next(),
        ) else {
            continue;
        };

        let name = name_raw.trim();
        if name.is_empty() {
            continue;
        }
        let width = w_s.trim().parse::<u32>().unwrap_or(0);
        let height = h_s.trim().parse::<u32>().unwrap_or(0);
        out.push(LiveDisplayHead {
            name: name.to_string(),
            connected: conn_s.trim() == "1",
            enabled: en_s.trim() == "1",
            output_name: out_s.trim().to_string(),
            x: x_s.trim().parse::<i32>().unwrap_or(0),
            y: y_s.trim().parse::<i32>().unwrap_or(0),
            width,
            height,
            logical_width: lw_s.trim().parse::<u32>().unwrap_or(width),
            logical_height: lh_s.trim().parse::<u32>().unwrap_or(height),
            refresh_mhz: mhz_s.trim().parse::<u32>().unwrap_or(60000),
            scale: scale_s.trim().parse::<i32>().unwrap_or(1).max(1),
            transform: tf_s.trim().parse::<u32>().unwrap_or(0),
            make: make_s.trim().to_string(),
            model: model_s.trim().to_string(),
            modes: parse_modes_list(modes_s),
        });
    }
    out
}
