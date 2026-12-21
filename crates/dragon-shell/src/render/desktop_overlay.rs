//! Clean wallpaper physical-pixel blitter and desktop overlay compositor (icons + dock tray).

use super::desktop_tiles::{
    desktop_selection_accent, draw_desktop_item_tile, draw_soft_icon_glow,
};
use super::tray_cluster::{draw_tray_cluster, measure_tray_width};
use crate::config::{
    get_desktop_reserved_margins, BesTaskbarState, BesThemeState, TrayHitRects, BES_MODE_DOCK,
};
use crate::desktop_drag::DesktopDragState;
use crate::desktop_items::DesktopItem;
use crate::status::LiveStatus;
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::{CairoApi, CAIRO_OPERATOR_OVER, CAIRO_OPERATOR_SOURCE};
use dragon_common::config::Rgb;
use dragon_common::icon_color::AronnaxIconColor;
use std::f64::consts::PI;
use std::ffi::c_void;

/// Blits a pre-rendered clean wallpaper surface onto `cr` in raw physical buffer pixels,
/// bypassing any active CTM scale or clip rectangle (such as `weston-desktop-shell`'s HiDPI
/// background canvas) so solid fallback gray never survives a display reconfigure or revert.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` and `clean_bg` must be a valid `cairo_surface_t*`.
pub unsafe fn blit_clean_bg_to_context(
    api: &CairoApi,
    cr: *mut c_void,
    clean_bg: *mut c_void,
) -> bool {
    if cr.is_null() || clean_bg.is_null() {
        return false;
    }
    let (
        Some(save),
        Some(ident),
        Some(rclip),
        Some(set_op),
        Some(set_surf),
        Some(paint),
        Some(restore),
    ) = (
        api.save,
        api.identity_matrix,
        api.reset_clip,
        api.set_operator,
        api.set_source_surface,
        api.paint,
        api.restore,
    )
    else {
        return false;
    };
    save(cr);
    ident(cr);
    rclip(cr);
    set_op(cr, CAIRO_OPERATOR_SOURCE);
    set_surf(cr, clean_bg, 0.0, 0.0);
    paint(cr);
    restore(cr);
    true
}

/// Renders desktop icon shortcuts (built-in + `~/Desktop` files/folders/launchers + Trash),
/// box-free selection spotlight/underline, drag-and-drop ghost/drop-target cues, and dock-mode tray overlays.
///
/// # Safety
/// `cr` must be a valid, non-null `cairo_t*` pointer.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_desktop_overlays(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    w: i32,
    _h: i32,
    buf_scale: i32,
    theme: &BesThemeState,
    bg_luma: f64,
    icon_color: AronnaxIconColor,
    taskbar: &BesTaskbarState,
    status: LiveStatus,
    items: &[DesktopItem],
    selected_id: Option<&str>,
    drag: Option<&DesktopDragState>,
    self_drag_item_id: Option<&str>,
    ext_dnd_hover: Option<(Option<&str>, bool)>,
) -> TrayHitRects {
    let mut dock_rects = TrayHitRects::empty();
    let (Some(save), Some(ident), Some(rclip), Some(set_op), Some(restore)) = (
        api.save,
        api.identity_matrix,
        api.reset_clip,
        api.set_operator,
        api.restore,
    ) else {
        return dock_rects;
    };

    save(cr);
    ident(cr);
    rclip(cr);
    let sc = buf_scale.clamp(1, 4);
    if sc > 1 {
        if let Some(scale_fn) = api.scale {
            scale_fn(cr, sc as f64, sc as f64);
        }
    }
    set_op(cr, CAIRO_OPERATOR_OVER);

    let (_, _, _, right_m) = get_desktop_reserved_margins(taskbar);
    let active_drag = drag.filter(|d| d.dragging);
    let sel_accent = desktop_selection_accent(theme.accent, bg_luma);

    for item in items {
        let mut drop_ring: Option<bool> = None;
        let is_drag_origin = active_drag.map(|d| d.item_id == item.id).unwrap_or(false)
            || self_drag_item_id == Some(item.id.as_str());
        if is_drag_origin {
            // Subtle circular placeholder marking the origin slot while dragging (no gray box)
            if let (Some(rgba), Some(nsub), Some(arc), Some(fill_p), Some(lw), Some(stroke)) = (
                api.set_source_rgba,
                api.new_sub_path,
                api.arc,
                api.fill_preserve,
                api.set_line_width,
                api.stroke,
            ) {
                let cx = item.x + item.w * 0.5;
                let cy = item.y + 40.0;
                rgba(cr, sel_accent.r, sel_accent.g, sel_accent.b, 0.09);
                nsub(cr);
                arc(cr, cx, cy, 24.0, 0.0, 2.0 * PI);
                fill_p(cr);
                rgba(cr, sel_accent.r, sel_accent.g, sel_accent.b, 0.55);
                lw(cr, 1.6);
                stroke(cr);
            }
            continue;
        }
        if let Some(d) = active_drag {
            if d.hover_target_id.as_deref() == Some(item.id.as_str()) {
                drop_ring = Some(d.hover_is_trash);
            }
        } else if let Some((Some(tid), is_trash)) = ext_dnd_hover {
            if tid == item.id {
                drop_ring = Some(is_trash);
            }
        }
        if let Some(is_trash) = drop_ring {
            let cx = item.x + item.w * 0.5;
            let cy = item.y + 38.0;
            let drop_color = if is_trash {
                Rgb::new(0.92, 0.28, 0.26)
            } else {
                sel_accent
            };
            draw_soft_icon_glow(api, cr, cx, cy, drop_color, 42.0, 1.85);
            if let (Some(rgba), Some(nsub), Some(arc), Some(lw), Some(stroke)) = (
                api.set_source_rgba,
                api.new_sub_path,
                api.arc,
                api.set_line_width,
                api.stroke,
            ) {
                rgba(cr, drop_color.r, drop_color.g, drop_color.b, 0.94);
                nsub(cr);
                arc(cr, cx, cy, 36.5, 0.0, 2.0 * PI);
                lw(cr, 2.2);
                stroke(cr);
            }
        }
        let is_sel = selected_id == Some(item.id.as_str());
        draw_desktop_item_tile(
            api, wp_api, cr, theme, bg_luma, icon_color, item, is_sel, drop_ring.is_some(), false,
        );
    }

    if let Some(d) = active_drag {
        if let Some(orig) = items.iter().find(|it| it.id == d.item_id) {
            let mut ghost = orig.clone();
            ghost.x = d.ghost_x;
            ghost.y = d.ghost_y;
            let cx = ghost.x + ghost.w * 0.5;
            let cy = ghost.y + 38.0;
            let tint = if d.hover_is_trash {
                Rgb::new(0.92, 0.28, 0.26)
            } else {
                desktop_selection_accent(theme.accent, 40.0)
            };
            draw_soft_icon_glow(api, cr, cx, cy, Rgb::new(0.02, 0.04, 0.08), 38.0, 1.8);
            draw_soft_icon_glow(api, cr, cx, cy, tint, 34.0, 1.15);
            draw_desktop_item_tile(
                api, wp_api, cr, theme, 40.0, icon_color, &ghost, false, true, true,
            );
        }
    }

    if taskbar.mode == BES_MODE_DOCK {
        let (net_txt, pwr_txt, time_txt) = status.format_tray_strings();
        let vol_txt = status.format_volume_label();
        let s_tray = taskbar.scale.clamp(1.0, 1.35);
        let content_w = measure_tray_width(
            api, cr, s_tray, status.bt_on, &vol_txt, &net_txt, &pwr_txt, &time_txt,
        );
        let pill_w = content_w + 26.0 * s_tray;
        let pill_h = 34.0 * s_tray;
        let pill_x = w as f64 - right_m as f64 - pill_w - 18.0;
        let pill_y = 14.0;

        let pill_alpha = 0.68;
        let eff_luma = theme.taskbar_bg.luma() * pill_alpha + bg_luma * (1.0 - pill_alpha);
        let fg = if eff_luma > 140.0 {
            Rgb::new(0.10, 0.12, 0.17)
        } else {
            Rgb::new(0.95, 0.96, 0.98)
        };
        if let (Some(rgba), Some(fill_p), Some(lw), Some(stroke)) = (
            api.set_source_rgba,
            api.fill_preserve,
            api.set_line_width,
            api.stroke,
        ) {
            rgba(cr, theme.taskbar_bg.r, theme.taskbar_bg.g, theme.taskbar_bg.b, pill_alpha);
            api.rounded_rect_path(cr, pill_x, pill_y, pill_w, pill_h, 12.0 * s_tray);
            fill_p(cr);
            rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.78);
            lw(cr, 1.2);
            stroke(cr);
        }

        dock_rects = draw_tray_cluster(
            api,
            cr,
            pill_x + 13.0 * s_tray,
            pill_y + pill_h * 0.5,
            s_tray,
            fg,
            theme.accent,
            theme.border,
            status,
            &vol_txt,
            &net_txt,
            &pwr_txt,
            &time_txt,
            None,
        );
        dock_rects.pill = Some((pill_x, pill_y, pill_x + pill_w, pill_y + pill_h));
    }

    restore(cr);
    dock_rects
}
