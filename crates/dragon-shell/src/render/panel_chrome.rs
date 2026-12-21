//! Panel chrome rendering for Dragon Floating Bar, Dock, and Classic Taskbar, including
//! zero-GPU pre-blurred frosted glass backdrops when `theme.is_glass == true`.

use crate::config::{
    get_panel_slot_rect_full, BesTaskbarState, BesThemeState, PanelDimensions, BES_MODE_DOCK,
    BES_MODE_FLOATING, BES_POS_BOTTOM, BES_POS_LEFT, BES_POS_TOP,
};
use crate::wallpaper::{paint_frosted_backdrop, WallpaperImageApi};
use dragon_common::cairo::CairoApi;
use std::ffi::c_void;

/// Returns the panel surface's logical screen origin `(sx, sy)` on the desktop.
#[inline]
pub(super) fn panel_origin_for_pos(
    position: i32,
    dim: PanelDimensions,
    desktop_w: i32,
    desktop_h: i32,
) -> (f64, f64) {
    match position {
        BES_POS_BOTTOM => (0.0, (desktop_h - dim.ph).max(0) as f64),
        BES_POS_TOP | BES_POS_LEFT => (0.0, 0.0),
        _ => ((desktop_w - dim.pw).max(0) as f64, 0.0),
    }
}

/// Draws detached Floating Bar chrome with soft shadow, optional pre-blurred frosted glass
/// backdrop, `1px` top specular highlight, and crisp hairline border.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_floating_bar_chrome(
    api: &CairoApi,
    wp_api: &WallpaperImageApi,
    cr: *mut c_void,
    dim: PanelDimensions,
    desktop_w: i32,
    desktop_h: i32,
    theme: &BesThemeState,
    taskbar: &BesTaskbarState,
    horiz: bool,
) {
    let s = taskbar.scale;
    let bar_thick = if horiz { dim.dh } else { dim.dw } as f64;
    let base_r = if taskbar.corner_radius > 0 {
        taskbar.corner_radius as f64
    } else {
        14.0
    };
    let rad = (base_r * s).min(bar_thick * 0.45);
    let is_light = theme.taskbar_bg.luma() > 140.0;

    let (Some(rgba), Some(fill), Some(fill_p), Some(lw), Some(stroke)) = (
        api.set_source_rgba,
        api.fill,
        api.fill_preserve,
        api.set_line_width,
        api.stroke,
    ) else {
        return;
    };

    // Soft layered drop shadow within the 8px outer floating margin.
    let base_shadow_a = if is_light { 0.06 } else { 0.15 };
    for step in (1..=3).rev() {
        let spread = step as f64 * 1.4 * s;
        let dy = step as f64 * 1.35 * s;
        rgba(cr, 0.0, 0.0, 0.0, base_shadow_a / (step as f64));
        api.rounded_rect_path(
            cr,
            dim.px as f64 - spread * 0.4,
            dim.py as f64 + dy,
            dim.dw as f64 + spread * 0.8,
            dim.dh as f64,
            rad + spread * 0.35,
        );
        fill(cr);
    }

    let (ox, oy) = panel_origin_for_pos(taskbar.position, dim, desktop_w, desktop_h);
    if theme.is_glass {
        let tint_a = (taskbar.opacity * 0.68).clamp(0.56, 0.74);
        let rim_a = if is_light { 0.68 } else { 0.24 };
        let spec_a = if is_light { 0.76 } else { 0.24 };
        paint_frosted_backdrop(
            api,
            wp_api,
            cr,
            dim.px as f64 + 0.5,
            dim.py as f64 + 0.5,
            dim.dw as f64 - 1.0,
            dim.dh as f64 - 1.0,
            rad,
            ox + dim.px as f64 + 0.5,
            oy + dim.py as f64 + 0.5,
            theme.taskbar_bg,
            tint_a,
            (1.0, 1.0, 1.0, rim_a),
            spec_a,
        );
        return;
    }

    // Solid Floating Bar body + outer hairline border.
    rgba(cr, theme.taskbar_bg.r, theme.taskbar_bg.g, theme.taskbar_bg.b, taskbar.opacity);
    api.rounded_rect_path(
        cr,
        dim.px as f64 + 0.5,
        dim.py as f64 + 0.5,
        dim.dw as f64 - 1.0,
        dim.dh as f64 - 1.0,
        rad,
    );
    fill_p(cr);

    rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.90);
    lw(cr, 1.0);
    stroke(cr);

    if let (Some(save), Some(clip), Some(mto), Some(lto), Some(restore)) =
        (api.save, api.clip, api.move_to, api.line_to, api.restore)
    {
        save(cr);
        api.rounded_rect_path(
            cr,
            dim.px as f64 + 1.0,
            dim.py as f64 + 1.0,
            dim.dw as f64 - 2.0,
            dim.dh as f64 - 2.0,
            (rad - 1.0).max(0.0),
        );
        clip(cr);
        rgba(cr, 1.0, 1.0, 1.0, if is_light { 0.60 } else { 0.12 });
        lw(cr, 1.0);
        mto(cr, dim.px as f64 + 1.0, dim.py as f64 + 1.5);
        lto(cr, dim.px as f64 + dim.dw as f64 - 1.0, dim.py as f64 + 1.5);
        stroke(cr);
        restore(cr);
    }
}

/// Draws background chrome for Dock, detached Floating Bar, or edge-to-edge Taskbar / auto-docked Bar.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_panel_background_chrome(
    api: &CairoApi,
    wp_api: &WallpaperImageApi,
    cr: *mut c_void,
    dim: PanelDimensions,
    desktop_w: i32,
    desktop_h: i32,
    theme: &BesThemeState,
    taskbar: &BesTaskbarState,
    docked: bool,
    horiz: bool,
    pointer_on_panel: bool,
    menu_open: bool,
    pinned_count: usize,
    win_count: usize,
    num_ws: usize,
) {
    let s = taskbar.scale;
    let is_light = theme.taskbar_bg.luma() > 140.0;
    let (ox, oy) = panel_origin_for_pos(taskbar.position, dim, desktop_w, desktop_h);

    if taskbar.mode == BES_MODE_DOCK {
        let base_r = if taskbar.corner_radius > 0 {
            taskbar.corner_radius as f64
        } else {
            18.0
        };
        let rad = (if horiz { dim.dh } else { dim.dw } as f64 * 0.45).min(base_r * s);
        if theme.is_glass {
            let tint_a = (taskbar.opacity * 0.66).clamp(0.54, 0.72);
            let rim_a = if is_light { 0.64 } else { 0.24 };
            paint_frosted_backdrop(
                api,
                wp_api,
                cr,
                dim.px as f64 + 0.5,
                dim.py as f64 + 0.5,
                dim.dw as f64 - 1.0,
                dim.dh as f64 - 1.0,
                rad,
                ox + dim.px as f64 + 0.5,
                oy + dim.py as f64 + 0.5,
                theme.taskbar_bg,
                tint_a,
                (1.0, 1.0, 1.0, rim_a),
                if is_light { 0.70 } else { 0.22 },
            );
        } else if let (Some(rgba), Some(fill_p), Some(lw), Some(stroke)) =
            (api.set_source_rgba, api.fill_preserve, api.set_line_width, api.stroke)
        {
            rgba(cr, theme.taskbar_bg.r, theme.taskbar_bg.g, theme.taskbar_bg.b, taskbar.opacity);
            api.rounded_rect_path(
                cr,
                dim.px as f64 + 0.5,
                dim.py as f64 + 0.5,
                dim.dw as f64 - 1.0,
                dim.dh as f64 - 1.0,
                rad,
            );
            fill_p(cr);
            rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.92);
            lw(cr, (1.4 * s).max(1.2));
            stroke(cr);
        }

        if let (Some(rgba), Some(lw), Some(mto), Some(lto), Some(stroke)) = (
            api.set_source_rgba,
            api.set_line_width,
            api.move_to,
            api.line_to,
            api.stroke,
        ) {
            let (sx0, sy0, sw0, sh0) = get_panel_slot_rect_full(
                taskbar, desktop_w, desktop_h, pointer_on_panel, menu_open, pinned_count,
                win_count, docked, num_ws, 0,
            );
            rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.85);
            lw(cr, s.max(1.0));
            if horiz {
                let lx = sx0 + sw0 + 6.0 * s;
                mto(cr, lx, dim.py as f64 + 10.0 * s);
                lto(cr, lx, dim.py as f64 + dim.dh as f64 - 10.0 * s);
            } else {
                let ly = sy0 + sh0 + 6.0 * s;
                mto(cr, dim.px as f64 + 10.0 * s, ly);
                lto(cr, dim.px as f64 + dim.dw as f64 - 10.0 * s, ly);
            }
            stroke(cr);
        }
        return;
    }

    if taskbar.mode == BES_MODE_FLOATING && !docked {
        draw_floating_bar_chrome(api, wp_api, cr, dim, desktop_w, desktop_h, theme, taskbar, horiz);
        return;
    }

    // Classic Taskbar or Auto-Docked edge-to-edge Bar.
    if theme.is_glass {
        let tint_a = (taskbar.opacity * 0.70).clamp(0.58, 0.76);
        paint_frosted_backdrop(
            api,
            wp_api,
            cr,
            0.0,
            0.0,
            dim.pw as f64,
            dim.ph as f64,
            0.0,
            ox,
            oy,
            theme.taskbar_bg,
            tint_a,
            (0.0, 0.0, 0.0, 0.0),
            0.0,
        );
    } else if let (Some(rgba), Some(rect), Some(fill)) =
        (api.set_source_rgba, api.rectangle, api.fill)
    {
        rgba(cr, theme.taskbar_bg.r, theme.taskbar_bg.g, theme.taskbar_bg.b, taskbar.opacity);
        rect(cr, 0.0, 0.0, dim.pw as f64, dim.ph as f64);
        fill(cr);
    }

    if let (Some(rgba), Some(lw), Some(stroke), Some(mto), Some(lto)) = (
        api.set_source_rgba,
        api.set_line_width,
        api.stroke,
        api.move_to,
        api.line_to,
    ) {
        if theme.is_glass {
            let rim_a = if is_light { 0.64 } else { 0.24 };
            rgba(cr, 1.0, 1.0, 1.0, rim_a);
        } else {
            rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.90);
        }
        lw(cr, 1.0);
        match taskbar.position {
            BES_POS_BOTTOM => {
                mto(cr, 0.0, 0.5);
                lto(cr, dim.pw as f64, 0.5);
            }
            BES_POS_TOP => {
                mto(cr, 0.0, dim.ph as f64 - 0.5);
                lto(cr, dim.pw as f64, dim.ph as f64 - 0.5);
            }
            BES_POS_LEFT => {
                mto(cr, dim.pw as f64 - 0.5, 0.0);
                lto(cr, dim.pw as f64 - 0.5, dim.ph as f64);
            }
            _ => {
                mto(cr, 0.5, 0.0);
                lto(cr, 0.5, dim.ph as f64);
            }
        }
        stroke(cr);
    }
}
