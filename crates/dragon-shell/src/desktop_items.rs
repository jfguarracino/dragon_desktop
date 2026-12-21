//! Dynamic BesOS Desktop Icon Discovery, Layout, Selection & Double-Click State Machine.

mod discovery;
mod layout;
#[cfg(test)]
mod tests;

pub use discovery::{desktop_dir_signature, user_desktop_dir};
pub use layout::{
    compute_desktop_items, compute_desktop_items_with_positions, hit_test_desktop_items,
};

use std::path::{Path, PathBuf};
use std::time::Instant;

pub const DESKTOP_ICON_W: f64 = 96.0;
pub const DESKTOP_ICON_H: f64 = 100.0;
pub const DESKTOP_COL_STEP: f64 = 110.0;
pub const DESKTOP_ROW_STEP: f64 = 108.0;

pub const DOUBLE_CLICK_MAX_MS: u128 = 850;

/// Visual vector fallback glyph category when a desktop item has no BesOS PNG icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopIconHint {
    PngOnly,
    Folder,
    TextFile,
    CodeFile,
    ImageFile,
    VideoFile,
    GenericFile,
    AppLauncher,
}

/// Semantic type and launch payload for a rendered Desktop icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopItemKind {
    BuiltinApp {
        app_id: String,
        command: String,
        desktop_file: Option<PathBuf>,
    },
    DesktopLauncher {
        app_id: String,
        command: String,
        args: Vec<String>,
        path: PathBuf,
    },
    Directory {
        path: PathBuf,
    },
    File {
        path: PathBuf,
    },
    Trash,
}

/// Concrete positioned desktop item rendered on the BesOS wallpaper surface.
#[derive(Debug, Clone, PartialEq)]
pub struct DesktopItem {
    pub id: String,
    pub display_name: String,
    pub label1: String,
    pub label2: Option<String>,
    pub icon_stem: String,
    pub icon_primary: String,
    pub icon_fallback: String,
    pub icon_hint: DesktopIconHint,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub kind: DesktopItemKind,
}

impl DesktopItem {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn unplaced(
        id: String,
        display_name: String,
        label1: String,
        label2: Option<String>,
        icon_stem: String,
        icon_primary: String,
        icon_fallback: String,
        icon_hint: DesktopIconHint,
        kind: DesktopItemKind,
    ) -> Self {
        Self {
            id,
            display_name,
            label1,
            label2,
            icon_stem,
            icon_primary,
            icon_fallback,
            icon_hint,
            x: 0.0,
            y: 0.0,
            w: DESKTOP_ICON_W,
            h: DESKTOP_ICON_H,
            kind,
        }
    }

    pub fn backing_path(&self) -> Option<&Path> {
        match &self.kind {
            DesktopItemKind::BuiltinApp { desktop_file, .. } => desktop_file.as_deref(),
            DesktopItemKind::DesktopLauncher { path, .. }
            | DesktopItemKind::Directory { path }
            | DesktopItemKind::File { path } => Some(path.as_path()),
            DesktopItemKind::Trash => None,
        }
    }

    pub fn contains_point(&self, px: i32, py: i32) -> bool {
        let fx = px as f64;
        let fy = py as f64;
        fx >= self.x - 6.0
            && fx <= self.x + self.w + 6.0
            && fy >= self.y - 4.0
            && fy <= self.y + self.h + 4.0
    }
}

/// Pure-Rust monotonic double-click detector for desktop icons: single-click strictly selects
/// and a second click hitting the same `item_id` within `DOUBLE_CLICK_MAX_MS` opens/launches,
/// independent of evdev timestamp skew or icon-to-label pointer drift inside the tile.
#[derive(Debug, Default, Clone)]
pub struct DoubleClickTracker {
    last_id: Option<String>,
    last_at: Option<Instant>,
}

impl DoubleClickTracker {
    pub const fn new() -> Self {
        Self {
            last_id: None,
            last_at: None,
        }
    }

    pub fn reset(&mut self) {
        self.last_id = None;
        self.last_at = None;
    }

    /// Records a left-button press on `item_id` using `Instant::now()`.
    pub fn record_click(&mut self, item_id: &str) -> bool {
        self.record_click_at(item_id, Instant::now())
    }

    /// Testable variant recording a left-button press on `item_id` at `now`.
    /// Returns `true` if this press completes a double-click (and resets the tracker).
    pub fn record_click_at(&mut self, item_id: &str, now: Instant) -> bool {
        let is_same = self.last_id.as_deref() == Some(item_id);
        let timely = self
            .last_at
            .map(|t| now.saturating_duration_since(t).as_millis() <= DOUBLE_CLICK_MAX_MS)
            .unwrap_or(false);
        if is_same && timely {
            self.reset();
            true
        } else {
            self.last_id = Some(item_id.to_string());
            self.last_at = Some(now);
            false
        }
    }
}
