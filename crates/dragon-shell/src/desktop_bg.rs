//! Desktop wallpaper compositing, luminance sampling, and background surface commits.

mod items;

pub(crate) use items::{
    activate_desktop_item, ensure_desktop_kbd_focus, point_hits_trash_item, refresh_desktop_items,
    release_desktop_kbd_focus, reload_config_state, reload_pinned_apps_if_needed,
    remove_desktop_pos_and_clear_sel, trash_desktop_item,
};

use crate::config::BesBackgroundState;
use crate::render::draw_desktop_overlays;
use crate::state::{InternalCairoGuard, ShellHookState, BES_REAL_MARSHAL_FLAGS};
use crate::wallpaper::{
    compute_aspect_fill_rect, is_png_path, is_svg_path, wallpaper_cache_key, WallpaperImageApi,
};
use crate::wl_call::{
    acquire_double_shm, flush_wl_display, mf1, proxy_ver, surface_attach_damage_commit,
};
use dragon_common::cairo::{
    CairoApi, CAIRO_FORMAT_ARGB32, CAIRO_OPERATOR_OVER, CAIRO_OPERATOR_SOURCE,
    CAIRO_STATUS_SUCCESS,
};
use std::ffi::{c_void, CString};

pub(crate) unsafe fn sample_surface_luma(
    api: &CairoApi,
    surf: *mut c_void,
    fallback_luma: f64,
) -> f64 {
    if surf.is_null() {
        return fallback_luma;
    }
    let (Some(flush), Some(get_data), Some(get_stride), Some(gw), Some(gh)) = (
        api.surface_flush,
        api.image_surface_get_data,
        api.image_surface_get_stride,
        api.image_surface_get_width,
        api.image_surface_get_height,
    ) else {
        return fallback_luma;
    };
    flush(surf);
    let w = gw(surf);
    let h = gh(surf);
    let stride = get_stride(surf);
    let data = get_data(surf);
    if data.is_null() || w <= 0 || h <= 0 || stride < w * 4 {
        return fallback_luma;
    }
    let mut sum = 0.0;
    let mut n = 0usize;
    let step_y = (h / 16).max(8);
    let x_end = 120.min(w);
    let mut y = 40;
    while y < h {
        let mut x = 24;
        while x < x_end {
            let off = (y as usize) * (stride as usize) + (x as usize) * 4;
            let b = *data.add(off) as f64;
            let g = *data.add(off + 1) as f64;
            let r = *data.add(off + 2) as f64;
            sum += 0.299 * r + 0.587 * g + 0.114 * b;
            n += 1;
            x += 16;
        }
        y += step_y;
    }
    if n > 0 { sum / (n as f64) } else { fallback_luma }
}

pub(crate) unsafe fn draw_desktop_overlays_for_state(
    st: &mut ShellHookState,
    cr: *mut c_void,
    log_w: i32,
    log_h: i32,
    sc: i32,
) {
    let theme = st.ensure_theme().clone();
    let icon_color = st.icon_color;
    let bg_luma = st.bg_luma;
    let selected_id = st.selected_desktop_id.clone();
    let drag_ref = st.desktop_drag.as_ref();
    let self_drag_id = st.self_drag_item_id.as_deref();
    let ext_hover = st
        .ext_dnd_active
        .then_some((st.ext_dnd_hover_id.as_deref(), st.ext_dnd_hover_is_trash));
    st.dock_tray_rects = draw_desktop_overlays(
        &st.api,
        &mut st.wp_api,
        cr,
        log_w,
        log_h,
        sc,
        &theme,
        bg_luma,
        icon_color,
        &st.taskbar,
        st.status,
        &st.desktop_items,
        selected_id.as_deref(),
        drag_ref,
        self_drag_id,
        ext_hover,
    );
}

/// Renders `bg` (SVG, PNG, pixbuf, or solid color fallback) aspect-filled into an existing
/// ARGB32 Cairo image surface `dst` of size `(w, h)`.
pub(crate) unsafe fn render_wallpaper_into_image(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    bg: &BesBackgroundState,
    dst: *mut c_void,
    w: i32,
    h: i32,
) {
    let (Some(gw), Some(gh), Some(c_create), Some(c_destroy), Some(s_destroy), Some(set_op), Some(rgba), Some(paint)) = (
        api.image_surface_get_width,
        api.image_surface_get_height,
        api.create,
        api.destroy,
        api.surface_destroy,
        api.set_operator,
        api.set_source_rgba,
        api.paint,
    ) else {
        return;
    };
    let wp_path = &bg.wallpaper_path;

    if is_svg_path(wp_path) && wp_api.render_svg_to_surface(api, dst, w, h, bg.color, wp_path) {
        return;
    }

    let mut wp: *mut c_void = std::ptr::null_mut();
    if is_png_path(wp_path) {
        if let Ok(c_wp) = CString::new(wp_path.as_str()) {
            wp = api
                .image_surface_create_from_png
                .map(|f| f(c_wp.as_ptr()))
                .unwrap_or(std::ptr::null_mut());
        }
    }
    let is_valid = |s: *mut c_void| {
        !s.is_null()
            && api
                .surface_status
                .map(|f| f(s) == CAIRO_STATUS_SUCCESS)
                .unwrap_or(false)
    };
    let mut wp_ok = is_valid(wp);
    if !wp_ok {
        if !wp.is_null() {
            s_destroy(wp);
            wp = std::ptr::null_mut();
        }
        if !is_svg_path(wp_path) {
            wp = wp_api.load_pixbuf_surface(api, wp_path);
            wp_ok = is_valid(wp);
        }
    }

    if wp_ok {
        if let (Some(trans), Some(scale), Some(set_surf)) =
            (api.translate, api.scale, api.set_source_surface)
        {
            let sw = gw(wp);
            let sh = gh(wp);
            if sw > 0 && sh > 0 {
                let cr = c_create(dst);
                if !cr.is_null() {
                    set_op(cr, CAIRO_OPERATOR_SOURCE);
                    rgba(cr, bg.color.r, bg.color.g, bg.color.b, 1.0);
                    paint(cr);
                    set_op(cr, CAIRO_OPERATOR_OVER);
                    let (dx, dy, vw, _vh) = compute_aspect_fill_rect(sw as f64, sh as f64, w, h);
                    let sc = vw / sw as f64;
                    trans(cr, dx, dy);
                    scale(cr, sc, sc);
                    set_surf(cr, wp, 0.0, 0.0);
                    paint(cr);
                    c_destroy(cr);
                }
            }
            s_destroy(wp);
            return;
        }
    }
    if !wp.is_null() {
        s_destroy(wp);
    }

    let cr = c_create(dst);
    if !cr.is_null() {
        set_op(cr, CAIRO_OPERATOR_SOURCE);
        rgba(cr, bg.color.r, bg.color.g, bg.color.b, 1.0);
        paint(cr);
        c_destroy(cr);
    }
}

pub(crate) unsafe fn refresh_clean_bg_for_theme(st: &mut ShellHookState, w: i32, h: i32) {
    let theme = st.ensure_theme().clone();
    st.wp_api.set_active_accent(theme.accent_color, theme.is_dark);
    let bg = st.ensure_background().clone();
    let cache_key = format!(
        "{}|{}|{}|{:.3},{:.3},{:.3}",
        wallpaper_cache_key(&bg.wallpaper_path),
        theme.accent_color.as_str(),
        theme.is_dark as i32,
        bg.color.r,
        bg.color.g,
        bg.color.b
    );
    if !st.clean_bg_surface.is_null() && st.last_wallpaper_loaded == cache_key {
        if let (Some(gw), Some(gh)) = (
            st.api.image_surface_get_width,
            st.api.image_surface_get_height,
        ) {
            if gw(st.clean_bg_surface) == w && gh(st.clean_bg_surface) == h {
                return;
            }
        }
    }

    let (Some(gw), Some(gh), Some(cs_create), Some(s_destroy)) = (
        st.api.image_surface_get_width,
        st.api.image_surface_get_height,
        st.api.image_surface_create,
        st.api.surface_destroy,
    ) else {
        return;
    };

    if st.clean_bg_surface.is_null()
        || gw(st.clean_bg_surface) != w
        || gh(st.clean_bg_surface) != h
    {
        if !st.clean_bg_surface.is_null() {
            s_destroy(st.clean_bg_surface);
        }
        st.clean_bg_surface = cs_create(CAIRO_FORMAT_ARGB32, w, h);
    }
    if st.clean_bg_surface.is_null() {
        return;
    }

    let _cairo_guard = InternalCairoGuard::enter();
    render_wallpaper_into_image(&st.api, &mut st.wp_api, &bg, st.clean_bg_surface, w, h);
    st.bg_luma = sample_surface_luma(&st.api, st.clean_bg_surface, bg.color.luma());
    st.wp_api
        .refresh_blurred_backdrop(&st.api, st.clean_bg_surface, st.desktop_w, st.desktop_h);
    st.last_wallpaper_loaded = cache_key;
    st.ws_ov.thumb_bg_key.clear();
}

/// Deterministic fingerprint of every visual input affecting the primary desktop background
/// surface. Compared against `st.last_committed_bg_key` so no caller of `reload_config_state`
/// can ever swallow a pending theme/accent/wallpaper background repaint.
pub(crate) fn desired_bg_commit_key(st: &mut ShellHookState) -> String {
    let theme = st.ensure_theme().clone();
    let bg = st.ensure_background().clone();
    format!(
        "{}|{}x{}@{}|{}|{}|{}|{:.3},{:.3},{:.3}|{}",
        wallpaper_cache_key(&bg.wallpaper_path),
        st.desktop_w,
        st.desktop_h,
        st.bg_scale,
        theme.accent_color.as_str(),
        theme.is_dark as i32,
        theme.is_glass as i32,
        bg.color.r,
        bg.color.g,
        bg.color.b,
        st.icon_color.as_str(),
    )
}

/// Deterministic fingerprint of the active theme/accent/taskbar chrome state, ensuring panel,
/// Start Menu, Quick Settings, Spotlight, and Overview never miss a live theme/accent update.
pub(crate) fn desired_theme_commit_key(st: &mut ShellHookState) -> String {
    let theme = st.ensure_theme().clone();
    format!(
        "{}|{}|{}|{}|{:.3},{:.3},{:.3}|{:.3},{:.3},{:.3}|{}|{}|{}|{}|{}",
        theme.id,
        theme.accent_color.as_str(),
        theme.is_dark as i32,
        theme.is_glass as i32,
        theme.taskbar_bg.r,
        theme.taskbar_bg.g,
        theme.taskbar_bg.b,
        theme.accent.r,
        theme.accent.g,
        theme.accent.b,
        st.icon_color.as_str(),
        st.taskbar.mode,
        st.taskbar.position,
        st.taskbar.size_px,
        st.taskbar.auto_hide as i32,
    )
}

/// Derives logical desktop dimensions and integer HiDPI buffer scale from a Cairo background
/// surface's pixel dimensions and current transformation matrix `(xx, yx)`.
pub fn resolve_bg_logical_and_scale(
    pix_w: i32,
    pix_h: i32,
    ctm_xx: f64,
    ctm_yx: f64,
) -> (i32, i32, i32) {
    let mag = ctm_xx.hypot(ctm_yx);
    let raw_scale = if mag.is_finite() && mag >= 1.5 {
        (mag.round() as i32).clamp(1, 4)
    } else {
        1
    };
    if raw_scale > 1 && pix_w % raw_scale == 0 && pix_h % raw_scale == 0 {
        let lw = pix_w / raw_scale;
        let lh = pix_h / raw_scale;
        if lw >= 320 && lh >= 200 {
            return (lw, lh, raw_scale);
        }
    }
    (pix_w, pix_h, 1)
}

pub(crate) unsafe fn render_and_commit_bg(st: &mut ShellHookState) {
    if st.bg_surface.is_null() || BES_REAL_MARSHAL_FLAGS.is_null() {
        return;
    }
    let sver = proxy_ver(st, st.bg_surface);
    let log_w = st.desktop_w.max(320);
    let log_h = st.desktop_h.max(200);
    let sc = if sver >= 3 { st.bg_scale.clamp(1, 4) } else { 1 };
    let pix_w = log_w * sc;
    let pix_h = log_h * sc;
    refresh_clean_bg_for_theme(st, pix_w, pix_h);
    if st.clean_bg_surface.is_null() {
        return;
    }

    let Some((buf_proxy, map, stride)) =
        acquire_double_shm(&st.wl, st.bes_shm, &mut st.bg_shm, &mut st.bg_buf_idx, pix_w, pix_h)
    else {
        return;
    };

    if let (
        Some(cs_data),
        Some(c_create),
        Some(set_op),
        Some(set_surf),
        Some(paint),
        Some(flush),
        Some(c_destroy),
        Some(s_destroy),
    ) = (
        st.api.image_surface_create_for_data,
        st.api.create,
        st.api.set_operator,
        st.api.set_source_surface,
        st.api.paint,
        st.api.surface_flush,
        st.api.destroy,
        st.api.surface_destroy,
    ) {
        let cs = cs_data(map, CAIRO_FORMAT_ARGB32, pix_w, pix_h, stride);
        if !cs.is_null() {
            let cr = c_create(cs);
            if !cr.is_null() {
                set_op(cr, CAIRO_OPERATOR_SOURCE);
                set_surf(cr, st.clean_bg_surface, 0.0, 0.0);
                paint(cr);
                set_op(cr, CAIRO_OPERATOR_OVER);
                let is_dragging = st
                    .desktop_drag
                    .as_ref()
                    .map(|d| d.dragging)
                    .unwrap_or(false)
                    || st.self_drag_item_id.is_some();
                if !is_dragging {
                    refresh_desktop_items(st);
                }
                let _cairo_guard = InternalCairoGuard::enter();
                draw_desktop_overlays_for_state(st, cr, log_w, log_h, sc);
                flush(cs);
                c_destroy(cr);
            }
            s_destroy(cs);
        }
    }

    if sver >= 3 {
        mf1(st.bg_surface, 8 /* set_buffer_scale */, std::ptr::null(), sver, 0, sc);
    }
    surface_attach_damage_commit(st, st.bg_surface, buf_proxy, log_w, log_h);
    flush_wl_display(st);
    st.last_committed_bg_key = desired_bg_commit_key(st);
}
