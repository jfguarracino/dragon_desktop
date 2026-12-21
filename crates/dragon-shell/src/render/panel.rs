//! Dragon Floating Bar, Classic Taskbar & Dock Cairo rendering (chrome, workspace pills, slots, tray).

use super::common::{draw_icon_with_color, resolve_panel_icon_path};
use super::panel_windows::draw_panel_window_strip;
use super::panel_workspaces::{draw_workspace_pills, WorkspacePillRect};
use super::tray_cluster::{draw_tray_cluster, measure_tray_width};
use super::tray_glyphs::{
    draw_battery_glyph, draw_bluetooth_glyph, draw_network_glyph, draw_volume_glyph,
};
use crate::config::{
    get_panel_slot_rect_full, BesTaskbarState, BesThemeState, PanelDimensions, TrayHitRects,
    BES_MODE_DOCK, BES_MODE_FLOATING, BES_POS_BOTTOM, BES_POS_LEFT, BES_POS_TOP,
};
use crate::status::LiveStatus;
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::{
    CairoApi, CairoTextExtents, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD,
    CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER,
};
use dragon_common::desktop_actions::PinnedAppEntry;
use dragon_common::icon_color::AronnaxIconColor;
use dragon_common::window_layout::{TaskbarWindowEntry, WorkspaceStateSnapshot};
use std::ffi::{c_void, CString};

/// Hit-test rectangle for a single running taskbar window button `(dsurf, x0, y0, x1, y1)`.
pub type PanelWindowRect = (usize, f64, f64, f64, f64);

/// Combined hit-test geometry returned by [`render_panel_buffer`].
#[derive(Clone, Debug, Default)]
pub struct PanelRenderLayout {
    pub tray: TrayHitRects,
    pub windows: Vec<PanelWindowRect>,
    pub ws_pills: Vec<WorkspacePillRect>,
    pub ws_strip: Option<(f64, f64, f64, f64)>,
}

/// Draws detached Floating Bar chrome with soft shadow, rounded pill body, 1px top specular
/// highlight, and crisp hairline border.
unsafe fn draw_floating_bar_chrome(
    api: &CairoApi,
    cr: *mut c_void,
    dim: PanelDimensions,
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
    let panel_alpha = if theme.is_glass {
        (taskbar.opacity * 0.72).clamp(0.60, 0.78)
    } else {
        taskbar.opacity
    };

    let (Some(rgba), Some(fill), Some(fill_p), Some(lw), Some(stroke)) = (
        api.set_source_rgba,
        api.fill,
        api.fill_preserve,
        api.set_line_width,
        api.stroke,
    ) else {
        return;
    };

    // Soft layered drop shadow within the 8px outer floating margin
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

    // Floating bar body + outer border
    rgba(cr, theme.taskbar_bg.r, theme.taskbar_bg.g, theme.taskbar_bg.b, panel_alpha);
    api.rounded_rect_path(
        cr,
        dim.px as f64 + 0.5,
        dim.py as f64 + 0.5,
        dim.dw as f64 - 1.0,
        dim.dh as f64 - 1.0,
        rad,
    );
    fill_p(cr);

    if theme.is_glass {
        let rim_a = if is_light { 0.68 } else { 0.22 };
        rgba(cr, 1.0, 1.0, 1.0, rim_a);
    } else {
        rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.90);
    }
    lw(cr, 1.0);
    stroke(cr);

    // Subtle 1px top specular inner rim clipped inside the rounded silhouette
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
        let spec_a = if theme.is_glass {
            if is_light { 0.72 } else { 0.22 }
        } else if is_light {
            0.60
        } else {
            0.12
        };
        rgba(cr, 1.0, 1.0, 1.0, spec_a);
        lw(cr, 1.0);
        mto(cr, dim.px as f64 + 1.0, dim.py as f64 + 1.5);
        lto(cr, dim.px as f64 + dim.dw as f64 - 1.0, dim.py as f64 + 1.5);
        stroke(cr);
        restore(cr);
    }
}

/// Renders the Dragon floating bar, classic taskbar, or dock surface into a shared-memory buffer.
///
/// # Safety
/// `map` must point to a writable ARGB32 buffer of at least `stride * dim.ph * buf_scale` bytes.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_panel_buffer(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    map: *mut u8,
    stride: i32,
    dim: PanelDimensions,
    buf_scale: i32,
    desktop_w: i32,
    desktop_h: i32,
    theme: &BesThemeState,
    icon_color: AronnaxIconColor,
    taskbar: &BesTaskbarState,
    docked: bool,
    status: LiveStatus,
    hover_slot: i32,
    pointer_on_panel: bool,
    menu_open: bool,
    pinned_apps: &[PinnedAppEntry],
    windows: &[TaskbarWindowEntry],
    hover_window_dsurf: usize,
    ws_state: &WorkspaceStateSnapshot,
    hover_ws_pill: Option<usize>,
) -> PanelRenderLayout {
    let mut layout = PanelRenderLayout::default();
    let (Some(cs_data), Some(c_create), Some(c_destroy), Some(s_destroy), Some(flush)) = (
        api.image_surface_create_for_data,
        api.create,
        api.destroy,
        api.surface_destroy,
        api.surface_flush,
    ) else {
        return layout;
    };
    let sc = buf_scale.clamp(1, 4);
    let cs = cs_data(map, 0 /* ARGB32 */, dim.pw * sc, dim.ph * sc, stride);
    if cs.is_null() {
        return layout;
    }
    let cr = c_create(cs);
    if cr.is_null() {
        s_destroy(cs);
        return layout;
    }

    if let (Some(set_op), Some(paint)) = (api.set_operator, api.paint) {
        set_op(cr, CAIRO_OPERATOR_CLEAR);
        paint(cr);
        set_op(cr, CAIRO_OPERATOR_OVER);
    }
    if sc > 1 {
        if let Some(scale_fn) = api.scale {
            scale_fn(cr, sc as f64, sc as f64);
        }
    }

    let s = taskbar.scale;
    let fg = theme.taskbar_bg.contrasting_fg();
    let horiz = taskbar.position == BES_POS_BOTTOM || taskbar.position == BES_POS_TOP;

    if taskbar.auto_hide && !pointer_on_panel && !menu_open {
        if let (Some(rgba), Some(paint)) = (api.set_source_rgba, api.paint) {
            rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.75);
            paint(cr);
        }
        flush(cs);
        c_destroy(cr);
        s_destroy(cs);
        return layout;
    }

    let win_count = windows.len();
    let num_ws = ws_state.num_workspaces.clamp(1, 8);

    if taskbar.mode == BES_MODE_DOCK {
        let base_r = if taskbar.corner_radius > 0 {
            taskbar.corner_radius as f64
        } else {
            18.0
        };
        let rad = (if horiz { dim.dh } else { dim.dw } as f64 * 0.45).min(base_r * s);
        if let (Some(rgba), Some(fill_p), Some(lw), Some(stroke), Some(mto), Some(lto)) = (
            api.set_source_rgba,
            api.fill_preserve,
            api.set_line_width,
            api.stroke,
            api.move_to,
            api.line_to,
        ) {
            let panel_alpha = if theme.is_glass {
                (taskbar.opacity * 0.68).clamp(0.55, 0.72)
            } else {
                taskbar.opacity
            };
            rgba(cr, theme.taskbar_bg.r, theme.taskbar_bg.g, theme.taskbar_bg.b, panel_alpha);
            api.rounded_rect_path(
                cr,
                dim.px as f64 + 0.5,
                dim.py as f64 + 0.5,
                dim.dw as f64 - 1.0,
                dim.dh as f64 - 1.0,
                rad,
            );
            fill_p(cr);
            if theme.is_glass {
                let rim_a = if theme.taskbar_bg.luma() > 140.0 { 0.62 } else { 0.24 };
                rgba(cr, 1.0, 1.0, 1.0, rim_a);
            } else {
                rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.92);
            }
            lw(cr, (1.4 * s).max(1.2));
            stroke(cr);

            let (sx0, sy0, sw0, sh0) = get_panel_slot_rect_full(
                taskbar, desktop_w, desktop_h, pointer_on_panel, menu_open, pinned_apps.len(),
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
    } else if taskbar.mode == BES_MODE_FLOATING && !docked {
        draw_floating_bar_chrome(api, cr, dim, theme, taskbar, horiz);
    } else if let (Some(rgba), Some(rect), Some(fill), Some(lw), Some(stroke), Some(mto), Some(lto)) =
        (
            api.set_source_rgba,
            api.rectangle,
            api.fill,
            api.set_line_width,
            api.stroke,
            api.move_to,
            api.line_to,
        )
    {
        let panel_alpha = if theme.is_glass {
            (taskbar.opacity * 0.72).clamp(0.60, 0.78)
        } else {
            taskbar.opacity
        };
        rgba(cr, theme.taskbar_bg.r, theme.taskbar_bg.g, theme.taskbar_bg.b, panel_alpha);
        rect(cr, 0.0, 0.0, dim.pw as f64, dim.ph as f64);
        fill(cr);

        if theme.is_glass {
            let sheen_a = if theme.taskbar_bg.luma() > 140.0 { 0.22 } else { 0.07 };
            rgba(cr, 1.0, 1.0, 1.0, sheen_a);
            if horiz {
                rect(cr, 0.0, 0.0, dim.pw as f64, (dim.ph as f64 * 0.48).max(2.0));
            } else {
                rect(cr, 0.0, 0.0, (dim.pw as f64 * 0.48).max(2.0), dim.ph as f64);
            }
            fill(cr);
            let rim_a = if theme.taskbar_bg.luma() > 140.0 { 0.64 } else { 0.24 };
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

    let logo_base = if theme.taskbar_bg.luma() > 140.0 {
        "besos-logo-light"
    } else {
        "besos-logo-dark"
    };
    let pinned_count = pinned_apps.len().min(15);
    let total_fixed = 1 + pinned_count;

    let mut start_slot_rect = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut last_pinned_rect = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for i in 0..total_fixed {
        let base = if i == 0 {
            logo_base
        } else {
            pinned_apps[i - 1].icon_stem.as_str()
        };
        let (rx, ry, rw, rh) = get_panel_slot_rect_full(
            taskbar, desktop_w, desktop_h, pointer_on_panel, menu_open, pinned_count, win_count,
            docked, num_ws, i,
        );
        if i == 0 {
            start_slot_rect = (rx, ry, rw, rh);
        }
        last_pinned_rect = (rx, ry, rw, rh);
        if hover_slot == i as i32 || (i == 0 && menu_open) {
            if let (Some(rgba), Some(fill)) = (api.set_source_rgba, api.fill) {
                if i == 0 && menu_open {
                    rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.18);
                } else {
                    rgba(cr, fg.r, fg.g, fg.b, 0.10);
                }
                api.rounded_rect_path(cr, rx, ry, rw, rh, 9.0 * s);
                fill(cr);
            }
        }
        let icon_path = resolve_panel_icon_path(wp_api, base, taskbar.icon_px);
        let final_path = if wp_api.path_exists_cached(&icon_path) {
            icon_path
        } else {
            dragon_common::paths::resolve_icon_png("icon-app-generic")
        };
        let ix = rx + (rw - taskbar.icon_px as f64) * 0.5;
        let iy = ry + (rh - taskbar.icon_px as f64) * 0.5;
        draw_icon_with_color(
            api, wp_api, cr, base, &final_path, icon_color, ix, iy, taskbar.icon_px as f64,
        );
    }

    if taskbar.is_bar_mode() {
        let ws_layout = draw_workspace_pills(
            api, cr, dim, theme, fg, taskbar, horiz, start_slot_rect, ws_state, hover_ws_pill,
        );
        if pinned_count == 0 {
            if let Some((sx0, sy0, sx1, sy1)) = ws_layout.strip {
                last_pinned_rect = (sx0, sy0, sx1 - sx0, sy1 - sy0);
            }
        }
        layout.ws_pills = ws_layout.pills;
        layout.ws_strip = ws_layout.strip;
    }

    let bar_right = (dim.px + dim.dw) as f64;
    let bar_bottom = (dim.py + dim.dh) as f64;
    let mut tray_left_bound = bar_right - 14.0 * s;
    let mut tray_top_bound = bar_bottom - 14.0 * s;

    if taskbar.is_bar_mode() {
        let (net_txt, pwr_txt, time_txt) = status.format_tray_strings();
        let vol_txt = status.format_volume_label();
        if horiz {
            let tray_w = measure_tray_width(
                api, cr, s, status.bt_on, &vol_txt, &net_txt, &pwr_txt, &time_txt,
            );
            let tray_x = bar_right - tray_w - 14.0 * s;
            tray_left_bound = tray_x - 10.0 * s;
            layout.tray = draw_tray_cluster(
                api,
                cr,
                tray_x,
                dim.py as f64 + dim.dh as f64 * 0.5,
                s,
                fg,
                theme.accent,
                theme.border,
                status,
                &vol_txt,
                &net_txt,
                &pwr_txt,
                &time_txt,
            );
        } else {
            let cx = dim.px as f64 + dim.dw as f64 * 0.5;
            let bottom_y = bar_bottom - 14.0 * s;
            let fsz = 10.0 * s;
            if let (Some(sel_font), Some(font_sz), Some(ext_fn), Some(rgba), Some(mto), Some(show)) = (
                api.select_font_face,
                api.set_font_size,
                api.text_extents,
                api.set_source_rgba,
                api.move_to,
                api.show_text,
            ) {
                sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
                font_sz(cr, fsz);
                let hhmm = LiveStatus::format_short_hhmm();
                if let Ok(c_hm) = CString::new(hhmm) {
                    let mut ext = CairoTextExtents::default();
                    ext_fn(cr, c_hm.as_ptr(), &mut ext);
                    rgba(cr, fg.r, fg.g, fg.b, 0.96);
                    mto(cr, cx - ext.width * 0.5, bottom_y);
                    show(cr, c_hm.as_ptr());
                }
            }
            draw_battery_glyph(api, cr, cx, bottom_y - 24.0 * s, 14.0 * s, fg, theme.accent, status.pwr_state, status.bat_pct);
            let net_cy = bottom_y - 46.0 * s;
            draw_network_glyph(api, cr, cx, net_cy, 14.0 * s, fg, theme.accent, status.net_kind, status.net_signal);
            layout.tray.net = Some((dim.px as f64, net_cy - 10.0 * s, bar_right, net_cy + 10.0 * s));
            let vol_cy = bottom_y - 68.0 * s;
            draw_volume_glyph(api, cr, cx, vol_cy, 14.0 * s, fg, theme.accent, status.vol_pct, status.vol_muted);
            layout.tray.vol = Some((dim.px as f64, vol_cy - 10.0 * s, bar_right, vol_cy + 10.0 * s));
            tray_top_bound = vol_cy - 18.0 * s;
            if status.bt_on {
                let bt_cy = bottom_y - 90.0 * s;
                draw_bluetooth_glyph(api, cr, cx, bt_cy, 14.0 * s, fg, theme.accent, status.bt_connected);
                layout.tray.bt = Some((dim.px as f64, bt_cy - 10.0 * s, bar_right, bt_cy + 10.0 * s));
                tray_top_bound = bt_cy - 18.0 * s;
            }
        }
    }

    if !windows.is_empty() {
        draw_panel_window_strip(
            api,
            wp_api,
            cr,
            dim,
            theme,
            fg,
            icon_color,
            taskbar,
            horiz,
            last_pinned_rect,
            tray_left_bound,
            tray_top_bound,
            windows,
            hover_window_dsurf,
            &mut layout.windows,
        );
    }

    flush(cs);
    c_destroy(cr);
    s_destroy(cs);
    layout
}
