//! Open & minimized window strip rendering inside horizontal Taskbar and Floating Dock / Vertical panels.

use super::common::{draw_icon_with_color, resolve_panel_icon_path, truncate_chars};
use super::panel::PanelWindowRect;
use crate::config::{
    BesTaskbarState, BesThemeState, PanelDimensions, BES_MODE_DOCK, BES_MODE_TASKBAR,
};
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::{
    CairoApi, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD, CAIRO_FONT_WEIGHT_NORMAL,
};
use dragon_common::config::Rgb;
use dragon_common::icon_color::AronnaxIconColor;
use dragon_common::window_layout::TaskbarWindowEntry;
use std::ffi::{c_void, CString};

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_panel_window_strip(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    dim: PanelDimensions,
    theme: &BesThemeState,
    fg: Rgb,
    icon_color: AronnaxIconColor,
    taskbar: &BesTaskbarState,
    horiz: bool,
    last_pinned_rect: (f64, f64, f64, f64),
    tray_left_bound: f64,
    tray_top_bound: f64,
    windows: &[TaskbarWindowEntry],
    hover_window_dsurf: usize,
    window_rects: &mut Vec<PanelWindowRect>,
) {
    let s = taskbar.scale;
    let (lx, ly, lw_slot, lh_slot) = last_pinned_rect;
    if let (Some(rgba), Some(lw), Some(mto), Some(lto), Some(stroke)) = (
        api.set_source_rgba,
        api.set_line_width,
        api.move_to,
        api.line_to,
        api.stroke,
    ) {
        rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.78);
        lw(cr, s.max(1.0));
        if horiz {
            let div_x = lx + lw_slot + 6.0 * s;
            mto(cr, div_x, dim.py as f64 + 9.0 * s);
            lto(cr, div_x, dim.py as f64 + dim.dh as f64 - 9.0 * s);
        } else {
            let div_y = ly + lh_slot + 6.0 * s;
            mto(cr, dim.px as f64 + 9.0 * s, div_y);
            lto(cr, dim.px as f64 + dim.dw as f64 - 9.0 * s, div_y);
        }
        stroke(cr);
    }

    let gap = 5.0 * s;
    if taskbar.mode == BES_MODE_TASKBAR && horiz {
        let start_x = lx + lw_slot + 14.0 * s;
        let avail_w = (tray_left_bound - start_x).max(0.0);
        let pill_h = (dim.dh as f64 - 10.0 * s).max(28.0);
        let pill_y = dim.py as f64 + (dim.dh as f64 - pill_h) * 0.5;
        let min_pill_w = (pill_h + 6.0 * s).min(46.0 * s);
        let max_pill_w = 168.0 * s;
        let max_fit = ((avail_w + gap) / (min_pill_w + gap)).floor().max(0.0) as usize;
        let shown = windows.len().min(max_fit);

        if shown > 0 {
            let raw_w = (avail_w - gap * (shown.saturating_sub(1) as f64)) / shown as f64;
            let pill_w = raw_w.clamp(min_pill_w, max_pill_w);
            let show_text = pill_w >= 76.0 * s;
            let icon_sz = (pill_h - 12.0 * s).clamp(18.0, 28.0 * s);

            for (idx, win) in windows.iter().take(shown).enumerate() {
                let px = start_x + (idx as f64) * (pill_w + gap);
                let hovered = hover_window_dsurf == win.dsurf_id;
                window_rects.push((win.dsurf_id, px, pill_y, px + pill_w, pill_y + pill_h));

                if let (Some(rgba), Some(fill_p), Some(lw), Some(stroke)) = (
                    api.set_source_rgba,
                    api.fill_preserve,
                    api.set_line_width,
                    api.stroke,
                ) {
                    if win.active {
                        rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.24);
                    } else if hovered {
                        rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.16);
                    } else if win.minimized {
                        rgba(cr, fg.r, fg.g, fg.b, 0.06);
                    } else {
                        rgba(cr, fg.r, fg.g, fg.b, 0.11);
                    }
                    api.rounded_rect_path(cr, px, pill_y, pill_w, pill_h, 8.0 * s);
                    fill_p(cr);

                    if win.active || hovered {
                        rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.88);
                        lw(cr, (1.3 * s).max(1.2));
                    } else if win.minimized {
                        rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.62);
                        lw(cr, (1.1 * s).max(1.0));
                    } else {
                        rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.72);
                        lw(cr, 1.0);
                    }
                    stroke(cr);

                    let ind_w = if win.active {
                        (pill_w * 0.42).clamp(18.0 * s, 44.0 * s)
                    } else if win.minimized {
                        (14.0 * s).min(pill_w * 0.30)
                    } else {
                        (22.0 * s).min(pill_w * 0.32)
                    };
                    let ind_h = if win.active { 3.0 * s } else { 2.2 * s };
                    let ind_x = px + (pill_w - ind_w) * 0.5;
                    let ind_y = pill_y + pill_h - ind_h - 1.5 * s;
                    if win.minimized {
                        rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.85);
                        lw(cr, 1.2);
                        api.rounded_rect_path(cr, ind_x, ind_y - 0.5, ind_w, ind_h + 1.0, 1.5);
                        stroke(cr);
                    } else {
                        rgba(
                            cr,
                            theme.accent.r,
                            theme.accent.g,
                            theme.accent.b,
                            if win.active { 0.98 } else { 0.70 },
                        );
                        api.rounded_rect_path(cr, ind_x, ind_y, ind_w, ind_h, 1.5);
                        if let Some(fill) = api.fill {
                            fill(cr);
                        }
                    }
                }

                let icon_path = resolve_panel_icon_path(wp_api, &win.icon_stem, icon_sz as i32);
                let ix = if show_text {
                    px + 8.0 * s
                } else {
                    px + (pill_w - icon_sz) * 0.5
                };
                let iy = pill_y + (pill_h - icon_sz) * 0.5 - 1.0 * s;
                draw_icon_with_color(
                    api, wp_api, cr, &win.icon_stem, &icon_path, icon_color, ix, iy, icon_sz,
                );

                if show_text {
                    if let (Some(sel_font), Some(font_sz), Some(rgba), Some(mto), Some(show)) = (
                        api.select_font_face,
                        api.set_font_size,
                        api.set_source_rgba,
                        api.move_to,
                        api.show_text,
                    ) {
                        let max_chars =
                            (((pill_w - icon_sz - 20.0 * s) / (6.8 * s)).floor() as usize).max(4);
                        let label = truncate_chars(&win.title, max_chars);
                        sel_font(
                            cr,
                            c"Bes Sans Serif".as_ptr(),
                            CAIRO_FONT_SLANT_NORMAL,
                            if win.active {
                                CAIRO_FONT_WEIGHT_BOLD
                            } else {
                                CAIRO_FONT_WEIGHT_NORMAL
                            },
                        );
                        font_sz(cr, 11.2 * s);
                        rgba(cr, fg.r, fg.g, fg.b, if win.minimized { 0.72 } else { 0.96 });
                        mto(cr, ix + icon_sz + 6.0 * s, pill_y + pill_h * 0.5 + 3.5 * s);
                        if let Ok(c_lbl) = CString::new(label) {
                            show(cr, c_lbl.as_ptr());
                        }
                    }
                }
            }
        }
    } else {
        // Floating Dock (all 4 edges) or Vertical Taskbar (Left / Right): squircle icon tiles
        let max_slot = (if horiz { dim.dh } else { dim.dw } as f64 - 8.0 * s).max(24.0);
        let slot = (taskbar.icon_px as f64 + 6.0 * s).min(max_slot);
        let step = slot + 6.0 * s;
        let icon_draw = (slot - 10.0 * s).clamp(18.0, taskbar.icon_px as f64);
        let start_pos = if horiz {
            lx + lw_slot + 14.0 * s
        } else {
            ly + lh_slot + 14.0 * s
        };
        let limit_pos = if taskbar.mode == BES_MODE_DOCK {
            if horiz {
                dim.px as f64 + dim.dw as f64 - 10.0 * s
            } else {
                dim.py as f64 + dim.dh as f64 - 10.0 * s
            }
        } else {
            tray_top_bound
        };

        for (idx, win) in windows.iter().enumerate() {
            let pos = start_pos + (idx as f64) * step;
            if pos + slot > limit_pos + 1.0 {
                break;
            }
            let (rx, ry) = if horiz {
                (pos, dim.py as f64 + (dim.dh as f64 - slot) * 0.5)
            } else {
                (dim.px as f64 + (dim.dw as f64 - slot) * 0.5, pos)
            };
            let hovered = hover_window_dsurf == win.dsurf_id;
            window_rects.push((win.dsurf_id, rx, ry, rx + slot, ry + slot));

            if let (Some(rgba), Some(fill_p), Some(lw), Some(stroke)) = (
                api.set_source_rgba,
                api.fill_preserve,
                api.set_line_width,
                api.stroke,
            ) {
                if win.active || hovered {
                    rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.24);
                    api.rounded_rect_path(cr, rx, ry, slot, slot, 9.0 * s);
                    fill_p(cr);
                    rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.88);
                    lw(cr, (1.3 * s).max(1.2));
                    stroke(cr);
                } else if win.minimized {
                    rgba(cr, fg.r, fg.g, fg.b, 0.08);
                    api.rounded_rect_path(cr, rx, ry, slot, slot, 9.0 * s);
                    fill_p(cr);
                    rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.70);
                    lw(cr, (1.2 * s).max(1.1));
                    stroke(cr);
                }
            }

            let icon_path = resolve_panel_icon_path(wp_api, &win.icon_stem, icon_draw as i32);
            let ix = rx + (slot - icon_draw) * 0.5;
            let iy = ry + (slot - icon_draw) * 0.5 - (if horiz { 1.5 * s } else { 0.0 });
            draw_icon_with_color(
                api, wp_api, cr, &win.icon_stem, &icon_path, icon_color, ix, iy, icon_draw,
            );

            if let (Some(rgba), Some(fill), Some(stroke), Some(lw)) = (
                api.set_source_rgba,
                api.fill,
                api.stroke,
                api.set_line_width,
            ) {
                let ind_len = if win.active { 14.0 * s } else { 8.0 * s };
                let ind_th = 2.6 * s;
                if horiz {
                    let ix0 = rx + (slot - ind_len) * 0.5;
                    let iy0 = ry + slot - ind_th - 1.5 * s;
                    api.rounded_rect_path(cr, ix0, iy0, ind_len, ind_th, 1.3 * s);
                } else {
                    let ix0 = rx + 1.5 * s;
                    let iy0 = ry + (slot - ind_len) * 0.5;
                    api.rounded_rect_path(cr, ix0, iy0, ind_th, ind_len, 1.3 * s);
                }
                if win.minimized {
                    rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.90);
                    lw(cr, 1.2);
                    stroke(cr);
                } else {
                    rgba(
                        cr,
                        theme.accent.r,
                        theme.accent.g,
                        theme.accent.b,
                        if win.active { 0.98 } else { 0.72 },
                    );
                    fill(cr);
                }
            }
        }
    }
}
