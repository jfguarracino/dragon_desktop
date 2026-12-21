//! Shared icon blitting, path resolution, and label truncation helpers for Cairo rendering.

use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::{CairoApi, CAIRO_STATUS_SUCCESS};
use dragon_common::icon_color::{is_recolorable_icon_stem, AronnaxIconColor};
use dragon_common::menu_catalog::MenuAppEntry;
use std::ffi::{c_void, CString};

pub(super) unsafe fn draw_png_cached(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    path: &str,
    x: f64,
    y: f64,
    target_sz: f64,
) {
    let _ = wp_api.draw_cached_png(api, cr, path, x, y, target_sz);
}

pub(super) unsafe fn draw_png_scaled(
    api: &CairoApi,
    cr: *mut c_void,
    path: &str,
    x: f64,
    y: f64,
    target_sz: f64,
) {
    let Ok(c_path) = CString::new(path) else {
        return;
    };
    let (Some(from_png), Some(status_fn), Some(s_destroy)) = (
        api.image_surface_create_from_png,
        api.surface_status,
        api.surface_destroy,
    ) else {
        return;
    };
    let img = from_png(c_path.as_ptr());
    if img.is_null() {
        return;
    }
    if status_fn(img) == CAIRO_STATUS_SUCCESS {
        if let (
            Some(gw),
            Some(gh),
            Some(save),
            Some(trans),
            Some(scale),
            Some(set_surf),
            Some(paint),
            Some(restore),
        ) = (
            api.image_surface_get_width,
            api.image_surface_get_height,
            api.save,
            api.translate,
            api.scale,
            api.set_source_surface,
            api.paint,
            api.restore,
        ) {
            let iw = gw(img);
            let ih = gh(img);
            if iw > 0 && ih > 0 {
                save(cr);
                trans(cr, x, y);
                if iw != target_sz as i32 || ih != target_sz as i32 {
                    scale(cr, target_sz / iw as f64, target_sz / ih as f64);
                }
                set_surf(cr, img, 0.0, 0.0);
                paint(cr);
                restore(cr);
            }
        }
    }
    s_destroy(img);
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_icon_with_color(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    stem: &str,
    fallback_png: &str,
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
    if !fallback_png.is_empty() && wp_api.path_exists_cached(fallback_png) {
        draw_png_cached(api, wp_api, cr, fallback_png, x, y, target_sz);
    }
}

pub(super) fn resolve_panel_icon_path(
    wp_api: &mut WallpaperImageApi,
    base: &str,
    icon_px: i32,
) -> String {
    if icon_px >= 75 {
        let p = dragon_common::paths::resolve_icon_png(&format!("{base}-80"));
        if wp_api.path_exists_cached(&p) {
            return p;
        }
    } else if icon_px >= 55 {
        let p = dragon_common::paths::resolve_icon_png(&format!("{base}-60"));
        if wp_api.path_exists_cached(&p) {
            return p;
        }
    }
    dragon_common::paths::resolve_icon_png(base)
}

pub(super) fn resolve_app_png_path(wp_api: &mut WallpaperImageApi, item: &MenuAppEntry) -> String {
    let exact = dragon_common::paths::resolve_icon_png(&item.icon_stem);
    if wp_api.path_exists_cached(&exact) {
        return exact;
    }
    if item.is_recent_file {
        dragon_common::paths::resolve_icon_png("icon-recent-file")
    } else {
        dragon_common::paths::resolve_icon_png("icon-app-generic")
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
