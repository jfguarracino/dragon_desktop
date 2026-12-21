//! Persistent preferences for the BesOS Plain Text Editor (`bes-editor`).
//!
//! Stored cleanly in `~/.config/besos/editor.toml` (or `$BESOS_CONFIG_DIR/editor.toml`
//! in tests and pre-seeded live profiles).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const MIN_FONT_PT: u32 = 8;
pub const MAX_FONT_PT: u32 = 32;
pub const DEFAULT_FONT_PT: u32 = 12;
pub const MAX_RECENT_FILES: usize = 10;

/// User-configurable plain text editor settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorConfig {
    /// Wrap long lines cleanly at word boundaries inside the viewport.
    pub word_wrap: bool,
    /// Show line numbers in the Debian GtkSourceView left gutter.
    pub show_line_numbers: bool,
    /// Highlight the active cursor line subtly.
    pub highlight_current_line: bool,
    /// Enable Debian GtkSourceView syntax highlighting for recognized file formats
    /// (plain `.txt` files always render as clean uncolored plain text).
    pub syntax_highlighting: bool,
    /// Automatically match previous line indentation on Enter.
    pub auto_indent: bool,
    /// Visual tab width in spaces (`2`, `4`, or `8`).
    pub tab_width: u32,
    /// Insert spaces instead of hard tab characters.
    pub insert_spaces: bool,
    /// Editor monospace font size in points (`8..=32`).
    pub font_size_pt: u32,
    /// Most recently opened/saved document paths (newest first).
    pub recent_files: Vec<String>,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            word_wrap: true,
            show_line_numbers: true,
            highlight_current_line: true,
            syntax_highlighting: true,
            auto_indent: true,
            tab_width: 4,
            insert_spaces: true,
            font_size_pt: DEFAULT_FONT_PT,
            recent_files: Vec::new(),
        }
    }
}

impl EditorConfig {
    /// Clamps numeric fields to safe display ranges.
    pub fn sanitize(&mut self) {
        self.font_size_pt = self.font_size_pt.clamp(MIN_FONT_PT, MAX_FONT_PT);
        self.tab_width = match self.tab_width {
            0..=2 => 2,
            3..=5 => 4,
            _ => 8,
        };
        self.recent_files.truncate(MAX_RECENT_FILES);
    }

    /// Records a file path at the front of the MRU recent-files list (deduplicated).
    pub fn record_recent_file(&mut self, path: &Path) {
        let p = path.to_string_lossy().to_string();
        if p.is_empty() {
            return;
        }
        self.recent_files.retain(|existing| existing != &p);
        self.recent_files.insert(0, p);
        self.recent_files.truncate(MAX_RECENT_FILES);
    }

    /// Adjusts editor font size within `[MIN_FONT_PT, MAX_FONT_PT]`.
    pub fn step_font_size(&mut self, delta: i32) -> u32 {
        let next = (self.font_size_pt as i32 + delta).clamp(MIN_FONT_PT as i32, MAX_FONT_PT as i32);
        self.font_size_pt = next as u32;
        self.font_size_pt
    }
}

/// Resolves the BesOS editor configuration path (`$BESOS_CONFIG_DIR/editor.toml` or
/// `~/.config/besos/editor.toml`).
pub fn resolve_config_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("BESOS_CONFIG_DIR") {
        let p = PathBuf::from(dir);
        if !p.as_os_str().is_empty() {
            return p.join("editor.toml");
        }
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".config/besos/editor.toml")
}

/// Loads [`EditorConfig`] from disk, falling back gracefully to defaults if missing/corrupt.
pub fn load_config_from(path: &Path) -> EditorConfig {
    let mut cfg = fs::read_to_string(path)
        .ok()
        .and_then(|raw| toml::from_str::<EditorConfig>(&raw).ok())
        .unwrap_or_default();
    cfg.sanitize();
    cfg
}

/// Loads [`EditorConfig`] from the active user config path.
pub fn load_config() -> EditorConfig {
    load_config_from(&resolve_config_path())
}

/// Persists [`EditorConfig`] atomically to the given path.
pub fn save_config_to(path: &Path, cfg: &EditorConfig) -> anyhow::Result<()> {
    let mut clean = cfg.clone();
    clean.sanitize();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let serialized = toml::to_string_pretty(&clean)?;
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, serialized)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Saves [`EditorConfig`] to the active user config path (best-effort).
pub fn save_config(cfg: &EditorConfig) {
    let _ = save_config_to(&resolve_config_path(), cfg);
}
