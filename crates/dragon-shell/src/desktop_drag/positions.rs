//! Persistent desktop icon positions (`desktop-positions.toml`) and logical desktop grid snapping.

use crate::config::{get_desktop_reserved_margins, BesTaskbarState};
use crate::desktop_items::{DESKTOP_COL_STEP, DESKTOP_ICON_H, DESKTOP_ICON_W, DESKTOP_ROW_STEP};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Persistent per-icon desktop coordinates saved in `desktop-positions.toml`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct DesktopPositions {
    coords: BTreeMap<String, (f64, f64)>,
}

impl DesktopPositions {
    pub const fn empty() -> Self {
        Self {
            coords: BTreeMap::new(),
        }
    }

    pub fn get(&self, id: &str) -> Option<(f64, f64)> {
        self.coords.get(id).copied()
    }

    pub fn set(&mut self, id: String, x: f64, y: f64) {
        self.coords.insert(id, (x.round(), y.round()));
    }

    pub fn remove(&mut self, id: &str) -> bool {
        self.coords.remove(id).is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.coords.is_empty()
    }
}

/// Resolves the active user's `desktop-positions.toml` path (honoring `DRAGON_CONFIG_DIR` / `BESOS_CONFIG_DIR`).
pub fn desktop_positions_path() -> PathBuf {
    dragon_common::paths::user_config_dir()
        .unwrap_or_else(|| PathBuf::from("/root/.config/dragon"))
        .join("desktop-positions.toml")
}

pub fn desktop_positions_mtime() -> Option<SystemTime> {
    fs::metadata(desktop_positions_path())
        .and_then(|m| m.modified())
        .ok()
}

pub fn load_desktop_positions() -> DesktopPositions {
    load_desktop_positions_from(&desktop_positions_path())
}

pub fn load_desktop_positions_from(path: &Path) -> DesktopPositions {
    let mut out = DesktopPositions::default();
    let Ok(raw) = fs::read_to_string(path) else {
        return out;
    };
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with('[') {
            continue;
        }
        let Some((lhs, rhs)) = t.rsplit_once('=') else {
            continue;
        };
        let key = unescape_toml_key(lhs.trim());
        if key.is_empty() {
            continue;
        }
        let inner = rhs.trim().trim_start_matches('[').trim_end_matches(']');
        let mut parts = inner.split(',');
        let Some(xs) = parts.next().and_then(|s| s.trim().parse::<f64>().ok()) else {
            continue;
        };
        let Some(ys) = parts.next().and_then(|s| s.trim().parse::<f64>().ok()) else {
            continue;
        };
        if xs.is_finite() && ys.is_finite() {
            out.set(key, xs, ys);
        }
    }
    out
}

pub fn save_desktop_positions(positions: &DesktopPositions) -> io::Result<()> {
    save_desktop_positions_to(positions, &desktop_positions_path())
}

pub fn save_desktop_positions_to(positions: &DesktopPositions, path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = String::from("# BesOS Desktop Icon Positions\n[positions]\n");
    for (id, (x, y)) in &positions.coords {
        let escaped = id.replace('\\', "\\\\").replace('"', "\\\"");
        out.push_str(&format!(
            "\"{}\" = [{}, {}]\n",
            escaped,
            x.round() as i32,
            y.round() as i32
        ));
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, out)?;
    fs::rename(&tmp, path)
}

fn unescape_toml_key(raw: &str) -> String {
    let inner = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(raw);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Logical desktop icon grid respecting taskbar/dock reserved margins.
#[derive(Debug, Clone, Copy)]
pub struct DesktopGrid {
    pub origin_x: f64,
    pub origin_y: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub cols: i32,
    pub rows: i32,
}

impl DesktopGrid {
    pub fn from_viewport(taskbar: &BesTaskbarState, desktop_w: i32, desktop_h: i32) -> Self {
        let (top_m, bot_m, left_m, right_m) = get_desktop_reserved_margins(taskbar);
        let origin_x = 20.0 + left_m as f64;
        let origin_y = 28.0 + top_m as f64;
        let max_x = ((desktop_w - right_m) as f64 - DESKTOP_ICON_W - 12.0).max(origin_x);
        let max_y = ((desktop_h - bot_m) as f64 - DESKTOP_ICON_H - 12.0).max(origin_y);
        let cols = (((max_x - origin_x) / DESKTOP_COL_STEP).floor() as i32 + 1).max(1);
        let rows = (((max_y - origin_y) / DESKTOP_ROW_STEP).floor() as i32 + 1).max(1);
        Self {
            origin_x,
            origin_y,
            max_x,
            max_y,
            cols,
            rows,
        }
    }

    pub fn cell_origin(&self, col: i32, row: i32) -> (f64, f64) {
        let c = col.clamp(0, self.cols - 1);
        let r = row.clamp(0, self.rows - 1);
        let x = (self.origin_x + c as f64 * DESKTOP_COL_STEP).min(self.max_x);
        let y = (self.origin_y + r as f64 * DESKTOP_ROW_STEP).min(self.max_y);
        (x.round(), y.round())
    }

    /// Snaps `(target_x, target_y)` to the nearest unoccupied grid cell inside the work area.
    pub fn nearest_free_slot(
        &self,
        target_x: f64,
        target_y: f64,
        occupied: &[(f64, f64)],
    ) -> (f64, f64) {
        let col = ((target_x - self.origin_x) / DESKTOP_COL_STEP)
            .round()
            .clamp(0.0, (self.cols - 1) as f64) as i32;
        let row = ((target_y - self.origin_y) / DESKTOP_ROW_STEP)
            .round()
            .clamp(0.0, (self.rows - 1) as f64) as i32;
        let preferred = self.cell_origin(col, row);
        if !collides_any(preferred.0, preferred.1, occupied) {
            return preferred;
        }

        let mut best: Option<(f64, (f64, f64))> = None;
        for c in 0..self.cols {
            for r in 0..self.rows {
                let cand = self.cell_origin(c, r);
                if collides_any(cand.0, cand.1, occupied) {
                    continue;
                }
                let dist2 = (cand.0 - target_x).powi(2) + (cand.1 - target_y).powi(2);
                if best.map(|(bd, _)| dist2 < bd).unwrap_or(true) {
                    best = Some((dist2, cand));
                }
            }
        }
        best.map(|(_, pos)| pos).unwrap_or(preferred)
    }
}

pub fn slots_overlap(ax: f64, ay: f64, bx: f64, by: f64) -> bool {
    (ax - bx).abs() < DESKTOP_ICON_W * 0.72 && (ay - by).abs() < DESKTOP_ICON_H * 0.72
}

fn collides_any(x: f64, y: f64, occupied: &[(f64, f64)]) -> bool {
    occupied.iter().any(|&(ox, oy)| slots_overlap(x, y, ox, oy))
}
