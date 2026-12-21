//! Recent-files discovery from FreeDesktop `recently-used.xbel` with user directory fallback.

use super::categories::{MenuAppEntry, MenuCategory};
use super::MenuCatalogContext;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn extract_xml_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let needle = format!("{}=\"", attr);
    let idx = tag.find(&needle)?;
    let rest = &tag[idx + needle.len()..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn open_command_for_target(path: &Path) -> (String, Vec<String>) {
    if let Some((prog, args)) = crate::desktop_actions::resolve_default_app_for_path(path) {
        return (prog, args);
    }
    if path.is_dir() {
        return (
            "/usr/local/bin/aronnax".to_string(),
            vec![path.to_string_lossy().into_owned()],
        );
    }
    let parent = path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/".to_string());
    ("/usr/local/bin/aronnax".to_string(), vec![parent])
}

fn make_recent_entry(path: &Path, home_dir: &Path) -> MenuAppEntry {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Recent Item")
        .to_string();
    let subtitle = if let Ok(rel) = path.strip_prefix(home_dir) {
        format!("~/{}", rel.display())
    } else {
        path.to_string_lossy().into_owned()
    };
    let (command, args) = open_command_for_target(path);
    MenuAppEntry {
        app_id: format!("recent:{}", path.display()),
        title: name,
        subtitle,
        command,
        args,
        icon_stem: if path.is_dir() {
            "icon-folder".to_string()
        } else {
            "icon-recent-file".to_string()
        },
        categories: vec![MenuCategory::RecentFiles],
        is_favourite: false,
        is_recent_file: true,
        live_only: false,
    }
}

/// Discovers recently used files from `recently-used.xbel` (falling back to recent
/// user files in `$HOME/Documents`, `$HOME/Downloads`, `$HOME/Desktop`, etc.).
pub fn discover_recent_files(ctx: &MenuCatalogContext, max_items: usize) -> Vec<MenuAppEntry> {
    let mut records: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_paths = HashSet::new();

    if let Ok(xbel) = fs::read_to_string(&ctx.recent_xbel) {
        for chunk in xbel.split("<bookmark") {
            let Some(end) = chunk.find('>') else {
                continue;
            };
            let tag = &chunk[..end];
            if let Some(href) = extract_xml_attr(tag, "href") {
                if let Some(uri_path) = href.strip_prefix("file://") {
                    let decoded = percent_decode(uri_path);
                    let pb = PathBuf::from(&decoded);
                    if pb.exists()
                        && !decoded.ends_with(".desktop")
                        && seen_paths.insert(pb.clone())
                    {
                        let stamp = extract_xml_attr(tag, "visited")
                            .or_else(|| extract_xml_attr(tag, "modified"))
                            .or_else(|| extract_xml_attr(tag, "added"))
                            .unwrap_or("")
                            .to_string();
                        records.push((stamp, pb));
                    }
                }
            }
        }
    }

    records.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<MenuAppEntry> = records
        .into_iter()
        .take(max_items)
        .map(|(_, p)| make_recent_entry(&p, &ctx.home_dir))
        .collect();

    if out.is_empty() {
        let mut fallback: Vec<(u64, PathBuf)> = Vec::new();
        for sub in [
            "Documents",
            "Downloads",
            "Desktop",
            "Pictures",
            "Music",
            "Videos",
            "Snapshots",
        ] {
            let Ok(rd) = fs::read_dir(ctx.home_dir.join(sub)) else {
                continue;
            };
            for ent in rd.flatten() {
                let p = ent.path();
                let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if fname.starts_with('.')
                    || fname.ends_with(".desktop")
                    || p.is_dir()
                    || !p.is_file()
                    || seen_paths.contains(&p)
                {
                    continue;
                }
                let mtime = ent
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                seen_paths.insert(p.clone());
                fallback.push((mtime, p));
            }
        }
        fallback.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (_, p) in fallback.into_iter().take(max_items - out.len()) {
            out.push(make_recent_entry(&p, &ctx.home_dir));
        }
    }

    out
}
