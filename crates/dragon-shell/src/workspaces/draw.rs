//! Shared Cairo drawing and text/icon helpers for workspace OSD, Overview, and Switcher HUDs.

use crate::config::BesThemeState;
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::{
    CairoApi, CairoTextExtents, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD,
    CAIRO_FONT_WEIGHT_NORMAL,
};
use std::f64::consts::PI;
use std::ffi::{c_void, CString};

pub(super) fn is_dark_theme(theme: &BesThemeState) -> bool {
    (theme.window_bg.r * 0.299 + theme.window_bg.g * 0.587 + theme.window_bg.b * 0.114) < 0.5
}

pub(super) unsafe fn rounded_rect(
    api: &CairoApi,
    cr: *mut c_void,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
) {
    let (Some(npath), Some(arc), Some(cpath)) = (api.new_sub_path, api.arc, api.close_path) else {
        return;
    };
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    if let Some(np) = api.new_path {
        np(cr);
    }
    npath(cr);
    arc(cr, x + w - r, y + r, r, -PI / 2.0, 0.0);
    arc(cr, x + w - r, y + h - r, r, 0.0, PI / 2.0);
    arc(cr, x + r, y + h - r, r, PI / 2.0, PI);
    arc(cr, x + r, y + r, r, PI, 3.0 * PI / 2.0);
    cpath(cr);
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_text_line(
    api: &CairoApi,
    cr: *mut c_void,
    text: &str,
    x: f64,
    y: f64,
    size: f64,
    bold: bool,
    r: f64,
    g: f64,
    b: f64,
    a: f64,
) {
    let (Some(sel), Some(fsize), Some(rgba), Some(mto), Some(show)) = (
        api.select_font_face,
        api.set_font_size,
        api.set_source_rgba,
        api.move_to,
        api.show_text,
    ) else {
        return;
    };
    let Ok(ctext) = CString::new(text) else {
        return;
    };
    sel(
        cr,
        c"Sans".as_ptr(),
        CAIRO_FONT_SLANT_NORMAL,
        if bold {
            CAIRO_FONT_WEIGHT_BOLD
        } else {
            CAIRO_FONT_WEIGHT_NORMAL
        },
    );
    fsize(cr, size);
    rgba(cr, r, g, b, a);
    mto(cr, x, y);
    show(cr, ctext.as_ptr());
}

pub(super) unsafe fn measure_text_w(
    api: &CairoApi,
    cr: *mut c_void,
    text: &str,
    size: f64,
    bold: bool,
) -> f64 {
    let (Some(sel), Some(fsize), Some(ext_fn)) =
        (api.select_font_face, api.set_font_size, api.text_extents)
    else {
        return text.len() as f64 * size * 0.55;
    };
    let Ok(ctext) = CString::new(text) else {
        return 0.0;
    };
    sel(
        cr,
        c"Sans".as_ptr(),
        CAIRO_FONT_SLANT_NORMAL,
        if bold {
            CAIRO_FONT_WEIGHT_BOLD
        } else {
            CAIRO_FONT_WEIGHT_NORMAL
        },
    );
    fsize(cr, size);
    let mut ext = CairoTextExtents::default();
    ext_fn(cr, ctext.as_ptr(), &mut ext);
    ext.x_advance
}

pub(super) unsafe fn draw_icon_png(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    stem: &str,
    x: f64,
    y: f64,
    sz: f64,
) {
    let primary = dragon_common::paths::resolve_icon_png(stem);
    let generic = dragon_common::paths::resolve_icon_png("icon-app-generic");
    let path = if wp_api.path_exists_cached(&primary) {
        primary
    } else if wp_api.path_exists_cached(&generic) {
        generic
    } else {
        return;
    };
    let _ = wp_api.draw_cached_png(api, cr, &path, x, y, sz);
}

pub(super) fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    if max_chars <= 1 {
        return "…".to_string();
    }
    let mut out: String = s.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}
