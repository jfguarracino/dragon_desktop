//! Shared BesOS launcher category catalog, desktop entry discovery,
//! favourites persistence, and recent-files reader used by both the
//! Wayland/Cairo Rollout Menu hook (`besos-desktop-icons-hook`) and
//! the GTK Dock Overview / Fallback Launcher (`bes-start-menu`).

mod builtins;
mod categories;
mod discovery;
mod recent;
#[cfg(test)]
mod tests;

pub use categories::*;
pub use discovery::discover_menu_apps;
pub use recent::discover_recent_files;

use std::fs;
use std::path::PathBuf;

/// Discovery paths context so both production BesOS sessions and isolated
/// temporary-directory unit tests share identical discovery logic.
#[derive(Debug, Clone)]
pub struct MenuCatalogContext {
    pub home_dir: PathBuf,
    pub shared_apps_toml: PathBuf,
    pub app_dirs: Vec<PathBuf>,
    pub recent_xbel: PathBuf,
    pub favourites_file: PathBuf,
}

impl MenuCatalogContext {
    pub fn live_default() -> Self {
        let home_dir = std::env::var("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/home/besos"));
        let recent_xbel = home_dir.join(".local/share/recently-used.xbel");
        let favourites_file = crate::paths::user_config_dir()
            .unwrap_or_else(|| home_dir.join(".config/dragon"))
            .join("favourites.toml");
        let app_dirs = vec![
            home_dir.join(".local/share/applications"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
        ];
        Self {
            home_dir,
            shared_apps_toml: PathBuf::from("/var/lib/besos/shared-apps.toml"),
            app_dirs,
            recent_xbel,
            favourites_file,
        }
    }
}

/// Filters pre-discovered application and recent-file lists for the given category and query
/// without touching the filesystem.
pub fn filter_cached_menu_entries(
    apps: &[MenuAppEntry],
    recents: &[MenuAppEntry],
    category: MenuCategory,
    query: &str,
) -> Vec<MenuAppEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return match category {
            MenuCategory::RecentFiles => recents.to_vec(),
            _ => {
                let mut filtered: Vec<MenuAppEntry> = apps
                    .iter()
                    .filter(|item| item.matches_category(category))
                    .cloned()
                    .collect();
                filtered.sort_by(cmp_menu_entries_alpha);
                filtered
            }
        };
    }

    let mut ranked: Vec<(u8, bool, MenuAppEntry)> = Vec::new();
    for app in apps {
        if let Some(score) = app.search_score(&q) {
            ranked.push((score, false, app.clone()));
        }
    }
    for recent in recents {
        if let Some(score) = recent.search_score(&q) {
            ranked.push((score, true, recent.clone()));
        }
    }
    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| cmp_menu_entries_alpha(&a.2, &b.2))
    });
    ranked.into_iter().map(|(_, _, item)| item).collect()
}

/// Returns filtered menu entries for the given category and search query.
/// When `query` is non-empty, searches globally across all apps and recent files.
pub fn filter_menu_entries(
    ctx: &MenuCatalogContext,
    is_live: bool,
    category: MenuCategory,
    query: &str,
) -> Vec<MenuAppEntry> {
    let q = query.trim();
    if q.is_empty() && category == MenuCategory::RecentFiles {
        return discover_recent_files(ctx, 24);
    }
    let apps = discover_menu_apps(ctx, is_live);
    let recents = if q.is_empty() {
        Vec::new()
    } else {
        discover_recent_files(ctx, 24)
    };
    filter_cached_menu_entries(&apps, &recents, category, query)
}

/// Toggles an application ID in `$HOME/.config/besos/favourites.toml` and returns new state.
pub fn toggle_favourite(ctx: &MenuCatalogContext, is_live: bool, app_id: &str) -> bool {
    let apps = discover_menu_apps(ctx, is_live);
    let mut favs: Vec<String> = apps
        .iter()
        .filter(|a| a.is_favourite)
        .map(|a| a.app_id.clone())
        .collect();
    let now_fav = if let Some(pos) = favs.iter().position(|id| id == app_id) {
        favs.remove(pos);
        false
    } else {
        favs.push(app_id.to_string());
        true
    };
    if let Some(parent) = ctx.favourites_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let body = favs
        .iter()
        .map(|s| format!("\"{}\"", s.replace('"', "")))
        .collect::<Vec<_>>()
        .join(", ");
    let _ = fs::write(&ctx.favourites_file, format!("items = [{}]\n", body));
    now_fav
}
