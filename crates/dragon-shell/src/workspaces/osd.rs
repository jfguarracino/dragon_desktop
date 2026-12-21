//! Transient Workspace Indicator Sign (OSD) animation curve and Cairo rendering.

use super::draw::{draw_text_line, is_dark_theme, measure_text_w, rounded_rect};
use crate::config::BesThemeState;
use dragon_common::cairo::{CairoApi, CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER};
use dragon_common::window_layout::WorkspaceStateSnapshot;
use std::f64::consts::PI;

pub const WS_OSD_W: i32 = 284;
pub const WS_OSD_H: i32 = 90;
pub const WS_OSD_SLIDE_MS: u64 = 220;
pub const WS_OSD_HOLD_MS: u64 = 1150;
pub const WS_OSD_FADE_END_MS: u64 = 1380;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OsAnimSample {
    pub alpha: f64,
    pub dx: f64,
    pub done: bool,
}

/// Evaluates the transient Workspace OSD sign's opacity and horizontal slide offset at `elapsed_ms`.
pub fn compute_osd_anim_state(elapsed_ms: u64, slide_dir: i32, is_boundary: bool) -> OsAnimSample {
    if elapsed_ms >= WS_OSD_FADE_END_MS {
        return OsAnimSample {
            alpha: 0.0,
            dx: 0.0,
            done: true,
        };
    }
    let dir = if slide_dir > 0 {
        1.0
    } else if slide_dir < 0 {
        -1.0
    } else {
        0.0
    };

    if elapsed_ms < WS_OSD_SLIDE_MS {
        let t = (elapsed_ms as f64) / (WS_OSD_SLIDE_MS as f64);
        let inv = 1.0 - t;
        let eased = 1.0 - inv * inv * inv;
        let dx = if is_boundary {
            dir * 12.0 * (t * PI).sin()
        } else {
            dir * (1.0 - eased) * 48.0
        };
        return OsAnimSample {
            alpha: 0.20 + 0.80 * eased,
            dx,
            done: false,
        };
    }

    if elapsed_ms < WS_OSD_HOLD_MS {
        return OsAnimSample {
            alpha: 1.0,
            dx: 0.0,
            done: false,
        };
    }

    let ft = ((elapsed_ms - WS_OSD_HOLD_MS) as f64)
        / ((WS_OSD_FADE_END_MS - WS_OSD_HOLD_MS).max(1) as f64);
    let alpha = (1.0 - ft).clamp(0.0, 1.0);
    OsAnimSample {
        alpha: alpha * alpha,
        dx: 0.0,
        done: false,
    }
}

/// Renders the small transient Workspace Indicator Sign (OSD) into an ARGB32 SHM buffer.
///
/// # Safety
/// `buf_data` must point to a writable ARGB32 buffer of at least `stride * WS_OSD_H` bytes,
/// and `api` must contain valid Cairo function pointers.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_workspace_osd_surface(
    api: &CairoApi,
    buf_data: *mut u8,
    stride: i32,
    theme: &BesThemeState,
    ws_state: &WorkspaceStateSnapshot,
    slide_dir: i32,
    alpha: f64,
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
    )
    else {
        return;
    };

    let surf = for_data(buf_data, 0 /* ARGB32 */, WS_OSD_W, WS_OSD_H, stride);
    if surf.is_null() {
        return;
    }
    let cr = c_create(surf);
    if cr.is_null() {
        s_destroy(surf);
        return;
    }

    set_op(cr, CAIRO_OPERATOR_CLEAR);
    paint(cr);
    set_op(cr, CAIRO_OPERATOR_OVER);

    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.01 {
        c_destroy(cr);
        s_flush(surf);
        s_destroy(surf);
        return;
    }

    let cx = 8.0;
    let cy = 7.0;
    let cw = (WS_OSD_W - 16) as f64;
    let ch = (WS_OSD_H - 16) as f64;

    rounded_rect(api, cr, cx, cy + 3.0, cw, ch, 14.0);
    rgba(cr, 0.0, 0.0, 0.0, 0.28 * a);
    fill(cr);

    let dark = is_dark_theme(theme);
    let (bg_r, bg_g, bg_b) = if dark { (0.18, 0.21, 0.25) } else { (0.92, 0.94, 0.96) };
    let (fg_r, fg_g, fg_b) = if dark { (0.96, 0.98, 1.0) } else { (0.10, 0.13, 0.17) };
    let (sub_r, sub_g, sub_b) = if dark { (0.72, 0.78, 0.84) } else { (0.32, 0.37, 0.44) };
    let acc = theme.accent;

    rounded_rect(api, cr, cx, cy, cw, ch, 14.0);
    rgba(cr, bg_r, bg_g, bg_b, 0.95 * a);
    fill(cr);

    rounded_rect(api, cr, cx + 0.75, cy + 0.75, cw - 1.5, ch - 1.5, 13.5);
    rgba(cr, acc.r, acc.g, acc.b, 0.85 * a);
    lw(cr, 1.6);
    stroke(cr);

    let cur = ws_state.current_workspace.min(ws_state.num_workspaces.saturating_sub(1));
    let dir_prefix = if slide_dir > 0 {
        "→ "
    } else if slide_dir < 0 {
        "← "
    } else {
        ""
    };
    let title = format!("{}Desktop {}", dir_prefix, cur + 1);
    draw_text_line(api, cr, &title, cx + 16.0, cy + 27.0, 15.0, true, fg_r, fg_g, fg_b, a);

    let win_cnt = ws_state.windows.iter().filter(|w| w.workspace == cur).count();
    let count_lbl = match win_cnt {
        0 => "Empty".to_string(),
        1 => "1 window".to_string(),
        n => format!("{} windows", n),
    };
    let cnt_w = measure_text_w(api, cr, &count_lbl, 11.5, false);
    draw_text_line(
        api,
        cr,
        &count_lbl,
        cx + cw - 16.0 - cnt_w,
        cy + 26.0,
        11.5,
        false,
        sub_r,
        sub_g,
        sub_b,
        0.92 * a,
    );

    let count = ws_state.num_workspaces.clamp(1, 4);
    let pill_gap = 8.0;
    let pill_w = (cw - 32.0 - pill_gap * (count as f64 - 1.0)) / count as f64;
    let pill_h = 22.0;
    let pill_y = cy + ch - pill_h - 11.0;

    for i in 0..count {
        let px = cx + 16.0 + i as f64 * (pill_w + pill_gap);
        let is_cur = i == cur;
        let has_wins = ws_state.windows.iter().any(|w| w.workspace == i);

        rounded_rect(api, cr, px, pill_y, pill_w, pill_h, 7.0);
        if is_cur {
            rgba(cr, acc.r, acc.g, acc.b, 0.98 * a);
        } else if dark {
            rgba(cr, 1.0, 1.0, 1.0, 0.11 * a);
        } else {
            rgba(cr, 0.0, 0.0, 0.0, 0.08 * a);
        }
        fill(cr);

        let num_str = format!("{}", i + 1);
        let nw = measure_text_w(api, cr, &num_str, 12.0, is_cur);
        let (tr, tg, tb) = if is_cur { (1.0, 1.0, 1.0) } else { (fg_r, fg_g, fg_b) };
        draw_text_line(
            api,
            cr,
            &num_str,
            px + (pill_w - nw) * 0.5,
            pill_y + 15.2,
            12.0,
            is_cur,
            tr,
            tg,
            tb,
            a,
        );

        if has_wins {
            if let (Some(np), Some(arc)) = (api.new_path, api.arc) {
                np(cr);
                arc(cr, px + pill_w - 7.5, pill_y + 7.0, 2.3, 0.0, 2.0 * PI);
                if is_cur {
                    rgba(cr, 1.0, 1.0, 1.0, 0.90 * a);
                } else {
                    rgba(cr, acc.r, acc.g, acc.b, 0.90 * a);
                }
                fill(cr);
            }
        }
    }

    c_destroy(cr);
    s_flush(surf);
    s_destroy(surf);
}
