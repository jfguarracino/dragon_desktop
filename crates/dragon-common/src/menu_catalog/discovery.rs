//! Application discovery from built-in specs, `shared-apps.toml`, and FreeDesktop `.desktop` files.

use super::builtins::BUILTIN_APPS;
use super::categories::{cmp_menu_entries_alpha, map_xdg_categories, MenuAppEntry};
use super::MenuCatalogContext;
use crate::config::unquote_toml_value;
use crate::desktop_actions::parse_desktop_exec_for_target;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn command_basename(cmd: &str) -> String {
    Path::new(cmd)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(cmd)
        .to_ascii_lowercase()
}

fn load_custom_favourites(path: &Path) -> Option<HashSet<String>> {
    let content = fs::read_to_string(path).ok()?;
    let mut set = HashSet::new();
    for raw in content.lines() {
        let t = raw.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with('[') {
            continue;
        }
        if let Some((_, rhs)) = t.split_once('=') {
            let clean = rhs.trim().trim_matches(|c| c == '[' || c == ']');
            for part in clean.split(',') {
                let item = part.trim().trim_matches(|c| c == '"' || c == '\'');
                if !item.is_empty() {
                    set.insert(item.to_string());
                }
            }
        } else {
            let item = t.trim_matches(|c| c == '"' || c == '\'' || c == ',');
            if !item.is_empty() && item != "]" {
                set.insert(item.to_string());
            }
        }
    }
    Some(set)
}

fn icon_stem_from_raw(raw_icon: &str) -> String {
    let file = Path::new(raw_icon.trim())
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if !file.is_empty() && (crate::paths::icon_stem_exists(file) || file.starts_with("icon-")) {
        return file.to_string();
    }
    "icon-app-generic".to_string()
}

#[derive(Default)]
struct SharedAppDraft {
    id: String,
    name: String,
    desc: String,
    cat: String,
    exec_cmd: String,
    icon: String,
}

impl SharedAppDraft {
    fn into_entry(self, fav_overrides: Option<&HashSet<String>>) -> Option<MenuAppEntry> {
        if self.id.is_empty() || self.name.is_empty() || self.exec_cmd.is_empty() {
            return None;
        }
        let parts: Vec<String> = self.exec_cmd.split_whitespace().map(String::from).collect();
        let (cmd, rest) = parts.split_first()?;
        let is_fav = fav_overrides
            .map(|set| set.contains(&self.id) || set.contains(cmd.as_str()))
            .unwrap_or(false);
        Some(MenuAppEntry {
            app_id: self.id,
            title: self.name,
            subtitle: if self.desc.is_empty() {
                "Shared BesOS application".to_string()
            } else {
                self.desc
            },
            command: cmd.clone(),
            args: rest.to_vec(),
            icon_stem: icon_stem_from_raw(&self.icon),
            categories: map_xdg_categories(&self.cat),
            is_favourite: is_fav,
            is_recent_file: false,
            live_only: false,
        })
    }
}

fn parse_shared_apps_toml(path: &Path, fav_overrides: Option<&HashSet<String>>) -> Vec<MenuAppEntry> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    let mut draft: Option<SharedAppDraft> = None;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[apps]]" {
            if let Some(prev) = draft.take() {
                if let Some(entry) = prev.into_entry(fav_overrides) {
                    entries.push(entry);
                }
            }
            draft = Some(SharedAppDraft::default());
            continue;
        }
        if let Some(d) = draft.as_mut() {
            if let Some((k, v)) = line.split_once('=') {
                let val = unquote_toml_value(v);
                match k.trim() {
                    "id" => d.id = val,
                    "name" => d.name = val,
                    "description" => d.desc = val,
                    "category" => d.cat = val,
                    "exec_cmd" => d.exec_cmd = val,
                    "icon" => d.icon = val,
                    _ => {}
                }
            }
        }
    }
    if let Some(last) = draft {
        if let Some(entry) = last.into_entry(fav_overrides) {
            entries.push(entry);
        }
    }
    entries
}

fn parse_desktop_file(path: &Path, fav_overrides: Option<&HashSet<String>>) -> Option<MenuAppEntry> {
    let raw = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut name = String::new();
    let mut comment = String::new();
    let mut exec_raw = String::new();
    let mut icon_raw = String::new();
    let mut cats_raw = String::new();
    let mut hidden = false;
    let mut no_display = false;
    let mut is_app = true;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "Type" => is_app = v.trim() == "Application",
                "Name" if name.is_empty() => name = v.trim().to_string(),
                "Comment" | "GenericName" if comment.is_empty() => comment = v.trim().to_string(),
                "Exec" => exec_raw = v.trim().to_string(),
                "Icon" => icon_raw = v.trim().to_string(),
                "Categories" => cats_raw = v.trim().to_string(),
                "NoDisplay" => no_display = v.trim().eq_ignore_ascii_case("true"),
                "Hidden" => hidden = v.trim().eq_ignore_ascii_case("true"),
                _ => {}
            }
        }
    }

    if !is_app || hidden || no_display || name.is_empty() || exec_raw.is_empty() {
        return None;
    }

    let (cmd, args) = parse_desktop_exec_for_target(&exec_raw, None)?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("desktop-app")
        .to_string();
    let is_fav = fav_overrides
        .map(|set| set.contains(&stem) || set.contains(&cmd))
        .unwrap_or(false);

    Some(MenuAppEntry {
        app_id: stem,
        title: name,
        subtitle: if comment.is_empty() {
            "Installed application".to_string()
        } else {
            comment
        },
        command: cmd,
        args,
        icon_stem: icon_stem_from_raw(&icon_raw),
        categories: map_xdg_categories(&cats_raw),
        is_favourite: is_fav,
        is_recent_file: false,
        live_only: false,
    })
}

/// Discovers all applications (built-in BesOS apps + shared Bes Store apps + `.desktop` files).
pub fn discover_menu_apps(ctx: &MenuCatalogContext, is_live: bool) -> Vec<MenuAppEntry> {
    let fav_overrides = load_custom_favourites(&ctx.favourites_file);
    let mut apps = Vec::new();
    let mut seen_cmds = HashSet::new();
    let mut seen_titles = HashSet::new();

    for b in BUILTIN_APPS {
        if b.live_only && !is_live {
            continue;
        }
        let is_fav = fav_overrides
            .as_ref()
            .map(|set| set.contains(b.app_id) || set.contains(b.command))
            .unwrap_or(b.default_fav);
        seen_cmds.insert(command_basename(b.command));
        seen_titles.insert(b.title.to_ascii_lowercase());
        apps.push(MenuAppEntry {
            app_id: b.app_id.to_string(),
            title: b.title.to_string(),
            subtitle: b.subtitle.to_string(),
            command: b.command.to_string(),
            args: b.args.iter().map(|s| (*s).to_string()).collect(),
            icon_stem: b.icon_stem.to_string(),
            categories: b.categories.to_vec(),
            is_favourite: is_fav,
            is_recent_file: false,
            live_only: b.live_only,
        });
    }

    let mut try_push = |entry: MenuAppEntry, skip_legacy_bins: bool| {
        let bin = command_basename(&entry.command);
        let tl = entry.title.to_ascii_lowercase();
        let is_legacy = skip_legacy_bins
            && matches!(
                bin.as_str(),
                "bes-theme-manager" | "bes-power" | "bes-trash" | "bes-terminal-config"
            );
        if is_legacy || seen_titles.contains(&tl) || (bin != "flatpak" && seen_cmds.contains(&bin))
        {
            return;
        }
        seen_titles.insert(tl);
        if bin != "flatpak" {
            seen_cmds.insert(bin);
        }
        apps.push(entry);
    };

    for shared in parse_shared_apps_toml(&ctx.shared_apps_toml, fav_overrides.as_ref()) {
        try_push(shared, false);
    }

    for dir in &ctx.app_dirs {
        let Ok(rd) = fs::read_dir(dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            if p.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            if let Some(entry) = parse_desktop_file(&p, fav_overrides.as_ref()) {
                try_push(entry, true);
            }
        }
    }

    apps.sort_by(cmp_menu_entries_alpha);
    apps
}
