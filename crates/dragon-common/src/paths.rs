//! Canonical Dragon Desktop configuration, asset, and runtime path resolution.
//!
//! Centralizes directory discovery so every compositor hook, shell plugin, and
//! GUI utility resolves paths identically across standalone Linux installations,
//! `dragon-preview` sandboxes, and BesOS sessions (`BESOS_*` compatibility).

use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// High-precision inode/size/mtime fingerprint detecting every `write_file_atomic()` rename
/// even when back-to-back writes land within the same kernel coarse-clock tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    pub ino: u64,
    pub len: u64,
    pub mtime_sec: i64,
    pub mtime_nsec: i64,
}

impl FileStamp {
    #[inline]
    pub fn from_metadata(meta: &fs::Metadata) -> Self {
        Self {
            ino: meta.ino(),
            len: meta.len(),
            mtime_sec: meta.mtime(),
            mtime_nsec: meta.mtime_nsec(),
        }
    }

    #[inline]
    fn mtime_key(self) -> (i64, i64) {
        (self.mtime_sec, self.mtime_nsec)
    }
}

/// Returns the [`FileStamp`] of `path` via a single `stat()`, or `None` if absent/unreadable.
pub fn file_stamp_for(path: &Path) -> Option<FileStamp> {
    fs::metadata(path).ok().map(|m| FileStamp::from_metadata(&m))
}

const SYSTEM_CONFIG_DIRS: &[&str] = &[
    "/etc/dragon",
    "/etc/skel/.config/dragon",
    "/etc/skel/.config/besos",
    "/etc/besos",
];

const SYSTEM_ICON_DIRS: &[&str] = &[
    "/usr/local/share/dragon/icons",
    "/usr/share/dragon/icons",
    "/usr/share/icons/dragon",
    "/usr/share/icons/besos",
];

const SYSTEM_BACKGROUND_DIRS: &[&str] = &[
    "/usr/local/share/dragon/backgrounds",
    "/usr/share/dragon/backgrounds",
    "/usr/share/backgrounds/dragon",
    "/usr/share/backgrounds/besos",
];

fn non_empty_env(var: &str) -> Option<PathBuf> {
    env::var_os(var)
        .filter(|val| !val.to_string_lossy().trim().is_empty())
        .map(PathBuf::from)
}

/// Returns ordered configuration search directories (highest priority first).
pub fn config_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::with_capacity(8);
    if let Some(dir) = non_empty_env("DRAGON_CONFIG_DIR") {
        dirs.push(dir);
    }
    if let Some(dir) = non_empty_env("BESOS_CONFIG_DIR") {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    if let Some(home) = non_empty_env("HOME") {
        let dragon_home = home.join(".config").join("dragon");
        let besos_home = home.join(".config").join("besos");
        if !dirs.contains(&dragon_home) {
            dirs.push(dragon_home);
        }
        if !dirs.contains(&besos_home) {
            dirs.push(besos_home);
        }
    }
    for sys_dir in SYSTEM_CONFIG_DIRS {
        let path = PathBuf::from(sys_dir);
        if !dirs.contains(&path) {
            dirs.push(path);
        }
    }
    dirs
}

/// Resolves the active writable user configuration directory.
///
/// Honors `DRAGON_CONFIG_DIR` first, then `BESOS_CONFIG_DIR`, then `$HOME/.config/dragon`
/// (falling back to `$HOME/.config/besos` when migrating an existing BesOS profile).
pub fn user_config_dir() -> Option<PathBuf> {
    if let Some(dir) = non_empty_env("DRAGON_CONFIG_DIR") {
        return Some(dir);
    }
    if let Some(dir) = non_empty_env("BESOS_CONFIG_DIR") {
        return Some(dir);
    }
    let home = non_empty_env("HOME")?;
    let dragon_dir = home.join(".config").join("dragon");
    let besos_dir = home.join(".config").join("besos");
    if !dragon_dir.exists() && besos_dir.is_dir() {
        return Some(besos_dir);
    }
    Some(dragon_dir)
}

/// Searches standard Dragon/BesOS configuration directories for `filename`, returning path +
/// [`FileStamp`]. Honors explicit `DRAGON_CONFIG_DIR` / `BESOS_CONFIG_DIR` overrides first,
/// then picks the newer of `$HOME/.config/dragon` and `$HOME/.config/besos` when both exist,
/// falling back to system defaults.
pub fn find_config_file_stamp(filename: &str) -> Option<(PathBuf, FileStamp)> {
    for var in ["DRAGON_CONFIG_DIR", "BESOS_CONFIG_DIR"] {
        if let Some(dir) = non_empty_env(var) {
            let candidate = dir.join(filename);
            if let Some(stamp) = file_stamp_for(&candidate) {
                return Some((candidate, stamp));
            }
        }
    }
    if let Some(home) = non_empty_env("HOME") {
        let mut best: Option<(PathBuf, FileStamp)> = None;
        for rel in [".config/dragon", ".config/besos"] {
            let candidate = home.join(rel).join(filename);
            if let Some(stamp) = file_stamp_for(&candidate) {
                let replace = match &best {
                    None => true,
                    Some((_, prev)) => stamp.mtime_key() > prev.mtime_key(),
                };
                if replace {
                    best = Some((candidate, stamp));
                }
            }
        }
        if best.is_some() {
            return best;
        }
    }
    for sys_dir in SYSTEM_CONFIG_DIRS {
        let candidate = Path::new(sys_dir).join(filename);
        if let Some(stamp) = file_stamp_for(&candidate) {
            return Some((candidate, stamp));
        }
    }
    None
}

/// Searches standard Dragon/BesOS configuration directories for `filename`, returning path + mtime.
pub fn find_config_file(filename: &str) -> Option<(PathBuf, Option<SystemTime>)> {
    let (path, _) = find_config_file_stamp(filename)?;
    let mt = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
    Some((path, mt))
}

/// Returns ordered icon search directories (honoring `DRAGON_DATA_DIR` first).
pub fn icon_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::with_capacity(SYSTEM_ICON_DIRS.len() + 2);
    if let Some(data_dir) = non_empty_env("DRAGON_DATA_DIR") {
        dirs.push(data_dir.join("icons"));
    }
    if let Some(home) = non_empty_env("HOME") {
        dirs.push(home.join(".local/share/dragon/icons"));
    }
    for dir in SYSTEM_ICON_DIRS {
        dirs.push(PathBuf::from(dir));
    }
    dirs
}

/// Resolves a filename (e.g. `icon-folder.svg`) across Dragon/BesOS icon search directories.
pub fn resolve_icon_file(filename: &str) -> String {
    if filename.starts_with('/') {
        return filename.to_string();
    }
    let dirs = icon_search_dirs();
    for dir in &dirs {
        let candidate = dir.join(filename);
        if candidate.is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    dirs.first()
        .map(|d| d.join(filename).to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("/usr/share/icons/dragon/{filename}"))
}

/// Resolves `<stem>.svg` across Dragon/BesOS icon search directories.
pub fn resolve_icon_svg(stem: &str) -> String {
    resolve_icon_file(&format!("{stem}.svg"))
}

/// Resolves the highest-fidelity icon file for `stem` across Dragon/BesOS icon directories,
/// always preferring vector `<stem>.svg` first and falling back to `<stem>.png` only for
/// third-party raster icons that do not ship an `.svg` counterpart.
pub fn resolve_icon_best(stem: &str) -> String {
    if stem.starts_with('/') {
        return stem.to_string();
    }
    let dirs = icon_search_dirs();
    let svg = format!("{stem}.svg");
    for dir in &dirs {
        let candidate = dir.join(&svg);
        if candidate.is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    let png = format!("{stem}.png");
    for dir in &dirs {
        let candidate = dir.join(&png);
        if candidate.is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    dirs.first()
        .map(|d| d.join(&svg).to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("/usr/share/icons/dragon/{svg}"))
}

/// Returns `true` if `<stem>.svg` or `<stem>.png` exists in any Dragon/BesOS icon directory.
pub fn icon_stem_exists(stem: &str) -> bool {
    if stem.is_empty() {
        return false;
    }
    let svg = format!("{stem}.svg");
    let png = format!("{stem}.png");
    icon_search_dirs()
        .iter()
        .any(|dir| dir.join(&svg).is_file() || dir.join(&png).is_file())
}

/// Resolves the active brand logo stem (`dragon-logo-*` on standalone Dragon Desktop
/// installs, falling back seamlessly to `besos-logo-*` when running inside BesOS).
pub fn resolve_brand_logo_stem(is_light: bool) -> &'static str {
    let (dragon, besos) = if is_light {
        ("dragon-logo-light", "besos-logo-light")
    } else {
        ("dragon-logo-dark", "besos-logo-dark")
    };
    if icon_stem_exists(dragon) {
        dragon
    } else {
        besos
    }
}

/// Resolves the primary brand icon stem (`dragon-icon` when present, else `besos-icon`).
pub fn resolve_brand_icon_stem() -> &'static str {
    if icon_stem_exists("dragon-icon") {
        "dragon-icon"
    } else {
        "besos-icon"
    }
}

/// Returns ordered background/wallpaper search directories (honoring `DRAGON_DATA_DIR` first).
pub fn background_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::with_capacity(SYSTEM_BACKGROUND_DIRS.len() + 2);
    if let Some(data_dir) = non_empty_env("DRAGON_DATA_DIR") {
        dirs.push(data_dir.join("backgrounds"));
    }
    if let Some(home) = non_empty_env("HOME") {
        dirs.push(home.join(".local/share/dragon/backgrounds"));
    }
    for dir in SYSTEM_BACKGROUND_DIRS {
        dirs.push(PathBuf::from(dir));
    }
    dirs
}

/// Resolves a wallpaper filename across Dragon/BesOS background directories.
pub fn resolve_background_file(filename: &str) -> String {
    if filename.starts_with('/') {
        return filename.to_string();
    }
    let dirs = background_search_dirs();
    for dir in &dirs {
        let candidate = dir.join(filename);
        if candidate.is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    dirs.first()
        .map(|d| d.join(filename).to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("/usr/share/backgrounds/dragon/{filename}"))
}

/// Returns `true` when running inside a Dragon or BesOS desktop session (or explicit test override).
pub fn is_dragon_session_active() -> bool {
    for flag in ["DRAGON_DEPLOY_HOST", "BESOS_DEPLOY_HOST"] {
        if env::var(flag).is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true")) {
            return true;
        }
    }
    let desktop = env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_uppercase();
    if desktop.contains("DRAGON") || desktop.contains("BESOS") {
        return true;
    }
    let session = env::var("DESKTOP_SESSION")
        .unwrap_or_default()
        .to_ascii_lowercase();
    session.contains("dragon") || session.contains("besos")
}

/// Resolves a runtime file honoring the first non-empty env var in `env_overrides`, then
/// `$XDG_RUNTIME_DIR/<filename>`, or finally `/tmp/<stem>-<uid>.<ext>`.
pub fn runtime_file_path_any(env_overrides: &[&str], filename: &str) -> PathBuf {
    for var in env_overrides {
        if let Some(custom) = non_empty_env(var) {
            return custom;
        }
    }
    if let Some(rt) = non_empty_env("XDG_RUNTIME_DIR") {
        return rt.join(filename);
    }
    let p = Path::new(filename);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(filename);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("dat");
    PathBuf::from(format!("/tmp/{stem}-{}.{ext}", crate::sys::current_uid()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn test_resolve_icon_and_background_honor_dragon_data_dir() {
        let _guard = ENV_LOCK.lock().unwrap();
        let root = env::temp_dir().join(format!("dragon-paths-test-{}", std::process::id()));
        let icons = root.join("icons");
        let bgs = root.join("backgrounds");
        fs::create_dir_all(&icons).unwrap();
        fs::create_dir_all(&bgs).unwrap();
        let icon_svg = icons.join("icon-sample.svg");
        let icon_png = icons.join("icon-sample.png");
        let third_party_png = icons.join("third-party-raster.png");
        let bg_file = bgs.join("wall-sample.svg");
        fs::write(&icon_svg, b"<svg/>").unwrap();
        fs::write(&icon_png, b"png").unwrap();
        fs::write(&third_party_png, b"png").unwrap();
        fs::write(&bg_file, b"<svg/>").unwrap();

        let prev = env::var_os("DRAGON_DATA_DIR");
        env::set_var("DRAGON_DATA_DIR", &root);

        assert_eq!(resolve_icon_svg("icon-sample"), icon_svg.to_string_lossy());
        assert_eq!(resolve_icon_best("icon-sample"), icon_svg.to_string_lossy());
        assert_eq!(
            resolve_icon_best("third-party-raster"),
            third_party_png.to_string_lossy()
        );
        assert!(icon_stem_exists("icon-sample"));
        assert!(icon_stem_exists("third-party-raster"));
        assert!(!icon_stem_exists(""));
        assert_eq!(
            resolve_background_file("wall-sample.svg"),
            bg_file.to_string_lossy()
        );
        assert_eq!(resolve_icon_file("/abs/path.svg"), "/abs/path.svg");

        // Brand logo resolution: prefers dragon-logo-* when installed, falls back to besos-logo-*
        assert_eq!(resolve_brand_logo_stem(true), "besos-logo-light");
        assert_eq!(resolve_brand_logo_stem(false), "besos-logo-dark");
        assert_eq!(resolve_brand_icon_stem(), "besos-icon");
        fs::write(icons.join("dragon-logo-light.svg"), b"<svg/>").unwrap();
        fs::write(icons.join("dragon-logo-dark.svg"), b"<svg/>").unwrap();
        fs::write(icons.join("dragon-icon.svg"), b"<svg/>").unwrap();
        assert_eq!(resolve_brand_logo_stem(true), "dragon-logo-light");
        assert_eq!(resolve_brand_logo_stem(false), "dragon-logo-dark");
        assert_eq!(resolve_brand_icon_stem(), "dragon-icon");

        match prev {
            Some(v) => env::set_var("DRAGON_DATA_DIR", v),
            None => env::remove_var("DRAGON_DATA_DIR"),
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_config_search_prefers_dragon_config_dir_over_besos() {
        let _guard = ENV_LOCK.lock().unwrap();
        let root = env::temp_dir().join(format!("dragon-cfg-test-{}", std::process::id()));
        let d_cfg = root.join("dragon");
        let b_cfg = root.join("besos");
        fs::create_dir_all(&d_cfg).unwrap();
        fs::create_dir_all(&b_cfg).unwrap();
        fs::write(d_cfg.join("active-theme.toml"), "name = \"Dragon\"\n").unwrap();
        fs::write(b_cfg.join("active-theme.toml"), "name = \"BesOS\"\n").unwrap();

        let prev_d = env::var_os("DRAGON_CONFIG_DIR");
        let prev_b = env::var_os("BESOS_CONFIG_DIR");
        env::set_var("DRAGON_CONFIG_DIR", &d_cfg);
        env::set_var("BESOS_CONFIG_DIR", &b_cfg);

        assert_eq!(user_config_dir(), Some(d_cfg.clone()));
        let (found, _) = find_config_file("active-theme.toml").unwrap();
        assert_eq!(found, d_cfg.join("active-theme.toml"));

        env::remove_var("DRAGON_CONFIG_DIR");
        assert_eq!(user_config_dir(), Some(b_cfg.clone()));
        let (found_fallback, _) = find_config_file("active-theme.toml").unwrap();
        assert_eq!(found_fallback, b_cfg.join("active-theme.toml"));

        match prev_d {
            Some(v) => env::set_var("DRAGON_CONFIG_DIR", v),
            None => env::remove_var("DRAGON_CONFIG_DIR"),
        }
        match prev_b {
            Some(v) => env::set_var("BESOS_CONFIG_DIR", v),
            None => env::remove_var("BESOS_CONFIG_DIR"),
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_runtime_file_path_any_prefers_first_override() {
        let _guard = ENV_LOCK.lock().unwrap();
        let prev_d = env::var_os("DRAGON_TEST_SOCK");
        let prev_b = env::var_os("BESOS_TEST_SOCK");
        env::set_var("DRAGON_TEST_SOCK", "/tmp/custom-dragon.sock");
        env::set_var("BESOS_TEST_SOCK", "/tmp/custom-besos.sock");

        assert_eq!(
            runtime_file_path_any(&["DRAGON_TEST_SOCK", "BESOS_TEST_SOCK"], "dragon-wm.sock"),
            PathBuf::from("/tmp/custom-dragon.sock")
        );

        env::remove_var("DRAGON_TEST_SOCK");
        assert_eq!(
            runtime_file_path_any(&["DRAGON_TEST_SOCK", "BESOS_TEST_SOCK"], "dragon-wm.sock"),
            PathBuf::from("/tmp/custom-besos.sock")
        );

        match prev_d {
            Some(v) => env::set_var("DRAGON_TEST_SOCK", v),
            None => env::remove_var("DRAGON_TEST_SOCK"),
        }
        match prev_b {
            Some(v) => env::set_var("BESOS_TEST_SOCK", v),
            None => env::remove_var("BESOS_TEST_SOCK"),
        }
    }
}
