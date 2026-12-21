//! Pinned Taskbar & Floating Dock launcher persistence (`~/.config/besos/pinned-apps.toml`).

use crate::config::{
    atomic_write_bytes, besos_user_config_dir, home_dir_or_root, unquote_toml_value,
};
use crate::menu_catalog::MenuAppEntry;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// A launcher application pinned to the BesOS Taskbar or Floating Dock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedAppEntry {
    pub app_id: String,
    pub title: String,
    pub command: String,
    pub args: Vec<String>,
    pub icon_stem: String,
}

/// Default pinned launchers shipped with BesOS (Aronnax Files & Terminal).
pub fn default_pinned_apps() -> Vec<PinnedAppEntry> {
    vec![
        PinnedAppEntry {
            app_id: "aronnax".to_string(),
            title: "Aronnax Files".to_string(),
            command: "/usr/local/bin/aronnax".to_string(),
            args: Vec::new(),
            icon_stem: "icon-aronnax".to_string(),
        },
        PinnedAppEntry {
            app_id: "bes-terminal".to_string(),
            title: "Terminal".to_string(),
            command: "/usr/local/bin/bes-terminal".to_string(),
            args: Vec::new(),
            icon_stem: "icon-terminal".to_string(),
        },
    ]
}

/// Resolves the active user's `pinned-apps.toml` path (honoring `BESOS_CONFIG_DIR`).
pub fn pinned_apps_path() -> PathBuf {
    besos_user_config_dir()
        .map(|d| d.join("pinned-apps.toml"))
        .unwrap_or_else(|| home_dir_or_root().join(".config/besos/pinned-apps.toml"))
}

fn parse_toml_string_array(raw: &str) -> Vec<String> {
    let trimmed = raw
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut escape = false;
    for ch in trimmed.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escape = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == ',' && !in_quotes {
            let item = cur.trim().to_string();
            if !item.is_empty() {
                out.push(item);
            }
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    let tail = cur.trim().to_string();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

#[derive(Default)]
struct PinnedDraft {
    app_id: String,
    title: String,
    command: String,
    args: Vec<String>,
    icon_stem: String,
}

impl PinnedDraft {
    fn into_entry(self) -> Option<PinnedAppEntry> {
        if self.app_id.is_empty() || self.command.is_empty() {
            return None;
        }
        Some(PinnedAppEntry {
            title: if self.title.is_empty() {
                self.app_id.clone()
            } else {
                self.title
            },
            app_id: self.app_id,
            command: self.command,
            args: self.args,
            icon_stem: if self.icon_stem.is_empty() {
                "icon-app-generic".to_string()
            } else {
                self.icon_stem
            },
        })
    }
}

/// Loads pinned Taskbar/Dock apps from `path`, falling back to [`default_pinned_apps`] when absent.
pub fn load_pinned_apps_from(path: &Path) -> Vec<PinnedAppEntry> {
    let Ok(raw) = fs::read_to_string(path) else {
        return default_pinned_apps();
    };
    let mut entries = Vec::new();
    let mut draft: Option<PinnedDraft> = None;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[pinned]]" {
            if let Some(prev) = draft.take().and_then(PinnedDraft::into_entry) {
                entries.push(prev);
            }
            draft = Some(PinnedDraft::default());
            continue;
        }
        if let Some(d) = draft.as_mut() {
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "app_id" => d.app_id = unquote_toml_value(v),
                    "title" => d.title = unquote_toml_value(v),
                    "command" => d.command = unquote_toml_value(v),
                    "args" => d.args = parse_toml_string_array(v),
                    "icon_stem" => d.icon_stem = unquote_toml_value(v),
                    _ => {}
                }
            }
        }
    }
    if let Some(last) = draft.and_then(PinnedDraft::into_entry) {
        entries.push(last);
    }
    entries
}

/// Loads the active user's pinned Taskbar/Dock apps.
pub fn load_pinned_apps() -> Vec<PinnedAppEntry> {
    load_pinned_apps_from(&pinned_apps_path())
}

fn write_quoted_toml_value(out: &mut String, raw: &str) {
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' | '\n' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out.push('"');
}

/// Persists `items` atomically to `path`.
pub fn save_pinned_apps_to(path: &Path, items: &[PinnedAppEntry]) -> io::Result<()> {
    let mut out = String::with_capacity(64 + items.len() * 192);
    out.push_str("# BesOS Taskbar & Floating Dock Pinned Applications\n");
    for item in items {
        out.push_str("\n[[pinned]]\napp_id = ");
        write_quoted_toml_value(&mut out, &item.app_id);
        out.push_str("\ntitle = ");
        write_quoted_toml_value(&mut out, &item.title);
        out.push_str("\ncommand = ");
        write_quoted_toml_value(&mut out, &item.command);
        out.push_str("\nargs = [");
        for (i, a) in item.args.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_quoted_toml_value(&mut out, a);
        }
        out.push_str("]\nicon_stem = ");
        write_quoted_toml_value(&mut out, &item.icon_stem);
        out.push('\n');
    }
    atomic_write_bytes(path, out.as_bytes(), Some(0o644), false)
}

/// Returns `true` if `app_id` is currently pinned to the Taskbar/Dock.
pub fn is_app_pinned_in(path: &Path, app_id: &str) -> bool {
    load_pinned_apps_from(path)
        .iter()
        .any(|p| p.app_id == app_id)
}

/// Returns `true` if `app_id` is currently pinned in the active user's Taskbar/Dock.
pub fn is_app_pinned(app_id: &str) -> bool {
    is_app_pinned_in(&pinned_apps_path(), app_id)
}

/// Toggles an application in `path` and returns `true` if now pinned, `false` if unpinned.
pub fn toggle_pinned_app_in(path: &Path, entry: &MenuAppEntry) -> bool {
    let mut items = load_pinned_apps_from(path);
    if let Some(pos) = items.iter().position(|p| p.app_id == entry.app_id) {
        items.remove(pos);
        let _ = save_pinned_apps_to(path, &items);
        false
    } else {
        items.push(PinnedAppEntry {
            app_id: entry.app_id.clone(),
            title: entry.title.clone(),
            command: entry.command.clone(),
            args: entry.args.clone(),
            icon_stem: entry.icon_stem.clone(),
        });
        let _ = save_pinned_apps_to(path, &items);
        true
    }
}

/// Toggles an application on the active user's Taskbar/Dock.
pub fn toggle_pinned_app(entry: &MenuAppEntry) -> bool {
    toggle_pinned_app_in(&pinned_apps_path(), entry)
}

/// Removes `app_id` from `path` if present, returning `true` if it was removed.
pub fn unpin_app_in(path: &Path, app_id: &str) -> bool {
    let mut items = load_pinned_apps_from(path);
    let before = items.len();
    items.retain(|p| p.app_id != app_id);
    if items.len() != before {
        let _ = save_pinned_apps_to(path, &items);
        true
    } else {
        false
    }
}

/// Removes `app_id` from the active user's Taskbar/Dock.
pub fn unpin_app(app_id: &str) -> bool {
    unpin_app_in(&pinned_apps_path(), app_id)
}
