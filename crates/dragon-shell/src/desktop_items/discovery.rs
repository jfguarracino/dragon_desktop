//! Discovery of built-in BesOS shortcuts, `~/Desktop` files/folders/launchers, and Trash.

use super::{DesktopIconHint, DesktopItem, DesktopItemKind};
use dragon_common::desktop_actions::{detect_mime_for_path, parse_desktop_exec_for_target};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Resolves the active user's `~/Desktop` directory.
pub fn user_desktop_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/root".to_string());
    PathBuf::from(home).join("Desktop")
}

/// Returns a lightweight change-detection signature for `desktop_dir` so desktop icons
/// automatically refresh when launchers, files, or folders are created, pasted, or removed.
pub fn desktop_dir_signature(desktop_dir: &Path) -> String {
    let Ok(rd) = fs::read_dir(desktop_dir) else {
        return String::new();
    };
    let mut parts: Vec<String> = Vec::new();
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let stamp = ent
            .metadata()
            .map(|m| format!("{}:{}:{}", m.len(), m.mtime(), m.mtime_nsec()))
            .unwrap_or_default();
        parts.push(format!("{}={}", name, stamp));
    }
    parts.sort();
    parts.join("|")
}

fn split_desktop_label(name: &str) -> (String, Option<String>) {
    let trimmed = name.trim();
    if trimmed.chars().count() <= 13 {
        return (trimmed.to_string(), None);
    }
    if let Some(sp) = trimmed
        .char_indices()
        .filter(|(_, c)| *c == ' ' || *c == '-' || *c == '_')
        .map(|(i, _)| i)
        .find(|&i| (4..=14).contains(&i))
    {
        let a = trimmed[..sp].trim();
        let b_raw = trimmed[sp..].trim_start_matches([' ', '-', '_']);
        if !a.is_empty() && !b_raw.is_empty() {
            return (truncate_label(a, 13), Some(truncate_label(b_raw, 13)));
        }
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let line1: String = chars.iter().take(12).collect();
    let line2_raw: String = chars.iter().skip(12).collect();
    (line1, Some(truncate_label(&line2_raw, 13)))
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn parse_user_desktop_launcher(path: &Path) -> Option<(String, String, String, Vec<String>, String)> {
    let raw = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut name = String::new();
    let mut exec_raw = String::new();
    let mut icon_raw = String::new();
    let mut app_id = String::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            in_entry = t == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            match k.trim() {
                "Name" if name.is_empty() => name = v.trim().to_string(),
                "Exec" => exec_raw = v.trim().to_string(),
                "Icon" => icon_raw = v.trim().to_string(),
                "X-BesOS-AppId" => app_id = v.trim().to_string(),
                _ => {}
            }
        }
    }
    if name.is_empty() || exec_raw.is_empty() {
        return None;
    }
    let (cmd, args) = parse_desktop_exec_for_target(&exec_raw, None)?;
    if app_id.is_empty() {
        app_id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("launcher")
            .to_string();
    }
    let icon_stem = Path::new(icon_raw.trim())
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("icon-app-generic")
        .to_string();
    Some((app_id, name, cmd, args, icon_stem))
}

fn resolve_besos_icon_png(icon_stem: &str) -> (String, String) {
    let desktop_png = dragon_common::paths::resolve_icon_png(&format!("desktop-{icon_stem}"));
    let direct_png = dragon_common::paths::resolve_icon_png(icon_stem);
    let generic_png = dragon_common::paths::resolve_icon_png("icon-app-generic");
    if Path::new(&desktop_png).is_file() {
        (desktop_png, direct_png)
    } else if Path::new(&direct_png).is_file() {
        (direct_png, generic_png)
    } else {
        (generic_png.clone(), generic_png)
    }
}

fn classify_directory_icon_stem(path: &Path) -> String {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some(home_os) = std::env::var_os("HOME").filter(|s| !s.is_empty()) {
        let home_raw = PathBuf::from(home_os);
        let home_canon = fs::canonicalize(&home_raw).unwrap_or(home_raw);
        if target == home_canon {
            return "user-home".to_string();
        }
        let map = [
            ("Desktop", "user-desktop"),
            ("Documents", "folder-documents"),
            ("Downloads", "folder-download"),
            ("Music", "folder-music"),
            ("Pictures", "folder-pictures"),
            ("Videos", "folder-videos"),
            ("Snapshots", "folder-snapshots"),
        ];
        for (dir_name, stem) in map {
            let sub = home_canon.join(dir_name);
            let sub_canon = fs::canonicalize(&sub).unwrap_or(sub);
            if target == sub_canon {
                return stem.to_string();
            }
        }
    }
    "icon-folder".to_string()
}

fn classify_file_hint(path: &Path) -> (DesktopIconHint, String, String, String) {
    if path.is_dir() {
        let folder_png = dragon_common::paths::resolve_icon_png("icon-folder");
        return (
            DesktopIconHint::Folder,
            classify_directory_icon_stem(path),
            folder_png.clone(),
            folder_png,
        );
    }
    let mime = detect_mime_for_path(path);
    let hint = if mime.starts_with("image/") {
        DesktopIconHint::ImageFile
    } else if mime.starts_with("video/") {
        DesktopIconHint::VideoFile
    } else if matches!(
        mime,
        "text/rust"
            | "text/x-csrc"
            | "text/x-c++src"
            | "text/x-python"
            | "application/javascript"
            | "application/typescript"
            | "application/x-shellscript"
            | "application/json"
            | "application/toml"
            | "application/yaml"
            | "text/html"
            | "text/css"
            | "text/xml"
    ) {
        DesktopIconHint::CodeFile
    } else if mime.starts_with("text/") {
        DesktopIconHint::TextFile
    } else {
        DesktopIconHint::GenericFile
    };
    (hint, String::new(), String::new(), String::new())
}

struct BuiltinSpec {
    desktop_file: &'static str,
    id: &'static str,
    display_name: &'static str,
    label1: &'static str,
    label2: Option<&'static str>,
    icon_stem: &'static str,
    app_id: &'static str,
    command: &'static str,
    live_only: bool,
}

const BUILTIN_SPECS: &[BuiltinSpec] = &[
    BuiltinSpec {
        desktop_file: "install-besos.desktop",
        id: "builtin:install-besos",
        display_name: "Install BesOS",
        label1: "Install BesOS",
        label2: None,
        icon_stem: "icon-install-besos",
        app_id: "install-besos",
        command: "/usr/local/bin/bes-install",
        live_only: true,
    },
    BuiltinSpec {
        desktop_file: "bes-store.desktop",
        id: "builtin:bes-store",
        display_name: "Bes Store",
        label1: "Bes Store",
        label2: None,
        icon_stem: "icon-bes-store",
        app_id: "bes-store",
        command: "/usr/local/bin/bes-store",
        live_only: false,
    },
    BuiltinSpec {
        desktop_file: "update-manager.desktop",
        id: "builtin:bes-update-manager",
        display_name: "Update Manager",
        label1: "Update",
        label2: Some("Manager"),
        icon_stem: "icon-update-manager",
        app_id: "bes-update-manager",
        command: "/usr/local/bin/bes-update-manager",
        live_only: false,
    },
];

pub(super) fn collect_desktop_items(
    live_iso: bool,
    trash_full: bool,
    desktop_dir: &Path,
    max_slots: usize,
) -> Vec<DesktopItem> {
    let desktop_exists = desktop_dir.is_dir();
    let mut items = Vec::new();

    // When `~/Desktop` exists, respect deletions so trashing a built-in `.desktop` removes it.
    for spec in BUILTIN_SPECS {
        if spec.live_only && !live_iso {
            continue;
        }
        let df = desktop_dir.join(spec.desktop_file);
        if !desktop_exists || df.is_file() {
            items.push(DesktopItem::unplaced(
                spec.id.to_string(),
                spec.display_name.to_string(),
                spec.label1.to_string(),
                spec.label2.map(str::to_string),
                spec.icon_stem.to_string(),
                dragon_common::paths::resolve_icon_png(&format!("desktop-{}", spec.icon_stem)),
                dragon_common::paths::resolve_icon_png(spec.icon_stem),
                DesktopIconHint::PngOnly,
                DesktopItemKind::BuiltinApp {
                    app_id: spec.app_id.to_string(),
                    command: spec.command.to_string(),
                    desktop_file: df.is_file().then_some(df),
                },
            ));
        }
    }

    if let Ok(rd) = fs::read_dir(desktop_dir) {
        let mut user_entries: Vec<(bool, String, PathBuf)> = Vec::new();
        for ent in rd.flatten() {
            let fname = ent.file_name().to_string_lossy().into_owned();
            if fname.starts_with('.')
                || matches!(
                    fname.as_str(),
                    "install-besos.desktop"
                        | "bes-store.desktop"
                        | "update-manager.desktop"
                        | "trash.desktop"
                        | "my-pc.desktop"
                )
            {
                continue;
            }
            let p = ent.path();
            let is_dir = p.is_dir();
            user_entries.push((is_dir, fname, p));
        }
        user_entries.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.to_ascii_lowercase().cmp(&b.1.to_ascii_lowercase()))
        });

        for (is_dir, fname, path) in user_entries {
            if items.len() + 1 >= max_slots {
                break;
            }
            let id = format!("path:{}", path.display());
            if is_dir {
                let (l1, l2) = split_desktop_label(&fname);
                let (hint, stem, p1, p2) = classify_file_hint(&path);
                items.push(DesktopItem::unplaced(
                    id,
                    fname,
                    l1,
                    l2,
                    stem,
                    p1,
                    p2,
                    hint,
                    DesktopItemKind::Directory { path },
                ));
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("desktop"))
                .unwrap_or(false)
            {
                if let Some((app_id, name, command, args, icon_stem)) =
                    parse_user_desktop_launcher(&path)
                {
                    let (l1, l2) = split_desktop_label(&name);
                    let (p1, p2) = resolve_besos_icon_png(&icon_stem);
                    items.push(DesktopItem::unplaced(
                        id,
                        name,
                        l1,
                        l2,
                        icon_stem,
                        p1,
                        p2,
                        DesktopIconHint::AppLauncher,
                        DesktopItemKind::DesktopLauncher {
                            app_id,
                            command,
                            args,
                            path,
                        },
                    ));
                } else {
                    let (l1, l2) = split_desktop_label(&fname);
                    items.push(DesktopItem::unplaced(
                        id,
                        fname,
                        l1,
                        l2,
                        String::new(),
                        String::new(),
                        String::new(),
                        DesktopIconHint::TextFile,
                        DesktopItemKind::File { path },
                    ));
                }
            } else {
                let (l1, l2) = split_desktop_label(&fname);
                let (hint, stem, p1, p2) = classify_file_hint(&path);
                items.push(DesktopItem::unplaced(
                    id,
                    fname,
                    l1,
                    l2,
                    stem,
                    p1,
                    p2,
                    hint,
                    DesktopItemKind::File { path },
                ));
            }
        }
    }

    let trash_stem = if trash_full {
        "icon-trash-full"
    } else {
        "icon-trash"
    };
    items.push(DesktopItem::unplaced(
        "builtin:trash".to_string(),
        "Trash".to_string(),
        "Trash".to_string(),
        None,
        trash_stem.to_string(),
        dragon_common::paths::resolve_icon_png(&format!("desktop-{trash_stem}")),
        dragon_common::paths::resolve_icon_png(trash_stem),
        DesktopIconHint::PngOnly,
        DesktopItemKind::Trash,
    ));

    items
}
