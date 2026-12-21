//! Shared cross-app file clipboard (Desktop <-> Aronnax Cut / Copy / Paste).

use super::files::{copy_entry_recursive, generate_unique_dest, move_entry};
use crate::config::atomic_write_bytes;
use crate::sys::current_uid;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardOp {
    Copy,
    Cut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileClipboard {
    pub op: ClipboardOp,
    pub paths: Vec<PathBuf>,
}

/// Returns the UID-scoped shared file clipboard path used by Desktop and Aronnax.
pub fn clipboard_file_path() -> PathBuf {
    if let Ok(custom) = std::env::var("BESOS_FILE_CLIPBOARD") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        if !rt.is_empty() && Path::new(&rt).is_dir() {
            return PathBuf::from(rt).join("besos-file-clipboard.tsv");
        }
    }
    PathBuf::from(format!("/tmp/.besos-file-clipboard-{}.tsv", current_uid()))
}

pub fn write_file_clipboard_to(
    clip_path: &Path,
    op: ClipboardOp,
    paths: &[PathBuf],
) -> io::Result<()> {
    let mut out = String::with_capacity(64 + paths.len() * 64);
    out.push_str(match op {
        ClipboardOp::Copy => "copy\n",
        ClipboardOp::Cut => "cut\n",
    });
    for p in paths {
        let s = p.to_string_lossy();
        if !s.is_empty() && !s.contains(['\n', '\r', '\0']) {
            out.push_str(&s);
            out.push('\n');
        }
    }
    // Strict 0600 atomic write via O_CREAT|O_EXCL to neutralize CWE-377 symlink races.
    atomic_write_bytes(clip_path, out.as_bytes(), Some(0o600), false)
}

pub fn write_file_clipboard(op: ClipboardOp, paths: &[PathBuf]) -> io::Result<()> {
    write_file_clipboard_to(&clipboard_file_path(), op, paths)
}

pub fn read_file_clipboard_from(clip_path: &Path) -> Option<FileClipboard> {
    let meta = fs::symlink_metadata(clip_path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.uid() != current_uid() {
        return None;
    }
    let raw = fs::read_to_string(clip_path).ok()?;
    let mut lines = raw.lines();
    let op = match lines.next()?.trim() {
        "copy" => ClipboardOp::Copy,
        "cut" => ClipboardOp::Cut,
        _ => return None,
    };
    let paths: Vec<PathBuf> = lines
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| fs::symlink_metadata(p).is_ok())
        .collect();
    (!paths.is_empty()).then_some(FileClipboard { op, paths })
}

pub fn read_file_clipboard() -> Option<FileClipboard> {
    read_file_clipboard_from(&clipboard_file_path())
}

pub fn clear_file_clipboard_at(clip_path: &Path) {
    let _ = fs::remove_file(clip_path);
}

pub fn clear_file_clipboard() {
    clear_file_clipboard_at(&clipboard_file_path());
}

/// Pastes all items from `clip_path` into `dest_dir`, returning the number of pasted items.
pub fn paste_clipboard_from_into(clip_path: &Path, dest_dir: &Path) -> io::Result<usize> {
    let Some(clip) = read_file_clipboard_from(clip_path) else {
        return Ok(0);
    };
    fs::create_dir_all(dest_dir)?;
    let mut pasted = 0usize;
    for src in &clip.paths {
        let Some(fname) = src.file_name() else {
            continue;
        };
        let mut target = dest_dir.join(fname);
        let same_path = fs::canonicalize(src).ok() == fs::canonicalize(&target).ok()
            && fs::symlink_metadata(&target).is_ok();
        if same_path && clip.op == ClipboardOp::Cut {
            continue;
        }
        if fs::symlink_metadata(&target).is_ok() {
            target = generate_unique_dest(&target);
        }
        let res = match clip.op {
            ClipboardOp::Copy => copy_entry_recursive(src, &target),
            ClipboardOp::Cut => move_entry(src, &target),
        };
        if res.is_ok() {
            pasted += 1;
        }
    }
    if clip.op == ClipboardOp::Cut && pasted > 0 {
        clear_file_clipboard_at(clip_path);
    }
    Ok(pasted)
}

/// Pastes from the active user's shared file clipboard into `dest_dir`.
pub fn paste_clipboard_into(dest_dir: &Path) -> io::Result<usize> {
    paste_clipboard_from_into(&clipboard_file_path(), dest_dir)
}
