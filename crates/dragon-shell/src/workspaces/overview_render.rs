//! Fullscreen 2×2 Workspace Miniatures Overview (`Ctrl+Alt+Up`) Cairo rendering.

use super::draw::{draw_text_line, is_dark_theme, measure_text_w, rounded_rect};
use super::overview_layout::{
    compute_overview_layout, compute_window_miniature_rects, OverviewDragState, OverviewHit,
};
use super::overview_windows::{
    draw_dragged_window_ghost, draw_minimized_chip, draw_open_window_miniature,
};
use crate::config::{BesTaskbarState, BesThemeState, BES_MODE_DOCK};
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::{CairoApi, CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER};
use dragon_common::config::Rgb;
use dragon_common::window_layout::{WorkspaceStateSnapshot, WorkspaceWindowSnapshot};
use std::ffi::c_void;

/// Renders the interactive fullscreen 2×2 Workspace Miniatures Overview (`Ctrl+Alt+Up`).
///
/// # Safety
/// `buf_data` must point to a writable ARGB32 buffer of at least `stride * screen_h` bytes,
/// `clean_bg_surface` must be null or a valid Cairo surface, and `api` must contain valid
/// Cairo function pointers.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_workspace_overview_surface(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    buf_data: *mut u8,
    stride: i32,
    screen_w: i32,
    screen_h: i32,
    theme: &BesThemeState,
    bg_color: Rgb,
    clean_bg_surface: *mut c_void,
    thumb_bg_surface: *mut c_void,
    taskbar: &BesTaskbarState,
    ws_state: &WorkspaceStateSnapshot,
    selected_ws: usize,
    hover_hit: OverviewHit,
    drag: Option<&OverviewDragState>,
    progress: f64,
) {
    let (
        Some(for_data),
        Some(c_create),
        Some(c_destroy),
        Some(s_flush),
        Some(s_destroy),
        Some(set_op),
        Some(paint),
        Some(rgba),
        Some(fill),
        Some(stroke),
        Some(lw),
        Some(save),
        Some(restore),
        Some(clip),
    ) = (
        api.image_surface_create_for_data,
        api.create,
        api.destroy,
        api.surface_flush,
        api.surface_destroy,
        api.set_operator,
        api.paint,
        api.set_source_rgba,
        api.fill,
        api.stroke,
        api.set_line_width,
        api.save,
        api.restore,
        api.clip,
    )
    else {
        return;
    };

    let surf = for_data(buf_data, 0 /* ARGB32 */, screen_w, screen_h, stride);
    if surf.is_null() {
        return;
    }
    let cr = c_create(surf);
    if cr.is_null() {
        s_destroy(surf);
        return;
    }

    let p = progress.clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - p).powi(3);

    set_op(cr, CAIRO_OPERATOR_CLEAR);
    paint(cr);
    set_op(cr, CAIRO_OPERATOR_OVER);

    rgba(cr, 0.08, 0.10, 0.13, 0.80 * eased);
    paint(cr);

    let hdr = "Workspaces";
    let hdr_w = measure_text_w(api, cr, hdr, 22.0, true);
    draw_text_line(
        api,
        cr,
        hdr,
        (screen_w as f64 - hdr_w) * 0.5,
        40.0,
        22.0,
        true,
        0.96,
        0.98,
        1.0,
        eased,
    );

    let active_drag = drag.filter(|d| d.dragging);
    let sub = if active_drag.is_some() {
        "Drop on another desktop to move this window  ·  Release on the same desktop or outside to cancel"
    } else {
        "Click to switch  ·  Drag windows between desktops  ·  Arrow keys / 1–4 + Enter  ·  Esc to close"
    };
    let sub_w = measure_text_w(api, cr, sub, 12.5, false);
    draw_text_line(
        api,
        cr,
        sub,
        (screen_w as f64 - sub_w) * 0.5,
        64.0,
        12.5,
        false,
        0.74,
        0.80,
        0.86,
        0.92 * eased,
    );

    let out_w = ws_state.output_width.max(screen_w);
    let out_h = ws_state.output_height.max(screen_h);
    let cards = compute_overview_layout(screen_w, screen_h, out_w, out_h, ws_state.num_workspaces);
    let bright_teal = theme.accent_color.rgb_for_theme(true);
    let is_dark = is_dark_theme(theme);

    for card in &cards {
        let is_current = card.workspace == ws_state.current_workspace;
        let is_selected = card.workspace == selected_ws;
        let is_drop_target = active_drag.is_some_and(|d| {
            d.target_workspace == Some(card.workspace) && card.workspace != d.source_workspace
        });
        let is_hovered = is_drop_target
            || (active_drag.is_none()
                && (matches!(hover_hit, OverviewHit::Workspace(w) if w == card.workspace)
                    || matches!(
                        hover_hit,
                        OverviewHit::Window { workspace, .. } if workspace == card.workspace
                    )));

        let scale_f = 0.94 + 0.06 * eased;
        let cx = card.x + card.w * 0.5;
        let cy = card.y + card.h * 0.5;
        save(cr);
        if let (Some(trans), Some(sc)) = (api.translate, api.scale) {
            trans(cr, cx, cy);
            sc(cr, scale_f, scale_f);
            trans(cr, -cx, -cy);
        }

        rounded_rect(api, cr, card.x, card.y + 4.0, card.w, card.h, 14.0);
        rgba(cr, 0.0, 0.0, 0.0, 0.36 * eased);
        fill(cr);

        if is_selected || is_hovered {
            rounded_rect(api, cr, card.x - 3.0, card.y - 3.0, card.w + 6.0, card.h + 6.0, 17.0);
            rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 0.28 * eased);
            fill(cr);
        }

        rounded_rect(api, cr, card.x, card.y, card.w, card.h, 14.0);
        if is_dark {
            rgba(cr, 0.16, 0.19, 0.23, 0.96 * eased);
        } else {
            rgba(cr, 0.21, 0.24, 0.29, 0.95 * eased);
        }
        fill(cr);

        save(cr);
        rounded_rect(api, cr, card.thumb_x, card.thumb_y, card.thumb_w, card.thumb_h, 9.0);
        clip(cr);

        let mut drew_bg = false;
        if !thumb_bg_surface.is_null() {
            if let Some(set_surf) = api.set_source_surface {
                set_surf(cr, thumb_bg_surface, card.thumb_x.floor(), card.thumb_y.floor());
                paint(cr);
                drew_bg = true;
            }
        }
        if !drew_bg && !clean_bg_surface.is_null() {
            if let (Some(gw), Some(gh), Some(trans), Some(sc), Some(set_surf)) = (
                api.image_surface_get_width,
                api.image_surface_get_height,
                api.translate,
                api.scale,
                api.set_source_surface,
            ) {
                let bw = gw(clean_bg_surface);
                let bh = gh(clean_bg_surface);
                if bw > 0 && bh > 0 {
                    save(cr);
                    trans(cr, card.thumb_x, card.thumb_y);
                    sc(cr, card.thumb_w / bw as f64, card.thumb_h / bh as f64);
                    set_surf(cr, clean_bg_surface, 0.0, 0.0);
                    paint(cr);
                    restore(cr);
                    drew_bg = true;
                }
            }
        }
        if !drew_bg {
            rounded_rect(api, cr, card.thumb_x, card.thumb_y, card.thumb_w, card.thumb_h, 9.0);
            rgba(cr, bg_color.r, bg_color.g, bg_color.b, eased);
            fill(cr);
        }

        let bar_h = 10.0;
        if taskbar.mode == BES_MODE_DOCK {
            let dw = card.thumb_w * 0.36;
            let dx = card.thumb_x + (card.thumb_w - dw) * 0.5;
            rounded_rect(api, cr, dx, card.thumb_y + card.thumb_h - bar_h - 3.0, dw, bar_h, 4.0);
            rgba(cr, theme.taskbar_bg.r, theme.taskbar_bg.g, theme.taskbar_bg.b, 0.85 * eased);
            fill(cr);
        } else if let Some(rect_fn) = api.rectangle {
            if let Some(np) = api.new_path {
                np(cr);
            }
            rect_fn(cr, card.thumb_x, card.thumb_y + card.thumb_h - bar_h, card.thumb_w, bar_h);
            rgba(cr, theme.taskbar_bg.r, theme.taskbar_bg.g, theme.taskbar_bg.b, 0.88 * eased);
            fill(cr);
        }

        let ws_wins: Vec<&WorkspaceWindowSnapshot> = ws_state
            .windows
            .iter()
            .filter(|w| w.workspace == card.workspace)
            .collect();
        let mini_rects = compute_window_miniature_rects(card, &ws_state.windows, out_w, out_h);

        if ws_wins.is_empty() && !is_drop_target {
            let empty_txt = "Empty";
            let ew = measure_text_w(api, cr, empty_txt, 12.0, false);
            let pill_w = ew + 24.0;
            let pill_h = 24.0;
            let px = card.thumb_x + (card.thumb_w - pill_w) * 0.5;
            let py = card.thumb_y + (card.thumb_h - pill_h) * 0.5;
            rounded_rect(api, cr, px, py, pill_w, pill_h, 12.0);
            rgba(cr, 0.08, 0.11, 0.14, 0.58 * eased);
            fill(cr);
            draw_text_line(api, cr, empty_txt, px + 12.0, py + 16.0, 12.0, false, 0.86, 0.90, 0.95, 0.92 * eased);
        } else {
            for mr in &mini_rects {
                let Some(win) = ws_wins.iter().find(|w| w.dsurf_id == mr.dsurf_id) else {
                    continue;
                };
                let is_dragged_src = active_drag.is_some_and(|d| d.dsurf_id == mr.dsurf_id);
                let win_alpha = if is_dragged_src { 0.28 * eased } else { eased };
                let is_win_hover = active_drag.is_none()
                    && matches!(
                        hover_hit,
                        OverviewHit::Window { dsurf_id, .. } if dsurf_id == mr.dsurf_id
                    );
                if mr.minimized {
                    draw_minimized_chip(
                        api, wp_api, cr, mr, win, bright_teal, is_dragged_src, is_win_hover, win_alpha,
                    );
                } else {
                    draw_open_window_miniature(
                        api, wp_api, cr, mr, win, theme, bright_teal, is_dark, is_dragged_src,
                        is_win_hover, eased, win_alpha,
                    );
                }
            }
        }

        if is_drop_target {
            rounded_rect(api, cr, card.thumb_x, card.thumb_y, card.thumb_w, card.thumb_h, 9.0);
            rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 0.24 * eased);
            fill(cr);
        }
        restore(cr);

        rounded_rect(
            api, cr, card.thumb_x + 0.5, card.thumb_y + 0.5, card.thumb_w - 1.0, card.thumb_h - 1.0, 9.0,
        );
        rgba(cr, 1.0, 1.0, 1.0, 0.14 * eased);
        lw(cr, 1.0);
        stroke(cr);

        let fy = card.thumb_y + card.thumb_h + 7.0;
        rounded_rect(api, cr, card.thumb_x + 2.0, fy, 22.0, 22.0, 6.0);
        if is_drop_target || is_current || is_selected || is_hovered {
            rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 0.95 * eased);
        } else {
            rgba(cr, 1.0, 1.0, 1.0, 0.14 * eased);
        }
        fill(cr);

        let num_txt = format!("{}", card.workspace + 1);
        let nw = measure_text_w(api, cr, &num_txt, 12.0, true);
        draw_text_line(
            api, cr, &num_txt, card.thumb_x + 2.0 + (22.0 - nw) * 0.5, fy + 15.2, 12.0, true,
            1.0, 1.0, 1.0, eased,
        );

        let ws_name = format!("Desktop {}", card.workspace + 1);
        draw_text_line(api, cr, &ws_name, card.thumb_x + 32.0, fy + 15.5, 13.5, true, 0.96, 0.98, 1.0, eased);

        let mut right_cursor = card.thumb_x + card.thumb_w - 4.0;
        if is_drop_target {
            let drop_tag = format!("Drop to Desktop {}", card.workspace + 1);
            let tw = measure_text_w(api, cr, &drop_tag, 10.8, true);
            let pill_w = tw + 16.0;
            let px = right_cursor - pill_w;
            rounded_rect(api, cr, px, fy + 1.0, pill_w, 20.0, 10.0);
            rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 0.96 * eased);
            fill(cr);
            draw_text_line(api, cr, &drop_tag, px + 8.0, fy + 14.8, 10.8, true, 1.0, 1.0, 1.0, eased);
        } else {
            let meta = match ws_wins.len() {
                0 => "Empty".to_string(),
                1 => "1 window".to_string(),
                n => format!("{} windows", n),
            };
            let meta_w = measure_text_w(api, cr, &meta, 11.5, false);
            draw_text_line(
                api, cr, &meta, right_cursor - meta_w, fy + 15.0, 11.5, false, 0.76, 0.82, 0.88,
                0.92 * eased,
            );
            right_cursor -= meta_w + 10.0;

            if is_current {
                let tag = "Active";
                let tw = measure_text_w(api, cr, tag, 10.5, true);
                let pill_w = tw + 14.0;
                let px = right_cursor - pill_w;
                rounded_rect(api, cr, px, fy + 2.0, pill_w, 18.0, 9.0);
                rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 0.90 * eased);
                fill(cr);
                draw_text_line(api, cr, tag, px + 7.0, fy + 14.5, 10.5, true, 1.0, 1.0, 1.0, eased);
            }
        }

        rounded_rect(api, cr, card.x + 1.0, card.y + 1.0, card.w - 2.0, card.h - 2.0, 14.0);
        if is_drop_target {
            rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 1.0 * eased);
            lw(cr, 3.4);
        } else if is_selected || is_hovered {
            rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 0.98 * eased);
            lw(cr, 2.8);
        } else if is_current {
            rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 0.65 * eased);
            lw(cr, 1.8);
        } else {
            rgba(cr, 1.0, 1.0, 1.0, 0.18 * eased);
            lw(cr, 1.0);
        }
        stroke(cr);

        restore(cr);
    }

    if let Some(d) = active_drag {
        if let Some(win) = ws_state.windows.iter().find(|w| w.dsurf_id == d.dsurf_id) {
            draw_dragged_window_ghost(
                api, wp_api, cr, d, win, screen_w, screen_h, bright_teal, is_dark, eased,
            );
        }
    }

    c_destroy(cr);
    s_flush(surf);
    s_destroy(surf);
}
