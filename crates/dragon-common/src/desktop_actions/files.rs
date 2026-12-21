//! File duplication, new folder/document creation, and FreeDesktop Trash operations.

use crate::config::home_dir_or_root;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub(super) fn generate_unique_dest(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "item".to_string());
    let (stem, ext) = match file_name.rfind('.') {
        Some(dot) if dot > 0 => (&file_name[..dot], &file_name[dot..]),
        _ => (file_name.as_str(), ""),
    };
    let mut n = 1usize;
    loop {
        let cand = parent.join(format!("{} (copy {}){}", stem, n, ext));
        if fs::symlink_metadata(&cand).is_err() {
            return cand;
        }
        n += 1;
    }
}

pub(super) fn copy_entry_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        let link = fs::read_link(src)?;
        std::os::unix::fs::symlink(link, dst)?;
        return Ok(());
    }
    if meta.is_dir() {
        if let (Ok(cs), Ok(cd)) = (
            fs::canonicalize(src),
            fs::canonicalize(dst.parent().unwrap_or(Path::new("/"))),
        ) {
            if cd.starts_with(&cs) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Cannot copy directory into itself",
                ));
            }
        }
        fs::create_dir_all(dst)?;
        for ent in fs::read_dir(src)? {
            let ent = ent?;
            copy_entry_recursive(&ent.path(), &dst.join(ent.file_name()))?;
        }
        let _ = fs::set_permissions(dst, meta.permissions());
        return Ok(());
    }
    fs::copy(src, dst)?;
    let _ = fs::set_permissions(dst, meta.permissions());
    Ok(())
}

pub(super) fn move_entry(src: &Path, dst: &Path) -> io::Result<()> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    let meta = fs::symlink_metadata(src)?;
    copy_entry_recursive(src, dst)?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(src)?;
    } else {
        fs::remove_file(src)?;
    }
    Ok(())
}

/// Creates a collision-free duplicate copy of `src` in the same parent folder.
pub fn duplicate_path(src: &Path) -> io::Result<PathBuf> {
    let target = generate_unique_dest(src);
    copy_entry_recursive(src, &target)?;
    Ok(target)
}

fn next_available_child(parent: &Path, base_name: &str) -> PathBuf {
    let base = parent.join(base_name);
    if fs::symlink_metadata(&base).is_ok() {
        generate_unique_dest(&base)
    } else {
        base
    }
}

/// Creates a new folder (`New Folder`, or `New Folder (copy N)`) inside `parent`.
pub fn create_new_folder(parent: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(parent)?;
    let target = next_available_child(parent, "New Folder");
    fs::create_dir_all(&target)?;
    Ok(target)
}

/// Creates a new empty plain-text document inside `parent`.
pub fn create_new_text_file(parent: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(parent)?;
    let target = next_available_child(parent, "New Document.txt");
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)?;
    Ok(target)
}

fn trash_dirs_for_home(home_dir: &Path) -> (PathBuf, PathBuf) {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir.join(".local/share"));
    (base.join("Trash/files"), base.join("Trash/info"))
}

fn encode_trashinfo_path(path: &Path) -> String {
    let mut out = String::new();
    for ch in path.to_string_lossy().chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            _ => out.push(ch),
        }
    }
    out
}

/// Moves `src` to the user's FreeDesktop Trash (`files/` + `info/*.trashinfo`).
pub fn move_path_to_trash_in(home_dir: &Path, src: &Path) -> io::Result<PathBuf> {
    let _ = fs::symlink_metadata(src)?;
    let fname = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Missing filename"))?
        .to_string_lossy()
        .into_owned();
    let (files_dir, info_dir) = trash_dirs_for_home(home_dir);
    fs::create_dir_all(&files_dir)?;
    fs::create_dir_all(&info_dir)?;

    let mut dest_name = fname.clone();
    let mut counter = 1usize;
    while fs::symlink_metadata(files_dir.join(&dest_name)).is_ok()
        || fs::symlink_metadata(info_dir.join(format!("{}.trashinfo", dest_name))).is_ok()
    {
        dest_name = format!("{}.{}", fname, counter);
        counter += 1;
    }

    let abs_src = if src.is_absolute() {
        src.to_path_buf()
    } else {
        std::env::current_dir()?.join(src)
    };
    let info_body = format!(
        "[Trash Info]\nPath={}\nDeletionDate=2026-11-29T12:00:00\n",
        encode_trashinfo_path(&abs_src)
    );
    let info_file = info_dir.join(format!("{}.trashinfo", dest_name));
    let dest_file = files_dir.join(&dest_name);
    fs::write(&info_file, info_body)?;
    if let Err(e) = move_entry(&abs_src, &dest_file) {
        let _ = fs::remove_file(&info_file);
        return Err(e);
    }
    Ok(dest_file)
}

/// Moves `src` to the active user's FreeDesktop Trash.
pub fn move_path_to_trash(src: &Path) -> io::Result<PathBuf> {
    move_path_to_trash_in(&home_dir_or_root(), src)
}

/// Empties the user's FreeDesktop Trash (`files/` and `info/`).
pub fn empty_user_trash_in(home_dir: &Path) -> io::Result<usize> {
    let (files_dir, info_dir) = trash_dirs_for_home(home_dir);
    let mut removed = 0usize;
    if let Ok(rd) = fs::read_dir(&files_dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if let Ok(meta) = fs::symlink_metadata(&p) {
                let res = if meta.is_dir() && !meta.file_type().is_symlink() {
                    fs::remove_dir_all(&p)
                } else {
                    fs::remove_file(&p)
                };
                if res.is_ok() {
                    removed += 1;
                }
            }
        }
    }
    if let Ok(rd) = fs::read_dir(&info_dir) {
        for ent in rd.flatten() {
            let _ = fs::remove_file(ent.path());
        }
    }
    Ok(removed)
}

/// Empties the active user's FreeDesktop Trash.
pub fn empty_user_trash() -> io::Result<usize> {
    empty_user_trash_in(&home_dir_or_root())
}
