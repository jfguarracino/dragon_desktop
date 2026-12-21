//! Image & Camera Media File Browser helpers (`gallery.rs`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Directory,
    Image,
    Video,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaEntry {
    pub name: String,
    pub path: PathBuf,
    pub kind: MediaKind,
    pub size_bytes: u64,
    pub modified_secs: u64,
}

pub fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/root"))
}

pub fn default_photo_dir() -> PathBuf {
    home_dir().join("Pictures").join("Camera")
}

pub fn default_video_dir() -> PathBuf {
    home_dir().join("Videos").join("Camera")
}

pub fn is_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" | "tif" | "tiff" | "avif" | "ico"
    )
}

pub fn is_video_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "avi" | "mp4" | "mkv" | "webm" | "mov"
    )
}

pub fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

/// Lists navigable subdirectories, images, and recorded camera videos in `dir`,
/// filtering case-insensitively by `filter` and hiding dotfiles.
pub fn scan_media_directory(dir: &Path, filter: &str, newest_first: bool) -> Vec<MediaEntry> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let needle = filter.trim().to_ascii_lowercase();
    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = ent.path();
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if !needle.is_empty() && !name.to_ascii_lowercase().contains(&needle) {
            continue;
        }
        let modified_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);

        if meta.is_dir() {
            dirs.push(MediaEntry {
                name,
                path,
                kind: MediaKind::Directory,
                size_bytes: 0,
                modified_secs,
            });
        } else if is_image_path(&path) {
            files.push(MediaEntry {
                name,
                path,
                kind: MediaKind::Image,
                size_bytes: meta.len(),
                modified_secs,
            });
        } else if is_video_path(&path) {
            files.push(MediaEntry {
                name,
                path,
                kind: MediaKind::Video,
                size_bytes: meta.len(),
                modified_secs,
            });
        }
    }

    dirs.sort_by_key(|a| a.name.to_ascii_lowercase());
    if newest_first {
        files.sort_by(|a, b| {
            b.modified_secs
                .cmp(&a.modified_secs)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
    } else {
        files.sort_by_key(|a| a.name.to_ascii_lowercase());
    }

    dirs.extend(files);
    dirs
}

/// Safely moves a file into `~/.local/share/Trash/files` (with unique suffix if colliding).
pub fn move_to_trash(path: &Path) -> std::io::Result<PathBuf> {
    let trash_files = home_dir().join(".local/share/Trash/files");
    fs::create_dir_all(&trash_files)?;
    let fname = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "media_item".to_string());
    let mut dest = trash_files.join(&fname);
    if dest.exists() {
        let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
        dest = trash_files.join(format!("{}_{}", stamp, fname));
    }
    if fs::rename(path, &dest).is_err() {
        fs::copy(path, &dest)?;
        fs::remove_file(path)?;
    }
    Ok(dest)
}
