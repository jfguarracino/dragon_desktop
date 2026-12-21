//! Mtime-validated in-memory cache for the BesOS Start Menu application catalog
//! and recent files list (`libbesos-desktop-icons.so`).
//!
//! Avoids synchronously scanning `/usr/share/applications` and parsing dozens of
//! `.desktop` files on every Start Menu button click, category switch, or search keystroke.

use dragon_common::menu_catalog::{
    discover_menu_apps, discover_recent_files, filter_cached_menu_entries, MenuAppEntry,
    MenuCatalogContext, MenuCategory,
};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

const FAST_TTL: Duration = Duration::from_millis(2000);

fn path_mtime(p: &Path) -> Option<SystemTime> {
    fs::metadata(p).ok()?.modified().ok()
}

fn compute_apps_fingerprint(ctx: &MenuCatalogContext) -> Vec<Option<SystemTime>> {
    let mut fp = Vec::with_capacity(2 + ctx.app_dirs.len());
    fp.push(path_mtime(&ctx.shared_apps_toml));
    fp.push(path_mtime(&ctx.favourites_file));
    for dir in &ctx.app_dirs {
        fp.push(path_mtime(dir));
    }
    fp
}

/// Caches discovered applications & recent files across Start Menu toggles and queries.
pub struct MenuCatalogCache {
    apps: Vec<MenuAppEntry>,
    apps_live: bool,
    apps_fp: Option<Vec<Option<SystemTime>>>,
    apps_checked_at: Option<Instant>,
    recents: Vec<MenuAppEntry>,
    recents_fp: Option<Option<SystemTime>>,
    recents_checked_at: Option<Instant>,
}

impl MenuCatalogCache {
    pub const fn new() -> Self {
        Self {
            apps: Vec::new(),
            apps_live: false,
            apps_fp: None,
            apps_checked_at: None,
            recents: Vec::new(),
            recents_fp: None,
            recents_checked_at: None,
        }
    }

    /// Forces full re-discovery on the next Start Menu query (e.g., after toggling a favourite).
    pub fn invalidate(&mut self) {
        self.apps_fp = None;
        self.apps_checked_at = None;
        self.recents_fp = None;
        self.recents_checked_at = None;
    }

    fn ensure_apps_fresh(&mut self, ctx: &MenuCatalogContext, is_live: bool) {
        let within_ttl = self.apps_fp.is_some()
            && self.apps_live == is_live
            && self
                .apps_checked_at
                .is_some_and(|t| t.elapsed() < FAST_TTL);
        if within_ttl {
            return;
        }
        let fp = compute_apps_fingerprint(ctx);
        self.apps_checked_at = Some(Instant::now());
        if self.apps_live == is_live && self.apps_fp.as_ref() == Some(&fp) {
            return;
        }
        self.apps = discover_menu_apps(ctx, is_live);
        self.apps_live = is_live;
        self.apps_fp = Some(fp);
    }

    fn ensure_recents_fresh(&mut self, ctx: &MenuCatalogContext) {
        let within_ttl = self.recents_fp.is_some()
            && self
                .recents_checked_at
                .is_some_and(|t| t.elapsed() < FAST_TTL);
        if within_ttl {
            return;
        }
        let fp = path_mtime(&ctx.recent_xbel);
        self.recents_checked_at = Some(Instant::now());
        if self.recents_fp == Some(fp) {
            return;
        }
        self.recents = discover_recent_files(ctx, 24);
        self.recents_fp = Some(fp);
    }

    /// Returns filtered entries from the in-memory cache, refreshing only when mtimes change.
    pub fn filter_entries(
        &mut self,
        ctx: &MenuCatalogContext,
        is_live: bool,
        category: MenuCategory,
        query: &str,
    ) -> Vec<MenuAppEntry> {
        let has_query = !query.trim().is_empty();
        if !has_query && category == MenuCategory::RecentFiles {
            self.ensure_recents_fresh(ctx);
            return self.recents.clone();
        }
        self.ensure_apps_fresh(ctx, is_live);
        if has_query {
            self.ensure_recents_fresh(ctx);
            filter_cached_menu_entries(&self.apps, &self.recents, category, query)
        } else {
            filter_cached_menu_entries(&self.apps, &[], category, "")
        }
    }
}

impl Default for MenuCatalogCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_menu_catalog_cache_reuses_apps_and_invalidates_cleanly() {
        let root = std::env::temp_dir().join(format!("besos-mcat-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let apps_dir = root.join("apps");
        fs::create_dir_all(&apps_dir).unwrap();
        let ctx = MenuCatalogContext {
            home_dir: root.clone(),
            shared_apps_toml: root.join("shared-apps.toml"),
            app_dirs: vec![apps_dir.clone()],
            recent_xbel: root.join("recently-used.xbel"),
            favourites_file: root.join("favourites.toml"),
        };

        let mut cache = MenuCatalogCache::new();
        let all_1 = cache.filter_entries(&ctx, false, MenuCategory::AllApplications, "");
        assert!(!all_1.is_empty());
        assert!(cache.apps_fp.is_some());

        let search = cache.filter_entries(&ctx, false, MenuCategory::AllApplications, "aronnax");
        assert!(search.iter().any(|e| e.app_id == "aronnax"));

        // Add a new .desktop entry, invalidate, and verify immediate pickup
        let desktop_file = apps_dir.join("custom-demo.desktop");
        fs::write(
            &desktop_file,
            "[Desktop Entry]\nType=Application\nName=Custom Demo App\nExec=/usr/bin/true\nCategories=Utility;\n",
        )
        .unwrap();
        cache.invalidate();
        let all_2 = cache.filter_entries(&ctx, false, MenuCategory::AllApplications, "");
        assert!(all_2.iter().any(|e| e.title == "Custom Demo App"));

        let _ = fs::remove_dir_all(&root);
        let _ = PathBuf::new();
    }
}
