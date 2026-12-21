//! Filesystem move operations, RFC 2483 `file://` URI encoding/decoding, and external DnD drops.

use super::positions::{load_desktop_positions, save_desktop_positions, DesktopGrid};
use crate::config::BesTaskbarState;
use crate::desktop_items::{user_desktop_dir, DESKTOP_ICON_H, DESKTOP_ICON_W};
use dragon_common::desktop_actions::move_path_to_trash;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Moves `src` (file or directory) into `dest_dir`, disambiguating colliding filenames cleanly
/// and falling back to recursive copy+remove across filesystem boundaries (`EXDEV`).
pub fn move_path_into_dir(src: &Path, dest_dir: &Path) -> io::Result<PathBuf> {
    if !dest_dir.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "destination is not a directory",
        ));
    }
    let src_canon = fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
    let dest_canon = fs::canonicalize(dest_dir).unwrap_or_else(|_| dest_dir.to_path_buf());
    if src_canon == dest_canon || dest_canon.starts_with(&src_canon) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "cannot move a directory into itself or a descendant",
        ));
    }
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing file name"))?;
    let mut target = dest_dir.join(name);
    if fs::canonicalize(src.parent().unwrap_or(Path::new(""))).ok() == Some(dest_canon) {
        return Ok(src.to_path_buf());
    }
    if target.exists() || target.symlink_metadata().is_ok() {
        let stem = src
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("item");
        let ext = src.extension().and_then(|e| e.to_str());
        for i in 1..1000u32 {
            let cand_name = match ext {
                Some(e) if !src.is_dir() => format!("{} ({}).{}", stem, i, e),
                _ => format!("{} ({})", stem, i),
            };
            let cand = dest_dir.join(cand_name);
            if !cand.exists() && cand.symlink_metadata().is_err() {
                target = cand;
                break;
            }
        }
    }
    match fs::rename(src, &target) {
        Ok(()) => Ok(target),
        Err(_) => {
            copy_recursive(src, &target)?;
            if src.is_dir()
                && !src
                    .symlink_metadata()
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
            {
                fs::remove_dir_all(src)?;
            } else {
                fs::remove_file(src)?;
            }
            Ok(target)
        }
    }
}

fn copy_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        let link_target = fs::read_link(src)?;
        std::os::unix::fs::symlink(link_target, dst)?;
        return Ok(());
    }
    if meta.is_dir() {
        fs::create_dir_all(dst)?;
        for ent in fs::read_dir(src)?.flatten() {
            copy_recursive(&ent.path(), &dst.join(ent.file_name()))?;
        }
        return Ok(());
    }
    fs::copy(src, dst)?;
    Ok(())
}

/// Target on the desktop surface receiving an external Wayland DnD drop (e.g. from Aronnax).
#[derive(Debug, Clone, PartialEq)]
pub enum ExternalDropTarget {
    Trash,
    Folder(PathBuf),
    Desktop { drop_x: i32, drop_y: i32 },
}

/// Encodes a local filesystem path as an RFC 2483 `file://` URI suitable for `text/uri-list`.
pub fn encode_file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        let safe = b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~');
        if safe {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Parses a `text/uri-list` payload (or newline-separated local paths) with `%XX` decoding.
pub fn parse_file_uri_list(raw: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim().trim_end_matches('\r');
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let path_str = if let Some(rest) = trimmed.strip_prefix("file://localhost/") {
            format!("/{}", percent_decode(rest))
        } else if let Some(rest) = trimmed.strip_prefix("file://") {
            percent_decode(rest)
        } else if trimmed.starts_with('/') {
            trimmed.to_string()
        } else {
            continue;
        };
        let p = PathBuf::from(path_str);
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn path_present(p: &Path) -> bool {
    p.exists() || p.symlink_metadata().is_ok()
}

fn move_and_clear_positions(paths: &[PathBuf], mut transfer: impl FnMut(&Path) -> bool) -> bool {
    let mut positions = load_desktop_positions();
    let mut pos_dirty = false;
    let mut changed = false;
    for src in paths {
        if path_present(src) && transfer(src) {
            changed = true;
            if positions.remove(&format!("path:{}", src.display())) {
                pos_dirty = true;
            }
        }
    }
    if pos_dirty {
        let _ = save_desktop_positions(&positions);
    }
    changed
}

/// Executes an external Wayland DnD drop onto Trash, a Desktop folder, or open Desktop space.
/// Returns `true` if at least one file/folder was moved.
pub fn apply_external_desktop_drop(
    paths: &[PathBuf],
    target: &ExternalDropTarget,
    occupied_slots: &[(f64, f64)],
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
) -> bool {
    match target {
        ExternalDropTarget::Trash => {
            move_and_clear_positions(paths, |src| move_path_to_trash(src).is_ok())
        }
        ExternalDropTarget::Folder(dest_dir) => {
            move_and_clear_positions(paths, |src| move_path_into_dir(src, dest_dir).is_ok())
        }
        ExternalDropTarget::Desktop { drop_x, drop_y } => {
            let desktop_dir = user_desktop_dir();
            let _ = fs::create_dir_all(&desktop_dir);
            let grid = DesktopGrid::from_viewport(taskbar, desktop_w, desktop_h);
            let mut positions = load_desktop_positions();
            let mut occupied = occupied_slots.to_vec();
            let target_x = (*drop_x as f64) - DESKTOP_ICON_W * 0.5;
            let target_y = (*drop_y as f64) - DESKTOP_ICON_H * 0.5;
            let mut changed = false;

            for src in paths {
                if !path_present(src) {
                    continue;
                }
                if let Ok(dest) = move_path_into_dir(src, &desktop_dir) {
                    let (nx, ny) = grid.nearest_free_slot(target_x, target_y, &occupied);
                    occupied.push((nx, ny));
                    positions.set(format!("path:{}", dest.display()), nx, ny);
                    changed = true;
                }
            }
            if changed {
                let _ = save_desktop_positions(&positions);
            }
            changed
        }
    }
}
