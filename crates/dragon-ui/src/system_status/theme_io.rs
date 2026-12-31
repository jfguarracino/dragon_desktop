//! Configuration directory discovery, atomic file writes, and active theme /
//! taskbar profile loading.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Deserialize;

use crate::taskbar_config::TaskbarConfig;
use crate::theme_model::BesTheme;

static ATOMIC_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Resolves the canonical Dragon/BesOS user/system configuration directory.
pub fn besos_config_dir() -> PathBuf {
    dragon_common::paths::user_config_dir().unwrap_or_else(|| PathBuf::from("/etc/dragon"))
}

/// Returns true when executing inside an active Dragon or BesOS session (or host test override).
pub fn is_besos_session_active() -> bool {
    dragon_common::paths::is_dragon_session_active()
}

/// Parses a `BesTheme` from TOML (either `[theme]`-wrapped or flat struct fields).
pub fn parse_bes_theme_toml(content: &str) -> Option<BesTheme> {
    #[derive(Deserialize)]
    struct Wrapper {
        theme: Option<BesTheme>,
    }
    if let Ok(w) = toml::from_str::<Wrapper>(content) {
        if let Some(mut t) = w.theme {
            t.terminal_opacity = 1.00;
            return Some(t);
        }
    }
    if let Ok(mut t) = toml::from_str::<BesTheme>(content) {
        t.terminal_opacity = 1.00;
        return Some(t);
    }
    None
}

pub(crate) fn candidate_besos_dirs() -> Vec<PathBuf> {
    dragon_common::paths::config_search_dirs()
}

/// Atomically writes `content` to `path` via a sibling temp file + `rename()`,
/// guaranteeing readers never observe a half-written config file and ensuring
/// inode/mtime watchers detect rapid back-to-back theme toggles reliably.
pub fn write_file_atomic(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("besos.cfg");
    let tmp_name = format!(".{fname}.{}.{seq}.tmp", std::process::id());
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, content)?;
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

/// Lightweight metadata fingerprint of the active `active-theme.toml` file used
/// by live GTK3/Aronnax theme watchers to detect theme changes in a single `stat()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeFileStamp {
    pub path: PathBuf,
    pub ino: u64,
    pub len: u64,
    pub mtime_sec: i64,
    pub mtime_nsec: i64,
}

/// Returns the metadata stamp of the highest-priority active `active-theme.toml`.
pub fn active_theme_file_stamp() -> Option<ThemeFileStamp> {
    let (p, st) = dragon_common::paths::find_config_file_stamp("active-theme.toml")?;
    Some(ThemeFileStamp {
        path: p,
        ino: st.ino,
        len: st.len,
        mtime_sec: st.mtime_sec,
        mtime_nsec: st.mtime_nsec,
    })
}

/// Loads the active `BesTheme` from user/system configuration, defaulting to
/// `BesTheme::default()` (`BesOS Light`) or `BesTheme::dark()`.
pub fn load_active_theme_with_fallback(prefer_dark_fallback: bool) -> BesTheme {
    if let Some((p, _)) = dragon_common::paths::find_config_file_stamp("active-theme.toml") {
        if let Ok(content) = fs::read_to_string(&p) {
            if let Some(t) = parse_bes_theme_toml(&content) {
                return t;
            }
        }
    }
    for dir in candidate_besos_dirs() {
        let p = dir.join("active-theme.toml");
        if let Ok(content) = fs::read_to_string(&p) {
            if let Some(t) = parse_bes_theme_toml(&content) {
                return t;
            }
        }
    }
    if prefer_dark_fallback {
        BesTheme::dark()
    } else {
        BesTheme::default()
    }
}

/// Loads `TaskbarConfig` from user/system configuration, normalizing preset dimensions.
pub fn load_taskbar_config_from_disk() -> TaskbarConfig {
    for dir in candidate_besos_dirs() {
        let p = dir.join("taskbar.toml");
        if let Ok(content) = fs::read_to_string(&p) {
            if let Ok(mut cfg) = toml::from_str::<TaskbarConfig>(&content) {
                if cfg.icon_size == 0 {
                    cfg.icon_size = cfg.panel_size.icon_px();
                }
                return cfg;
            }
        }
    }
    TaskbarConfig::default()
}
