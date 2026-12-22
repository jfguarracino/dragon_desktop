//! Shared icon blitting, path resolution, and label truncation helpers for Cairo rendering.

use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::CairoApi;
use dragon_common::icon_color::{is_recolorable_icon_stem, AronnaxIconColor};
use dragon_common::menu_catalog::MenuAppEntry;
use std::ffi::c_void;

pub(super) unsafe fn draw_icon_cached(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    path: &str,
    x: f64,
    y: f64,
    target_sz: f64,
) {
    let _ = wp_api.draw_cached_icon(api, cr, path, x, y, target_sz);
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_icon_with_color(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    stem: &str,
    icon_path: &str,
    icon_color: AronnaxIconColor,
    x: f64,
    y: f64,
    target_sz: f64,
) {
    if is_recolorable_icon_stem(stem)
        && wp_api.draw_cached_recolored_svg(api, cr, stem, icon_color, x, y, target_sz)
    {
        return;
    }
    if !icon_path.is_empty() && wp_api.path_exists_cached(icon_path) {
        draw_icon_cached(api, wp_api, cr, icon_path, x, y, target_sz);
    }
}

pub(super) fn resolve_panel_icon_path(wp_api: &mut WallpaperImageApi, base: &str) -> String {
    let exact = dragon_common::paths::resolve_icon_best(base);
    if wp_api.path_exists_cached(&exact) {
        exact
    } else {
        dragon_common::paths::resolve_icon_best("icon-app-generic")
    }
}

pub(super) fn resolve_app_icon_path(wp_api: &mut WallpaperImageApi, item: &MenuAppEntry) -> String {
    let exact = dragon_common::paths::resolve_icon_best(&item.icon_stem);
    if wp_api.path_exists_cached(&exact) {
        return exact;
    }
    if item.is_recent_file {
        dragon_common::paths::resolve_icon_best("icon-recent-file")
    } else {
        dragon_common::paths::resolve_icon_best("icon-app-generic")
    }
}

pub(super) fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in text.chars().enumerate() {
        if idx + 1 >= max_chars && text.chars().count() > max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}
