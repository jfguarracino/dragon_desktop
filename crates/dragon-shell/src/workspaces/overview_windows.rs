//! Cairo rendering for Workspace Overview window miniatures, minimized chips, and drag ghosts.

use super::draw::{draw_icon_png, draw_text_line, measure_text_w, rounded_rect, truncate_chars};
use super::overview_layout::{MiniWindowRect, OverviewDragState};
use crate::config::BesThemeState;
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::CairoApi;
use dragon_common::config::Rgb;
use dragon_common::window_layout::WorkspaceWindowSnapshot;
use std::ffi::c_void;

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_minimized_chip(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    mr: &MiniWindowRect,
    win: &WorkspaceWindowSnapshot,
    bright_teal: Rgb,
    is_dragged_src: bool,
    is_win_hover: bool,
    win_alpha: f64,
) {
    let (Some(rgba), Some(fill), Some(stroke), Some(lw)) =
        (api.set_source_rgba, api.fill, api.stroke, api.set_line_width)
    else {
        return;
    };

    rounded_rect(api, cr, mr.x, mr.y, mr.w, mr.h, 6.0);
    rgba(cr, 0.12, 0.16, 0.21, 0.86 * win_alpha);
    fill(cr);
    rounded_rect(api, cr, mr.x + 0.5, mr.y + 0.5, mr.w - 1.0, mr.h - 1.0, 6.0);
    if is_win_hover {
        rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 0.95 * win_alpha);
        lw(cr, 1.5);
    } else {
        rgba(cr, 1.0, 1.0, 1.0, 0.24 * win_alpha);
        lw(cr, 1.0);
    }
    stroke(cr);

    if !is_dragged_src {
        draw_icon_png(api, wp_api, cr, &win.icon_stem, mr.x + 4.0, mr.y + 3.0, 14.0);
    }
    let max_ch = ((mr.w - 26.0) / 6.2).max(3.0) as usize;
    let lbl = truncate_chars(&win.title, max_ch);
    draw_text_line(
        api,
        cr,
        &lbl,
        mr.x + 21.0,
        mr.y + 13.5,
        9.5,
        false,
        0.90,
        0.94,
        0.98,
        0.94 * win_alpha,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_open_window_miniature(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    mr: &MiniWindowRect,
    win: &WorkspaceWindowSnapshot,
    theme: &BesThemeState,
    bright_teal: Rgb,
    is_dark: bool,
    is_dragged_src: bool,
    is_win_hover: bool,
    eased: f64,
    win_alpha: f64,
) {
    let (Some(rgba), Some(fill), Some(stroke), Some(lw), Some(save), Some(restore), Some(clip)) = (
        api.set_source_rgba,
        api.fill,
        api.stroke,
        api.set_line_width,
        api.save,
        api.restore,
        api.clip,
    ) else {
        return;
    };

    rounded_rect(api, cr, mr.x, mr.y + 2.0, mr.w, mr.h, 6.0);
    rgba(cr, 0.0, 0.0, 0.0, 0.34 * win_alpha);
    fill(cr);

    rounded_rect(api, cr, mr.x, mr.y, mr.w, mr.h, 6.0);
    if is_dark {
        rgba(cr, 0.24, 0.28, 0.33, 0.97 * win_alpha);
    } else {
        rgba(cr, 0.91, 0.93, 0.96, 0.97 * win_alpha);
    }
    fill(cr);

    let tb_h = 15.0_f64.min(mr.h * 0.35);
    save(cr);
    rounded_rect(api, cr, mr.x, mr.y, mr.w, mr.h, 6.0);
    clip(cr);
    if let Some(rect_fn) = api.rectangle {
        if let Some(np) = api.new_path {
            np(cr);
        }
        rect_fn(cr, mr.x, mr.y, mr.w, tb_h);
        if is_dark {
            rgba(cr, 0.18, 0.21, 0.26, 0.98 * win_alpha);
        } else {
            rgba(cr, 0.72, 0.76, 0.82, 0.98 * win_alpha);
        }
        fill(cr);
    }
    restore(cr);

    if mr.w >= 64.0 {
        let dot_y = mr.y + tb_h * 0.5;
        for (di, (dr, dg, db)) in [
            (0.42, 0.46, 0.52),
            (0.42, 0.46, 0.52),
            (theme.accent.r, theme.accent.g, theme.accent.b),
        ]
        .iter()
        .enumerate()
        {
            let dx = mr.x + mr.w - 24.0 + di as f64 * 8.0;
            rounded_rect(api, cr, dx - 2.5, dot_y - 2.5, 5.0, 5.0, 1.5);
            rgba(cr, *dr, *dg, *db, 0.92 * win_alpha);
            fill(cr);
        }
    }

    let body_h = (mr.h - tb_h).max(16.0);
    let icon_sz = (body_h * 0.44).clamp(16.0, 34.0).min(mr.w * 0.36);
    let icon_x = mr.x + (mr.w - icon_sz) * 0.5;
    let icon_y = mr.y + tb_h + (body_h - icon_sz) * 0.34;
    if !is_dragged_src {
        draw_icon_png(api, wp_api, cr, &win.icon_stem, icon_x, icon_y, icon_sz);
    }

    if body_h >= 40.0 && mr.w >= 68.0 {
        let max_ch = ((mr.w - 14.0) / 6.0).max(4.0) as usize;
        let t_lbl = truncate_chars(&win.title, max_ch);
        let tw = measure_text_w(api, cr, &t_lbl, 9.8, false);
        let (tr, tg, tb) = if is_dark { (0.92, 0.95, 0.98) } else { (0.14, 0.18, 0.23) };
        draw_text_line(
            api,
            cr,
            &t_lbl,
            mr.x + (mr.w - tw) * 0.5,
            (icon_y + icon_sz + 12.0).min(mr.y + mr.h - 5.0),
            9.8,
            false,
            tr,
            tg,
            tb,
            0.95 * win_alpha,
        );
    }

    rounded_rect(api, cr, mr.x + 0.5, mr.y + 0.5, mr.w - 1.0, mr.h - 1.0, 6.0);
    if is_dragged_src {
        rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 0.60 * eased);
        lw(cr, 1.4);
    } else if is_win_hover || win.active {
        rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 0.95 * eased);
        lw(cr, if is_win_hover { 2.0 } else { 1.4 });
    } else {
        rgba(cr, 0.0, 0.0, 0.0, 0.30 * eased);
        lw(cr, 1.0);
    }
    stroke(cr);
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_dragged_window_ghost(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    d: &OverviewDragState,
    win: &WorkspaceWindowSnapshot,
    screen_w: i32,
    screen_h: i32,
    bright_teal: Rgb,
    is_dark: bool,
    eased: f64,
) {
    let (Some(rgba), Some(fill), Some(stroke), Some(lw), Some(save), Some(restore), Some(clip)) = (
        api.set_source_rgba,
        api.fill,
        api.stroke,
        api.set_line_width,
        api.save,
        api.restore,
        api.clip,
    ) else {
        return;
    };

    let gw = d.ghost_w.clamp(84.0, 260.0);
    let gh = if d.minimized {
        d.ghost_h.clamp(28.0, 44.0)
    } else {
        d.ghost_h.clamp(56.0, 180.0)
    };
    let gx = (d.cur_x - d.grab_offset_x).clamp(6.0, (screen_w as f64 - gw - 6.0).max(6.0));
    let gy = (d.cur_y - d.grab_offset_y).clamp(6.0, (screen_h as f64 - gh - 6.0).max(6.0));

    rounded_rect(api, cr, gx, gy + 8.0, gw, gh, 9.0);
    rgba(cr, 0.0, 0.0, 0.0, 0.48 * eased);
    fill(cr);

    if d.minimized {
        rounded_rect(api, cr, gx, gy, gw, gh, 8.0);
        rgba(cr, 0.14, 0.19, 0.25, 0.96 * eased);
        fill(cr);
        draw_icon_png(api, wp_api, cr, &win.icon_stem, gx + 6.0, gy + (gh - 18.0) * 0.5, 18.0);
        let max_ch = ((gw - 32.0) / 6.2).max(4.0) as usize;
        let lbl = truncate_chars(&win.title, max_ch);
        draw_text_line(
            api,
            cr,
            &lbl,
            gx + 28.0,
            gy + gh * 0.5 + 3.8,
            10.5,
            true,
            0.96,
            0.98,
            1.0,
            0.98 * eased,
        );
    } else {
        rounded_rect(api, cr, gx, gy, gw, gh, 8.0);
        if is_dark {
            rgba(cr, 0.24, 0.28, 0.34, 0.94 * eased);
        } else {
            rgba(cr, 0.93, 0.95, 0.97, 0.94 * eased);
        }
        fill(cr);

        let tb_h = 17.0_f64.min(gh * 0.34);
        save(cr);
        rounded_rect(api, cr, gx, gy, gw, gh, 8.0);
        clip(cr);
        if let Some(rect_fn) = api.rectangle {
            if let Some(np) = api.new_path {
                np(cr);
            }
            rect_fn(cr, gx, gy, gw, tb_h);
            if is_dark {
                rgba(cr, 0.16, 0.20, 0.26, 0.97 * eased);
            } else {
                rgba(cr, 0.72, 0.76, 0.83, 0.97 * eased);
            }
            fill(cr);
        }
        restore(cr);

        let body_h = (gh - tb_h).max(20.0);
        let icon_sz = (body_h * 0.46).clamp(20.0, 38.0).min(gw * 0.36);
        let icon_x = gx + (gw - icon_sz) * 0.5;
        let icon_y = gy + tb_h + (body_h - icon_sz) * 0.32;
        draw_icon_png(api, wp_api, cr, &win.icon_stem, icon_x, icon_y, icon_sz);

        let max_ch = ((gw - 16.0) / 6.2).max(5.0) as usize;
        let t_lbl = truncate_chars(&win.title, max_ch);
        let tw = measure_text_w(api, cr, &t_lbl, 10.5, true);
        let (tr, tg, tb) = if is_dark { (0.95, 0.98, 1.0) } else { (0.12, 0.16, 0.21) };
        draw_text_line(
            api,
            cr,
            &t_lbl,
            gx + (gw - tw) * 0.5,
            (icon_y + icon_sz + 13.0).min(gy + gh - 6.0),
            10.5,
            true,
            tr,
            tg,
            tb,
            0.98 * eased,
        );
    }

    rounded_rect(api, cr, gx + 0.75, gy + 0.75, gw - 1.5, gh - 1.5, 8.0);
    rgba(cr, bright_teal.r, bright_teal.g, bright_teal.b, 0.98 * eased);
    lw(cr, 2.4);
    stroke(cr);
}
