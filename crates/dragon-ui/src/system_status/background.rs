//! Independent desktop wallpaper and background color configuration.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::theme_io::candidate_besos_dirs;

/// Canonical default desktop wallpaper asset (dark slate theme-independent SVG background).
pub const DEFAULT_BESOS_BACKGROUND_SVG: &str =
    "/usr/share/backgrounds/besos/besos-wallpaper-dark.svg";
/// Backward-compatible alias pointing to the canonical SVG wallpaper asset.
pub const DEFAULT_BESOS_BACKGROUND_PNG: &str = DEFAULT_BESOS_BACKGROUND_SVG;
/// Canonical default desktop fallback fill color matching the dark background.
pub const DEFAULT_BESOS_BACKGROUND_COLOR: &str = "#424952";
/// Canonical default centered Bearded Dragon logo hex color on the dark background.
pub const DEFAULT_BESOS_BACKGROUND_LOGO_COLOR: &str = "#00A896";

fn default_logo_color_string() -> String {
    DEFAULT_BESOS_BACKGROUND_LOGO_COLOR.to_string()
}

/// Independent desktop background state (not coupled to theme presets).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopBackground {
    pub wallpaper: String,
    pub color: String,
    #[serde(default = "default_logo_color_string")]
    pub logo_color: String,
}

impl Default for DesktopBackground {
    fn default() -> Self {
        Self {
            wallpaper: DEFAULT_BESOS_BACKGROUND_SVG.to_string(),
            color: DEFAULT_BESOS_BACKGROUND_COLOR.to_string(),
            logo_color: DEFAULT_BESOS_BACKGROUND_LOGO_COLOR.to_string(),
        }
    }
}

/// Normalizes desktop wallpaper paths: preserves native `.svg` and user raster
/// image paths verbatim, and transparently migrates missing legacy built-in `.png`
/// wallpaper paths (`/usr/share/backgrounds/besos/*.png`) to their `.svg` originals.
pub fn normalize_wallpaper_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return DEFAULT_BESOS_BACKGROUND_SVG.to_string();
    }
    if let Some(stem) = trimmed.strip_suffix(".png") {
        if !Path::new(trimmed).is_file() {
            let svg_candidate = format!("{stem}.svg");
            if Path::new(&svg_candidate).is_file()
                || trimmed.starts_with("/usr/share/backgrounds/besos/")
            {
                return svg_candidate;
            }
        }
    }
    trimmed.to_string()
}

/// Backward-compatible alias for [`normalize_wallpaper_path`].
pub fn normalize_wallpaper_png_path(raw: &str) -> String {
    normalize_wallpaper_path(raw)
}

/// Infers a matching solid fallback background hex color for built-in BesOS wallpapers.
pub fn infer_background_color_for_path(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.contains("wallpaper-light") {
        "#A3AABE"
    } else if lower.contains("teal-abstract") {
        "#0D3B3C"
    } else {
        DEFAULT_BESOS_BACKGROUND_COLOR
    }
}

/// Infers a matching Bearded Dragon logo hex color for built-in BesOS wallpapers.
pub fn infer_logo_color_for_path(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.contains("wallpaper-light") {
        "#014D4E"
    } else {
        DEFAULT_BESOS_BACKGROUND_LOGO_COLOR
    }
}

fn parse_background_toml(content: &str) -> Option<DesktopBackground> {
    #[derive(Deserialize)]
    struct BgWrapper {
        background: Option<DesktopBackground>,
    }
    if let Ok(w) = toml::from_str::<BgWrapper>(content) {
        if let Some(bg) = w.background {
            return Some(bg);
        }
    }
    toml::from_str::<DesktopBackground>(content).ok()
}

/// Loads the independent desktop background configuration (`background.toml`),
/// falling back to the canonical dark background (`besos-wallpaper-dark.svg`, `#424952`).
pub fn load_active_background() -> DesktopBackground {
    for dir in candidate_besos_dirs() {
        let p = dir.join("background.toml");
        if let Ok(content) = fs::read_to_string(&p) {
            if let Some(mut bg) = parse_background_toml(&content) {
                bg.wallpaper = if bg.wallpaper.trim().is_empty() {
                    DEFAULT_BESOS_BACKGROUND_SVG.to_string()
                } else {
                    normalize_wallpaper_path(&bg.wallpaper)
                };
                if bg.color.trim().is_empty() {
                    bg.color = infer_background_color_for_path(&bg.wallpaper).to_string();
                }
                if bg.logo_color.trim().is_empty() {
                    bg.logo_color = infer_logo_color_for_path(&bg.wallpaper).to_string();
                }
                return bg;
            }
        }
    }
    DesktopBackground::default()
}
