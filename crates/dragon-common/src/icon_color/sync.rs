//! Persistence of `aronnax/preferences.toml` and XDG scalable SVG icon synchronization.

use super::palette::AronnaxIconColor;
use super::svg::{
    recolor_icon_svg_bytes, ICON_ARONNAX_SVG, ICON_DESKTOP_SVG, ICON_DOCUMENTS_SVG,
    ICON_DOWNLOAD_SVG, ICON_FOLDER_SVG, ICON_HOME_SVG, ICON_MUSIC_SVG, ICON_PICTURES_SVG,
    ICON_SNAPSHOTS_SVG, ICON_VIDEOS_SVG,
};
use crate::config::{
    atomic_write_bytes, file_stamp_for, home_dir_or_root, parse_toml_kv, FileStamp,
};
use crate::desktop_actions::notify_desktop_shell_reload;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Resolves the canonical active user's `aronnax/preferences.toml` path.
pub fn aronnax_preferences_path() -> PathBuf {
    if let Some(p) = std::env::var_os("BESOS_ARONNAX_PREFS_PATH") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("aronnax/preferences.toml");
        }
    }
    home_dir_or_root().join(".config/aronnax/preferences.toml")
}

/// Searches active user and skel paths for Aronnax's preferences file + mtime.
pub fn find_aronnax_preferences_file() -> Option<(PathBuf, Option<SystemTime>)> {
    let candidates = [
        aronnax_preferences_path(),
        PathBuf::from("/etc/skel/.config/aronnax/preferences.toml"),
    ];
    for path in candidates {
        if let Ok(meta) = fs::metadata(&path) {
            return Some((path, meta.modified().ok()));
        }
    }
    None
}

/// Parses `icon_color` from the contents of an `aronnax/preferences.toml` file.
pub fn parse_icon_color_from_toml(content: &str) -> AronnaxIconColor {
    for (k, v) in parse_toml_kv(content) {
        if k == "icon_color" {
            if let Some(c) = AronnaxIconColor::from_name(&v) {
                return c;
            }
        }
    }
    AronnaxIconColor::Default
}

/// Reads the current user's configured folder & Aronnax icon color theme.
pub fn load_aronnax_icon_color() -> AronnaxIconColor {
    let Some((path, _)) = find_aronnax_preferences_file() else {
        return AronnaxIconColor::Default;
    };
    fs::read_to_string(path)
        .map(|s| parse_icon_color_from_toml(&s))
        .unwrap_or(AronnaxIconColor::Default)
}

/// Searches active user and skel paths for Aronnax's preferences file + [`FileStamp`].
pub fn find_aronnax_preferences_stamp() -> Option<(PathBuf, FileStamp)> {
    let candidates = [
        aronnax_preferences_path(),
        PathBuf::from("/etc/skel/.config/aronnax/preferences.toml"),
    ];
    for path in candidates {
        if let Some(stamp) = file_stamp_for(&path) {
            return Some((path, stamp));
        }
    }
    None
}

/// Reloads `AronnaxIconColor` when forced or when `preferences.toml` inode/size/mtime changes.
pub fn load_aronnax_icon_color_if_stamp_changed(
    force: bool,
    last_stamp: &mut Option<FileStamp>,
) -> Option<AronnaxIconColor> {
    let found = find_aronnax_preferences_stamp();
    let cur_stamp = found.as_ref().map(|(_, st)| *st);
    if !force && cur_stamp == *last_stamp {
        return None;
    }
    *last_stamp = cur_stamp;
    Some(
        found
            .and_then(|(p, _)| fs::read_to_string(p).ok())
            .map(|s| parse_icon_color_from_toml(&s))
            .unwrap_or(AronnaxIconColor::Default),
    )
}

/// Reloads `AronnaxIconColor` when forced or when `preferences.toml` mtime/existence changes.
pub fn load_aronnax_icon_color_if_changed(
    force: bool,
    last_mtime: &mut Option<SystemTime>,
) -> Option<AronnaxIconColor> {
    let found = find_aronnax_preferences_file();
    let cur_mtime = found.as_ref().and_then(|(_, mt)| *mt);
    let changed = match (&found, *last_mtime) {
        (None, None) => false,
        (None, Some(_)) | (Some(_), None) => true,
        (Some(_), Some(_)) => cur_mtime != *last_mtime,
    };
    if !force && !changed {
        return None;
    }
    *last_mtime = cur_mtime;
    Some(
        found
            .and_then(|(p, _)| fs::read_to_string(p).ok())
            .map(|s| parse_icon_color_from_toml(&s))
            .unwrap_or(AronnaxIconColor::Default),
    )
}

/// Updates or adds `icon_color = "..."` inside `path` (`~/.config/aronnax/preferences.toml`),
/// preserving all existing Aronnax preferences cleanly.
pub fn save_aronnax_icon_color_to_path(path: &Path, color: AronnaxIconColor) -> io::Result<()> {
    let existing = fs::read_to_string(path).unwrap_or_default();
    let new_line = format!("icon_color = \"{}\"", color.as_str());
    let mut replaced = false;
    let mut out_lines = Vec::new();
    let mut in_table = false;

    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if !in_table && !replaced {
                out_lines.push(new_line.clone());
                replaced = true;
            }
            in_table = true;
            out_lines.push(line.to_string());
            continue;
        }
        if !in_table {
            if let Some((k, _)) = trimmed.split_once('=') {
                if k.trim() == "icon_color" {
                    if !replaced {
                        out_lines.push(new_line.clone());
                        replaced = true;
                    }
                    continue;
                }
            }
        }
        out_lines.push(line.to_string());
    }

    if !replaced {
        out_lines.push(new_line);
    }

    let mut content = out_lines.join("\n");
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    atomic_write_bytes(path, content.as_bytes(), None, true)
}

/// Syncs user-level XDG (`hicolor`) and BesOS scalable SVG icon overrides inside `data_home`
/// so app launchers and GTK file-chooser/theme consumers reflect `color`.
pub fn sync_user_besos_aronnax_icon_files_in(
    data_home: &Path,
    color: AronnaxIconColor,
) -> io::Result<()> {
    let aronnax_svg = recolor_icon_svg_bytes("icon-aronnax", ICON_ARONNAX_SVG, color);
    let hicolor_apps = data_home.join("icons/hicolor/scalable/apps");
    for name in [
        "icon-aronnax.svg",
        "aronnax.svg",
        "io.github.jfguarracino.Aronnax.svg",
    ] {
        atomic_write_bytes(&hicolor_apps.join(name), &aronnax_svg, None, true)?;
    }

    let besos_apps = data_home.join("icons/BesOS/scalable/apps");
    for name in ["icon-aronnax.svg", "aronnax.svg", "system-file-manager.svg"] {
        atomic_write_bytes(&besos_apps.join(name), &aronnax_svg, None, true)?;
    }

    let folder_svg = recolor_icon_svg_bytes("folder", ICON_FOLDER_SVG, color);
    let hicolor_places = data_home.join("icons/hicolor/scalable/places");
    for name in ["folder.svg", "inode-directory.svg"] {
        atomic_write_bytes(&hicolor_places.join(name), &folder_svg, None, true)?;
    }

    let besos_places = data_home.join("icons/BesOS/scalable/places");
    for (stem, raw) in [
        ("folder.svg", ICON_FOLDER_SVG),
        ("folder-open.svg", ICON_FOLDER_SVG),
        ("folder-drag-accept.svg", ICON_FOLDER_SVG),
        ("folder-publicshare.svg", ICON_FOLDER_SVG),
        ("folder-remote.svg", ICON_FOLDER_SVG),
        ("folder-templates.svg", ICON_FOLDER_SVG),
        ("inode-directory.svg", ICON_FOLDER_SVG),
        ("user-home.svg", ICON_HOME_SVG),
        ("user-desktop.svg", ICON_DESKTOP_SVG),
        ("folder-documents.svg", ICON_DOCUMENTS_SVG),
        ("folder-download.svg", ICON_DOWNLOAD_SVG),
        ("folder-music.svg", ICON_MUSIC_SVG),
        ("folder-pictures.svg", ICON_PICTURES_SVG),
        ("folder-videos.svg", ICON_VIDEOS_SVG),
        ("folder-snapshots.svg", ICON_SNAPSHOTS_SVG),
    ] {
        let recolored = recolor_icon_svg_bytes(stem, raw, color);
        atomic_write_bytes(&besos_places.join(stem), &recolored, None, true)?;
    }

    Ok(())
}

/// Resolves the active user's `$XDG_DATA_HOME` (default `~/.local/share`).
pub fn user_xdg_data_home() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg);
        }
    }
    home_dir_or_root().join(".local/share")
}

/// Persists `color` into Aronnax's `preferences.toml`, synchronizes user scalable SVGs,
/// and signals `weston-desktop-shell` via `SIGUSR1` to repaint desktop, panel, and menu icons.
pub fn apply_aronnax_icon_color(color: AronnaxIconColor) -> io::Result<()> {
    let prefs = aronnax_preferences_path();
    save_aronnax_icon_color_to_path(&prefs, color)?;
    let _ = sync_user_besos_aronnax_icon_files_in(&user_xdg_data_home(), color);
    notify_desktop_shell_reload();
    Ok(())
}
