//! Pure Appearance data models, image browser helpers, and the Milestone 11
//! preview-only `Cancel` / `Apply` / `Save` session state machine.

use std::fs;
use std::path::{Path, PathBuf};

use dragon_ui::system_status::normalize_wallpaper_path;
use dragon_ui::theme_model::{AccentColor, BesTheme};

use crate::config::{apply_theme, save_active_background};

/// Supported image file extensions for desktop background browsing.
pub const SUPPORTED_IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "svg", "webp", "bmp", "gif"];

/// Kind of entry displayed in the Appearance image file navigation pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserItemKind {
    Directory,
    Image,
}

/// A single navigable folder or selectable image file in the left browser pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserItem {
    pub name: String,
    pub path: PathBuf,
    pub kind: BrowserItemKind,
}

/// Returns `true` if `path` has a supported desktop background image extension.
pub fn is_supported_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    SUPPORTED_IMAGE_EXTENSIONS.contains(&lower.as_str())
}

/// Maps the Light/Dark toggle switch state (`false` = Light, `true` = Dark) to the
/// canonical Solid BesOS theme preset (`solid-light` / `solid-dark`).
#[cfg_attr(not(test), allow(dead_code))]
pub fn theme_for_dark_toggle(dark_enabled: bool) -> BesTheme {
    BesTheme::for_mode(dark_enabled, false)
}

/// Maps the combined `(dark_enabled, glass_enabled)` Appearance toggles to one of
/// the four official BesOS themes: `solid-light`, `solid-dark`, `glass-light`, `glass-dark`.
pub fn theme_for_appearance_toggles(dark_enabled: bool, glass_enabled: bool) -> BesTheme {
    BesTheme::for_mode(dark_enabled, glass_enabled)
}

/// Lists navigable subdirectories and supported image files in `dir`, optionally
/// filtered case-insensitively by `search_query` (directories first, both sorted alphabetically).
pub fn list_directory_images(dir: &Path, search_query: &str) -> Vec<BrowserItem> {
    let query = search_query.trim().to_ascii_lowercase();
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut dirs = Vec::new();
    let mut images = Vec::new();

    for ent in rd.flatten() {
        let path = ent.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if !query.is_empty() && !name.to_ascii_lowercase().contains(&query) {
            continue;
        }

        if path.is_dir() {
            dirs.push(BrowserItem {
                name: name.to_string(),
                path,
                kind: BrowserItemKind::Directory,
            });
        } else if path.is_file() && is_supported_image_path(&path) {
            images.push(BrowserItem {
                name: name.to_string(),
                path,
                kind: BrowserItemKind::Image,
            });
        }
    }

    dirs.sort_by_key(|a| a.name.to_ascii_lowercase());
    images.sort_by_key(|a| a.name.to_ascii_lowercase());

    dirs.extend(images);
    dirs
}

/// Resolves the initial directory opened by the left image navigation pane.
pub fn initial_background_dir(active_wallpaper: &str) -> PathBuf {
    let wp_path = Path::new(active_wallpaper.trim());
    if let Some(parent) = wp_path.parent() {
        if parent.is_dir() {
            return parent.to_path_buf();
        }
    }
    let system_wallpapers = PathBuf::from("/usr/share/backgrounds/besos");
    if system_wallpapers.is_dir() {
        return system_wallpapers;
    }
    if let Ok(home) = std::env::var("HOME") {
        let pictures = PathBuf::from(&home).join("Pictures");
        if pictures.is_dir() {
            return pictures;
        }
        let home_pb = PathBuf::from(home);
        if home_pb.is_dir() {
            return home_pb;
        }
    }
    PathBuf::from("/")
}

/// Formats filename and detail line (optional dimensions + parent folder) for the preview caption.
pub fn format_image_meta(path: &Path, dims: Option<(i32, i32)>) -> (String, String) {
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown image")
        .to_string();
    let parent = path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let detail = match dims {
        Some((w, h)) if w > 0 && h > 0 => format!("{w} × {h} px  •  {parent}"),
        _ => parent,
    };
    (filename, detail)
}

pub(super) fn wallpapers_shortcut_dir() -> PathBuf {
    for dir in dragon_common::paths::background_search_dirs() {
        if dir.is_dir() {
            return dir;
        }
    }
    let repo = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/backgrounds"
    ));
    if repo.is_dir() {
        return repo;
    }
    home_shortcut_dir()
}

pub(super) fn home_shortcut_dir() -> PathBuf {
    std::env::var("HOME")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub(super) fn pictures_shortcut_dir() -> PathBuf {
    let home = home_shortcut_dir();
    let pics = home.join("Pictures");
    if pics.is_dir() {
        pics
    } else {
        home
    }
}

/// Snapshot of Appearance settings (theme + desktop background) used to track saved
/// session state vs currently applied live state so `Cancel`, `Apply`, and `Save` stay consistent.
#[derive(Debug, Clone, PartialEq)]
pub struct AppearanceSnapshot {
    pub theme: BesTheme,
    pub wallpaper: String,
    pub bg_color: String,
}

impl AppearanceSnapshot {
    pub fn is_dark(&self) -> bool {
        self.theme.is_dark()
    }

    pub fn is_glass(&self) -> bool {
        self.theme.is_glass()
    }

    pub fn has_active_window_border(&self) -> bool {
        self.theme.active_window_border
    }

    pub fn accent_color(&self) -> AccentColor {
        self.theme.accent_color()
    }
}

/// Pure, testable state machine powering the Appearance window's preview pane,
/// toggle switches, accent color picker, and `Cancel` / `Apply` / `Save` action buttons.
#[derive(Debug, Clone)]
pub struct AppearanceActionState {
    pub saved: AppearanceSnapshot,
    pub applied: AppearanceSnapshot,
    pub pending_dark: bool,
    pub pending_glass: bool,
    pub pending_active_border: bool,
    pub pending_accent: AccentColor,
    pub selected_image: Option<PathBuf>,
    pub selected_image_valid: bool,
    pub last_applied_source: Option<PathBuf>,
}

impl AppearanceActionState {
    pub fn new(
        initial_theme: BesTheme,
        initial_wallpaper: String,
        initial_bg_color: String,
        selected_image: Option<PathBuf>,
    ) -> Self {
        let is_dark = initial_theme.is_dark();
        let is_glass = initial_theme.is_glass();
        let has_border = initial_theme.active_window_border;
        let accent = initial_theme.accent_color();
        let snap = AppearanceSnapshot {
            theme: initial_theme,
            wallpaper: initial_wallpaper,
            bg_color: initial_bg_color,
        };
        Self {
            saved: snap.clone(),
            applied: snap,
            pending_dark: is_dark,
            pending_glass: is_glass,
            pending_active_border: has_border,
            pending_accent: accent,
            selected_image,
            selected_image_valid: true,
            last_applied_source: None,
        }
    }

    /// Returns `true` when `selected` matches the currently applied live desktop wallpaper.
    pub fn is_applied_wallpaper(&self, selected: &Path) -> bool {
        if let Some(ref last_src) = self.last_applied_source {
            if last_src == selected {
                return true;
            }
        }
        let sel_str = selected.to_string_lossy();
        normalize_wallpaper_path(&sel_str) == normalize_wallpaper_path(&self.applied.wallpaper)
            || sel_str == self.applied.wallpaper
    }

    pub fn has_pending_theme_change(&self) -> bool {
        self.pending_dark != self.applied.is_dark()
            || self.pending_glass != self.applied.is_glass()
            || self.pending_active_border != self.applied.has_active_window_border()
            || self.pending_accent != self.applied.accent_color()
    }

    pub fn has_pending_background_change(&self) -> bool {
        match self.selected_image.as_deref() {
            Some(sel) => !self.is_applied_wallpaper(sel),
            None => false,
        }
    }

    pub fn selection_usable(&self) -> bool {
        self.selected_image.is_none() || self.selected_image_valid
    }

    /// `Apply` is enabled whenever there is an unapplied valid background or theme change.
    pub fn can_apply(&self) -> bool {
        self.selection_usable()
            && (self.has_pending_background_change() || self.has_pending_theme_change())
    }

    /// `Save` is enabled whenever the current selection is valid (not an unreadable image).
    pub fn can_save(&self) -> bool {
        self.selection_usable()
    }

    /// Returns `true` when live theme toggles differ from the saved session baseline.
    pub fn has_uncommitted_theme_change(&self) -> bool {
        self.applied.theme != self.saved.theme
    }

    /// Applies theme toggles (`Light/Dark`, `Solid/Frosted Glass`, `Active Window Border`,
    /// and `Accent Color`) live to the running desktop immediately while preserving `saved`
    /// so `Cancel` can still revert.
    pub fn apply_live_theme_toggles(
        &mut self,
        dark_enabled: bool,
        glass_enabled: bool,
        active_border: bool,
        accent: AccentColor,
    ) -> anyhow::Result<bool> {
        self.pending_dark = dark_enabled;
        self.pending_glass = glass_enabled;
        self.pending_active_border = active_border;
        self.pending_accent = accent;
        if !self.has_pending_theme_change() {
            return Ok(false);
        }
        let target_theme = BesTheme::for_mode_with_accent(dark_enabled, glass_enabled, accent)
            .with_active_window_border(active_border);
        apply_theme(&target_theme)?;
        self.applied.theme = target_theme;
        Ok(true)
    }

    /// Applies any pending theme/background selection live to the running desktop while
    /// keeping `saved` intact so `Cancel` can still revert the session.
    pub fn apply_pending(&mut self) -> anyhow::Result<bool> {
        if !self.selection_usable() {
            anyhow::bail!("Selected image file cannot be decoded");
        }
        let mut changed = false;

        if self.has_pending_theme_change() {
            let target_theme = BesTheme::for_mode_with_accent(
                self.pending_dark,
                self.pending_glass,
                self.pending_accent,
            )
            .with_active_window_border(self.pending_active_border);
            apply_theme(&target_theme)?;
            self.applied.theme = target_theme;
            changed = true;
        }

        if let Some(selected) = self.selected_image.clone() {
            if !self.is_applied_wallpaper(&selected) {
                if !selected.is_file() {
                    anyhow::bail!("Image file does not exist: {}", selected.display());
                }
                let sel_str = selected.to_string_lossy().into_owned();
                let saved_bg = save_active_background(&sel_str, None)?;
                self.applied.wallpaper = saved_bg.wallpaper;
                self.applied.bg_color = saved_bg.color;
                self.last_applied_source = Some(selected);
                changed = true;
            }
        }

        Ok(changed)
    }

    /// Applies any pending changes and commits them as the new saved baseline.
    pub fn save_and_commit(&mut self) -> anyhow::Result<bool> {
        let changed = self.apply_pending()?;
        self.saved = self.applied.clone();
        Ok(changed)
    }

    /// Reverts any live changes applied during this session back to the saved baseline.
    /// Returns `Ok(true)` if the live desktop was reverted, `Ok(false)` if nothing was applied.
    pub fn cancel_and_revert(&mut self) -> anyhow::Result<bool> {
        let mut reverted = false;

        if self.applied.theme != self.saved.theme {
            apply_theme(&self.saved.theme)?;
            self.applied.theme = self.saved.theme.clone();
            reverted = true;
        }

        if normalize_wallpaper_path(&self.applied.wallpaper)
            != normalize_wallpaper_path(&self.saved.wallpaper)
            || self.applied.wallpaper != self.saved.wallpaper
            || self.applied.bg_color != self.saved.bg_color
        {
            let color_opt =
                (!self.saved.bg_color.trim().is_empty()).then_some(self.saved.bg_color.as_str());
            let restored = save_active_background(&self.saved.wallpaper, color_opt)?;
            self.applied.wallpaper = restored.wallpaper;
            self.applied.bg_color = restored.color;
            reverted = true;
        }

        self.pending_dark = self.saved.is_dark();
        self.pending_glass = self.saved.is_glass();
        self.pending_active_border = self.saved.has_active_window_border();
        self.pending_accent = self.saved.accent_color();
        self.last_applied_source = None;
        Ok(reverted)
    }
}
