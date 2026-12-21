//! Multi-monitor reconfiguration plans (`besos-display-apply.tsv`) and UI scaling (`ui-scale.toml`).

use crate::config::{
    atomic_write_bytes, besos_user_config_dir, find_besos_config_file, parse_toml_kv,
    write_sanitized_tsv,
};
use crate::sys::current_uid;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

/// Desired live configuration for one display output in a [`DisplayApplyPlan`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayApplyTarget {
    pub name: String,
    pub enabled: bool,
    pub is_primary: bool,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    /// Wayland `wl_output_transform` value (`0`, `1`, `2`, `3`).
    pub transform: u32,
    /// UI scale percentage (`100`, `125`, `150`, `175`, `200`).
    pub scale_pct: u32,
    pub x: i32,
    pub y: i32,
}

/// Complete multi-monitor reconfiguration request sent from `bes-display` to `libbesos-wm.so`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayApplyPlan {
    /// `"single"`, `"expanded"`, or `"mirrored"`.
    pub mode: String,
    pub primary: String,
    pub outputs: Vec<DisplayApplyTarget>,
}

/// Returns the BesOS UI scale config file path (`~/.config/besos/ui-scale.toml`).
pub fn ui_scale_config_path() -> PathBuf {
    besos_user_config_dir()
        .map(|d| d.join("ui-scale.toml"))
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/besos-ui-scale-{}.toml", current_uid())))
}

/// Loads the saved user UI scale factor (`1.0`, `1.25`, `1.5`, `1.75`, `2.0`), defaulting to `1.0`.
pub fn load_ui_scale() -> f64 {
    let path = std::env::var("BESOS_CONFIG_DIR")
        .ok()
        .filter(|d| !d.trim().is_empty())
        .map(|d| PathBuf::from(d).join("ui-scale.toml"))
        .or_else(|| find_besos_config_file("ui-scale.toml").map(|(p, _)| p));
    let Some(path) = path else {
        return 1.0;
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return 1.0;
    };
    for (k, v) in parse_toml_kv(&raw) {
        if k == "scale" {
            if let Ok(val) = v.parse::<f64>() {
                if val.is_finite() {
                    return val.clamp(1.0, 2.5);
                }
            }
        }
    }
    1.0
}

/// Persists the user UI scale factor atomically to `~/.config/besos/ui-scale.toml`.
pub fn save_ui_scale(scale: f64) -> std::io::Result<PathBuf> {
    let clamped = if scale.is_finite() {
        scale.clamp(1.0, 2.5)
    } else {
        1.0
    };
    let path = ui_scale_config_path();
    let content = format!(
        "# BesOS UI Scale Configuration (managed by Display Settings)\nscale = {:.2}\n",
        clamped
    );
    atomic_write_bytes(&path, content.as_bytes(), None, false)?;
    Ok(path)
}

/// Maps a user UI scale factor (`1.00..2.00`) into:
/// - `weston_int_scale`: native Weston `wl_output` integer scale (`1` for `100%..175%`, `2` for `200%`),
/// - `gtk_xft_dpi`: GTK3/GTK4 `gtk-xft-dpi` value (`96 * 1024 * fractional_factor`, reset to `98304` at `200%` so GTK doesn't double-scale),
/// - `shell_multiplier`: visual multiplier applied by `libbesos-desktop-icons.so` (`1.0` at `100%` or `200%`, exact fractional factor for `125%`/`150%`/`175%`).
pub fn resolve_ui_scale_components(scale: f64) -> (i32, i32, f64) {
    let s = if scale.is_finite() {
        scale.clamp(1.0, 2.5)
    } else {
        1.0
    };
    if s >= 1.85 {
        (2, 96 * 1024, 1.0)
    } else {
        let dpi = (96.0 * s * 1024.0).round() as i32;
        (1, dpi, s)
    }
}

pub fn serialize_display_apply_plan(plan: &DisplayApplyPlan) -> String {
    let mut out = String::with_capacity(64 + plan.outputs.len() * 64);
    out.push_str("META\t");
    write_sanitized_tsv(&mut out, &plan.mode);
    out.push('\t');
    write_sanitized_tsv(&mut out, &plan.primary);
    out.push('\n');
    for o in &plan.outputs {
        out.push_str("OUT\t");
        write_sanitized_tsv(&mut out, &o.name);
        let _ = writeln!(
            out,
            "\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            i32::from(o.enabled),
            i32::from(o.is_primary),
            o.width,
            o.height,
            o.refresh_hz,
            o.transform,
            o.scale_pct,
            o.x,
            o.y,
        );
    }
    out
}

pub fn parse_display_apply_plan(raw: &str) -> Option<DisplayApplyPlan> {
    let mut mode = "expanded".to_string();
    let mut primary = String::new();
    let mut outputs = Vec::with_capacity(4);
    for line in raw.lines() {
        let mut cols = line.split('\t');
        let Some(kind) = cols.next() else { continue };
        match kind.trim() {
            "META" => {
                if let (Some(m), Some(p)) = (cols.next(), cols.next()) {
                    mode = m.trim().to_ascii_lowercase();
                    primary = p.trim().to_string();
                }
            }
            "OUT" => {
                let (
                    Some(name_s), Some(en_s), Some(pri_s), Some(w_s), Some(h_s),
                    Some(hz_s), Some(tf_s), Some(sc_s), Some(x_s), Some(y_s),
                ) = (
                    cols.next(), cols.next(), cols.next(), cols.next(), cols.next(),
                    cols.next(), cols.next(), cols.next(), cols.next(), cols.next(),
                ) else {
                    continue;
                };
                let name = name_s.trim().to_string();
                if name.is_empty() {
                    continue;
                }
                outputs.push(DisplayApplyTarget {
                    name,
                    enabled: en_s.trim() == "1",
                    is_primary: pri_s.trim() == "1",
                    width: w_s.trim().parse::<u32>().unwrap_or(0),
                    height: h_s.trim().parse::<u32>().unwrap_or(0),
                    refresh_hz: hz_s.trim().parse::<u32>().unwrap_or(60),
                    transform: tf_s.trim().parse::<u32>().unwrap_or(0),
                    scale_pct: sc_s.trim().parse::<u32>().unwrap_or(100),
                    x: x_s.trim().parse::<i32>().unwrap_or(0),
                    y: y_s.trim().parse::<i32>().unwrap_or(0),
                });
            }
            _ => {}
        }
    }
    if outputs.is_empty() {
        return None;
    }
    Some(DisplayApplyPlan {
        mode,
        primary,
        outputs,
    })
}
