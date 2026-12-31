//! Color math and BesOS TOML configuration lookup/parsing helpers.

use std::fs;
use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl Rgb {
    pub const fn new(r: f64, g: f64, b: f64) -> Self {
        Self { r, g, b }
    }

    /// Relative perceptual luminance in 0..=255 scale (ITU-R BT.601).
    pub fn luma(self) -> f64 {
        (0.299 * self.r + 0.587 * self.g + 0.114 * self.b) * 255.0
    }

    /// Selects dark text for bright surfaces and bright text for dark surfaces.
    pub fn contrasting_fg(self) -> Self {
        if self.luma() > 140.0 {
            Self::new(0.10, 0.13, 0.17)
        } else {
            Self::new(0.97, 0.98, 0.99)
        }
    }
}

/// Parses `#RRGGBB` / `RRGGBB` (optionally quoted) into normalized `[0.0, 1.0]` RGB.
pub fn parse_hex_rgb(raw: &str, fallback: Rgb) -> Rgb {
    let clean = raw
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .trim_start_matches('#');
    if clean.len() < 6 {
        return fallback;
    }
    let b = clean.as_bytes();
    let mut vals = [0u8; 6];
    for i in 0..6 {
        vals[i] = match b[i] {
            b'0'..=b'9' => b[i] - b'0',
            b'a'..=b'f' => b[i] - b'a' + 10,
            b'A'..=b'F' => b[i] - b'A' + 10,
            _ => return fallback,
        };
    }
    Rgb::new(
        ((vals[0] << 4) | vals[1]) as f64 / 255.0,
        ((vals[2] << 4) | vals[3]) as f64 / 255.0,
        ((vals[4] << 4) | vals[5]) as f64 / 255.0,
    )
}

pub use crate::paths::{file_stamp_for, find_config_file_stamp, FileStamp};

/// Searches standard Dragon/BesOS config directories in priority order, returning path + mtime.
pub fn find_besos_config_file(filename: &str) -> Option<(PathBuf, Option<SystemTime>)> {
    crate::paths::find_config_file(filename)
}

/// Searches standard Dragon/BesOS config directories in priority order, returning path + [`FileStamp`].
pub fn find_besos_config_file_stamp(filename: &str) -> Option<(PathBuf, FileStamp)> {
    crate::paths::find_config_file_stamp(filename)
}

/// Parses flat TOML `key = value` pairs, handling inline quotes and `#` comments cleanly.
pub fn parse_toml_kv(content: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for line in content.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        if key.is_empty() || key.starts_with('#') {
            continue;
        }
        let raw_v = v.trim();
        let val = if let Some(q) = raw_v.chars().next().filter(|&c| c == '"' || c == '\'') {
            raw_v[1..]
                .split(q)
                .next()
                .unwrap_or("")
                .trim()
        } else {
            raw_v.split('#').next().unwrap_or("").trim()
        };
        entries.push((key.to_string(), val.to_string()));
    }
    entries
}

/// Resolves `$HOME`, falling back to `/root` when unset or empty.
pub(crate) fn home_dir_or_root() -> PathBuf {
    std::env::var_os("HOME")
        .filter(|v| !v.to_string_lossy().trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/root"))
}

/// Resolves the active user's Dragon/BesOS config directory.
pub(crate) fn besos_user_config_dir() -> Option<PathBuf> {
    crate::paths::user_config_dir()
}

/// Resolves an IPC runtime file path honoring `env_override`, `$XDG_RUNTIME_DIR`, or `/tmp/<stem>-<uid>.<ext>`.
pub(crate) fn runtime_file_path(env_override: &str, filename: &str) -> PathBuf {
    crate::paths::runtime_file_path_any(&[env_override], filename)
}

/// Appends `s` trimmed into `out`, replacing tabs and newlines with spaces for TSV safety.
pub(crate) fn write_sanitized_tsv(out: &mut String, s: &str) {
    let trimmed = s.trim();
    if !trimmed.bytes().any(|b| matches!(b, b'\t' | b'\n' | b'\r')) {
        out.push_str(trimmed);
        return;
    }
    for ch in trimmed.chars() {
        out.push(match ch {
            '\t' | '\n' | '\r' => ' ',
            other => other,
        });
    }
}

/// Strips matching outer single/double quotes from a TOML value and unescapes `\"` and `\\`.
pub(crate) fn unquote_toml_value(raw: &str) -> String {
    let t = raw.trim();
    if (t.starts_with('"') && t.ends_with('"') && t.len() >= 2)
        || (t.starts_with('\'') && t.ends_with('\'') && t.len() >= 2)
    {
        t[1..t.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else {
        t.to_string()
    }
}

/// Atomically writes `bytes` to `target` via a PID-scoped sibling temp file using `O_CREAT | O_EXCL`
/// to avoid CWE-377 symlink races.
pub fn atomic_write_bytes(
    target: &Path,
    bytes: &[u8],
    mode: Option<u32>,
    remove_dest_symlink: bool,
) -> io::Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    if remove_dest_symlink {
        if let Ok(meta) = fs::symlink_metadata(target) {
            if meta.file_type().is_symlink() {
                let _ = fs::remove_file(target);
            }
        }
    }
    let name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let tmp = target.with_file_name(format!(".{}.{}.tmp", name, std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    if let Some(m) = mode {
        opts.mode(m);
    }
    let mut f = opts.open(&tmp)?;
    if let Err(e) = f.write_all(bytes) {
        drop(f);
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    drop(f);
    if let Err(e) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_hex_rgb_and_contrast() {
        let fb = Rgb::new(0.0, 0.0, 0.0);
        let teal = parse_hex_rgb(" \"#00A896\" ", fb);
        assert!((teal.g - 168.0 / 255.0).abs() < 1e-6);
        let dark = parse_hex_rgb("#424952", fb);
        assert!(dark.luma() < 140.0);
        assert!(dark.contrasting_fg().r > 0.9);
        let light = parse_hex_rgb("#A3AABE", fb);
        assert!(light.luma() > 140.0);
        assert!(light.contrasting_fg().r < 0.2);
    }

    #[test]
    fn test_parse_toml_kv_strips_quotes_and_comments() {
        let raw = r##"
            # BesOS config
            window_color = "#424952" # slate
            opacity = 0.95 # comment
            panel_size = 'medium'
        "##;
        let kvs = parse_toml_kv(raw);
        assert_eq!(kvs[0], ("window_color".into(), "#424952".into()));
        assert_eq!(kvs[1], ("opacity".into(), "0.95".into()));
        assert_eq!(kvs[2], ("panel_size".into(), "medium".into()));
    }
}
