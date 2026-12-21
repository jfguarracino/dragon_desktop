//! Embedded SVG templates and palette-driven SVG recoloring for BesOS folders and Aronnax.

use super::palette::AronnaxIconColor;
use std::borrow::Cow;
use std::fs;
use std::path::Path;

pub(super) const ICON_ARONNAX_SVG: &[u8] =
    include_bytes!("../../../../assets/icons/icon-aronnax.svg");
pub(super) const ICON_FOLDER_SVG: &[u8] =
    include_bytes!("../../../../assets/icons/icon-folder.svg");
pub(super) const ICON_HOME_SVG: &[u8] =
    include_bytes!("../../../../themes/BesOS-icons/scalable/places/user-home.svg");
pub(super) const ICON_DESKTOP_SVG: &[u8] =
    include_bytes!("../../../../themes/BesOS-icons/scalable/places/user-desktop.svg");
pub(super) const ICON_DOCUMENTS_SVG: &[u8] =
    include_bytes!("../../../../themes/BesOS-icons/scalable/places/folder-documents.svg");
pub(super) const ICON_DOWNLOAD_SVG: &[u8] =
    include_bytes!("../../../../themes/BesOS-icons/scalable/places/folder-download.svg");
pub(super) const ICON_MUSIC_SVG: &[u8] =
    include_bytes!("../../../../themes/BesOS-icons/scalable/places/folder-music.svg");
pub(super) const ICON_PICTURES_SVG: &[u8] =
    include_bytes!("../../../../themes/BesOS-icons/scalable/places/folder-pictures.svg");
pub(super) const ICON_VIDEOS_SVG: &[u8] =
    include_bytes!("../../../../themes/BesOS-icons/scalable/places/folder-videos.svg");
pub(super) const ICON_SNAPSHOTS_SVG: &[u8] =
    include_bytes!("../../../../themes/BesOS-icons/scalable/places/folder-snapshots.svg");

/// Canonical normalized icon key mapping stems and filenames across BesOS & Aronnax.
pub fn normalize_icon_stem(raw: &str) -> String {
    let base = Path::new(raw.trim())
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(raw.trim());
    base.to_ascii_lowercase()
}

/// Returns the canonical embedded SVG template bytes for known BesOS folder and Aronnax icons.
pub fn embedded_icon_svg_template(stem: &str) -> Option<&'static [u8]> {
    match normalize_icon_stem(stem).as_str() {
        "icon-aronnax" | "aronnax" | "system-file-manager" | "io.github.jfguarracino.aronnax" => {
            Some(ICON_ARONNAX_SVG)
        }
        "icon-folder" | "folder" | "inode-directory" | "folder-open" | "folder-drag-accept"
        | "folder-publicshare" | "folder-remote" | "folder-templates" => Some(ICON_FOLDER_SVG),
        "user-home" | "icon-home" => Some(ICON_HOME_SVG),
        "user-desktop" | "icon-desktop" => Some(ICON_DESKTOP_SVG),
        "folder-documents" | "icon-documents" => Some(ICON_DOCUMENTS_SVG),
        "folder-download" | "icon-downloads" => Some(ICON_DOWNLOAD_SVG),
        "folder-music" | "icon-music" => Some(ICON_MUSIC_SVG),
        "folder-pictures" | "icon-pictures" => Some(ICON_PICTURES_SVG),
        "folder-videos" | "icon-videos" => Some(ICON_VIDEOS_SVG),
        "folder-snapshots" | "icon-snapshots" => Some(ICON_SNAPSHOTS_SVG),
        _ => None,
    }
}

/// Returns `true` when `stem` represents a BesOS folder icon or Aronnax main icon
/// eligible for user palette recoloring.
pub fn is_recolorable_icon_stem(stem: &str) -> bool {
    embedded_icon_svg_template(stem).is_some()
}

/// Recolors `#00A896`, `#014D4E`, and `#2DD4BF` stops/fills in `svg_bytes` when `stem`
/// identifies a folder or Aronnax main icon and `color != AronnaxIconColor::Default`.
pub fn recolor_icon_svg_bytes<'a>(
    stem: &str,
    svg_bytes: &'a [u8],
    color: AronnaxIconColor,
) -> Cow<'a, [u8]> {
    if color == AronnaxIconColor::Default || !is_recolorable_icon_stem(stem) {
        return Cow::Borrowed(svg_bytes);
    }
    let Ok(raw) = std::str::from_utf8(svg_bytes) else {
        return Cow::Borrowed(svg_bytes);
    };
    let pal = color.palette();
    let recolored = raw
        .replace("#00A896", pal.light_hex)
        .replace("#00a896", pal.light_hex)
        .replace("#014D4E", pal.dark_hex)
        .replace("#014d4e", pal.dark_hex)
        .replace("#2DD4BF", pal.highlight_hex)
        .replace("#2dd4bf", pal.highlight_hex);
    Cow::Owned(recolored.into_bytes())
}

/// Resolves an `.svg` file from installed BesOS / hicolor icon directories (or embedded template)
/// and returns its bytes already recolored for `color`.
pub fn load_recolored_svg_bytes_for_stem(stem: &str, color: AronnaxIconColor) -> Option<Vec<u8>> {
    let norm = normalize_icon_stem(stem);
    let alias = match norm.as_str() {
        "icon-home" => Some("user-home"),
        "icon-desktop" => Some("user-desktop"),
        "icon-documents" => Some("folder-documents"),
        "icon-downloads" => Some("folder-download"),
        "icon-music" => Some("folder-music"),
        "icon-pictures" => Some("folder-pictures"),
        "icon-videos" => Some("folder-videos"),
        "icon-snapshots" => Some("folder-snapshots"),
        "icon-folder" => Some("folder"),
        "folder" | "inode-directory" => Some("icon-folder"),
        "aronnax" | "system-file-manager" | "io.github.jfguarracino.aronnax" => Some("icon-aronnax"),
        _ => None,
    };

    let mut search_dirs: Vec<String> = crate::paths::icon_search_dirs()
        .into_iter()
        .map(|d| d.to_string_lossy().into_owned())
        .collect();
    search_dirs.extend(
        [
            "/usr/share/icons/BesOS/scalable/places",
            "/usr/share/icons/BesOS/scalable/apps",
            "/usr/share/icons/hicolor/scalable/apps",
            "/usr/share/icons/hicolor/scalable/places",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons"),
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../themes/BesOS-icons/scalable/places"),
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../themes/BesOS-icons/scalable/apps"),
        ]
        .into_iter()
        .map(String::from),
    );

    for c_stem in std::iter::once(norm.as_str()).chain(alias) {
        for dir in &search_dirs {
            let p = Path::new(dir).join(format!("{}.svg", c_stem));
            if let Ok(bytes) = fs::read(&p) {
                return Some(recolor_icon_svg_bytes(stem, &bytes, color).into_owned());
            }
        }
    }

    embedded_icon_svg_template(stem)
        .map(|tpl| recolor_icon_svg_bytes(stem, tpl, color).into_owned())
}
