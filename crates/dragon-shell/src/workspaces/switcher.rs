//! `Alt+Tab` Window Switcher HUD layout, hit-testing, and Cairo rendering.

use super::draw::{
    draw_icon_png, draw_text_line, is_dark_theme, measure_text_w, rounded_rect, truncate_chars,
};
use crate::config::BesThemeState;
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::{CairoApi, CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER};
use dragon_common::config::Rgb;
use dragon_common::window_layout::WindowSwitcherSnapshot;

pub const SW_CARD_W: f64 = 152.0;
pub const SW_CARD_H: f64 = 122.0;
pub const SW_CARD_GAP: f64 = 12.0;
pub const SW_MAX_VISIBLE: usize = 6;
pub const SW_HUD_H: i32 = 224;

/// Layout item for a single window card inside the `Alt+Tab` Window Switcher HUD.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwitcherItemRect {
    pub index: usize,
    pub dsurf_id: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Computed dimensions and visible scroll slice for the `Alt+Tab` Window Switcher HUD.
#[derive(Clone, Debug, PartialEq)]
pub struct SwitcherLayout {
    pub width: i32,
    pub height: i32,
    pub start_index: usize,
    pub end_index: usize,
    pub items: Vec<SwitcherItemRect>,
}

/// Computes the responsive centered `Alt+Tab` Window Switcher HUD geometry and visible slice.
pub fn compute_switcher_layout(
    snap: &WindowSwitcherSnapshot,
    max_screen_w: i32,
) -> SwitcherLayout {
    let total = snap.windows.len();
    if total == 0 {
        return SwitcherLayout {
            width: 360,
            height: SW_HUD_H,
            start_index: 0,
            end_index: 0,
            items: Vec::new(),
        };
    }
    let usable_w = (max_screen_w - 88).max(320) as f64;
    let max_fit = (((usable_w - 56.0 + SW_CARD_GAP) / (SW_CARD_W + SW_CARD_GAP)).floor() as usize)
        .clamp(1, SW_MAX_VISIBLE);
    let vis_count = total.min(max_fit);

    let sel = snap.selected_index.min(total - 1);
    let mut start = sel.saturating_sub(vis_count / 2);
    if start + vis_count > total {
        start = total - vis_count;
    }
    let end = start + vis_count;

    let has_overflow = total > vis_count;
    let side_pad = if has_overflow { 34.0 } else { 22.0 };
    let row_w =
        vis_count as f64 * SW_CARD_W + (vis_count.saturating_sub(1) as f64) * SW_CARD_GAP;
    let card_inner_w = (row_w + side_pad * 2.0).max(380.0);
    let outer_margin = 10.0;
    let width = (card_inner_w + outer_margin * 2.0).ceil() as i32;
    let height = SW_HUD_H;

    let start_x = outer_margin + (card_inner_w - row_w) * 0.5;
    let card_y = outer_margin + 42.0;

    let mut items = Vec::with_capacity(vis_count);
    for (slot, idx) in (start..end).enumerate() {
        let x = start_x + slot as f64 * (SW_CARD_W + SW_CARD_GAP);
        items.push(SwitcherItemRect {
            index: idx,
            dsurf_id: snap.windows[idx].dsurf_id,
            x,
            y: card_y,
            w: SW_CARD_W,
            h: SW_CARD_H,
        });
    }

    SwitcherLayout {
        width,
        height,
        start_index: start,
        end_index: end,
        items,
    }
}

/// Hit-tests local switcher surface coordinates `(lx, ly)` against the visible window cards.
pub fn hit_test_switcher(layout: &SwitcherLayout, lx: f64, ly: f64) -> Option<usize> {
    layout
        .items
        .iter()
        .find(|it| lx >= it.x && lx <= it.x + it.w && ly >= it.y && ly <= it.y + it.h)
        .map(|it| it.dsurf_id)
}

/// Renders the centered BesOS `Alt+Tab` Window Switcher HUD into an ARGB32 SHM buffer.
///
/// # Safety
/// `buf_data` must point to a writable ARGB32 buffer of at least `stride * layout.height` bytes,
/// and `api` must contain valid Cairo function pointers.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_window_switcher_surface(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    buf_data: *mut u8,
    stride: i32,
    layout: &SwitcherLayout,
    theme: &BesThemeState,
    snap: &WindowSwitcherSnapshot,
    hover_dsurf: usize,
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

    let surf = for_data(buf_data, 0 /* ARGB32 */, layout.width, layout.height, stride);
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

    let cx = 10.0;
    let cy = 8.0;
    let cw = (layout.width - 20) as f64;
    let ch = (layout.height - 18) as f64;

    let is_dark = is_dark_theme(theme);
    let bright_teal = Rgb::new(0.0, 168.0 / 255.0, 150.0 / 255.0);
    let acc = if is_dark { bright_teal } else { theme.accent };
    let (bg_r, bg_g, bg_b) = if is_dark { (0.16, 0.19, 0.23) } else { (0.92, 0.94, 0.96) };
    let (fg_r, fg_g, fg_b) = if is_dark { (0.96, 0.98, 1.0) } else { (0.10, 0.13, 0.18) };
    let (sub_r, sub_g, sub_b) = if is_dark { (0.72, 0.78, 0.85) } else { (0.32, 0.37, 0.45) };

    rounded_rect(api, cr, cx, cy + 4.0, cw, ch, 16.0);
    rgba(cr, 0.0, 0.0, 0.0, 0.36);
    fill(cr);

    rounded_rect(api, cr, cx, cy, cw, ch, 16.0);
    rgba(cr, bg_r, bg_g, bg_b, 0.96);
    fill(cr);

    rounded_rect(api, cr, cx + 0.75, cy + 0.75, cw - 1.5, ch - 1.5, 15.5);
    rgba(cr, acc.r, acc.g, acc.b, 0.88);
    lw(cr, 1.8);
    stroke(cr);

    let hdr = format!("Desktop {}  ·  Switch Window", snap.workspace + 1);
    draw_text_line(api, cr, &hdr, cx + 18.0, cy + 26.0, 13.5, true, fg_r, fg_g, fg_b, 1.0);

    let total = snap.windows.len();
    let sel_idx = snap.selected_index.min(total.saturating_sub(1));
    let counter = format!("{} / {}", sel_idx + 1, total.max(1));
    let cnt_w = measure_text_w(api, cr, &counter, 11.5, true);
    let pill_w = cnt_w + 16.0;
    let pill_x = cx + cw - 18.0 - pill_w;
    rounded_rect(api, cr, pill_x, cy + 11.0, pill_w, 20.0, 10.0);
    rgba(cr, acc.r, acc.g, acc.b, 0.92);
    fill(cr);
    draw_text_line(api, cr, &counter, pill_x + 8.0, cy + 24.8, 11.5, true, 1.0, 1.0, 1.0, 1.0);

    if layout.start_index > 0 {
        draw_text_line(api, cr, "◀", cx + 10.0, cy + 108.0, 14.0, true, acc.r, acc.g, acc.b, 0.92);
    }
    if layout.end_index < total {
        draw_text_line(
            api, cr, "▶", cx + cw - 22.0, cy + 108.0, 14.0, true, acc.r, acc.g, acc.b, 0.92,
        );
    }

    for item in &layout.items {
        let Some(win) = snap.windows.get(item.index) else {
            continue;
        };
        let is_sel = item.index == sel_idx;
        let is_hov = hover_dsurf != 0 && hover_dsurf == item.dsurf_id;

        if is_sel {
            rounded_rect(api, cr, item.x - 2.0, item.y - 2.0, item.w + 4.0, item.h + 4.0, 13.0);
            rgba(cr, acc.r, acc.g, acc.b, 0.24);
            fill(cr);
        }

        rounded_rect(api, cr, item.x, item.y, item.w, item.h, 11.0);
        if is_sel {
            if is_dark {
                rgba(cr, 0.22, 0.28, 0.34, 0.98);
            } else {
                rgba(cr, 1.0, 1.0, 1.0, 0.98);
            }
        } else if is_hov {
            if is_dark {
                rgba(cr, 0.21, 0.25, 0.30, 0.95);
            } else {
                rgba(cr, 0.96, 0.97, 0.99, 0.95);
            }
        } else if is_dark {
            rgba(cr, 0.19, 0.22, 0.27, 0.85);
        } else {
            rgba(cr, 0.86, 0.89, 0.93, 0.85);
        }
        fill(cr);

        rounded_rect(api, cr, item.x + 0.75, item.y + 0.75, item.w - 1.5, item.h - 1.5, 10.5);
        if is_sel {
            rgba(cr, acc.r, acc.g, acc.b, 0.98);
            lw(cr, 2.4);
        } else if is_hov {
            rgba(cr, acc.r, acc.g, acc.b, 0.55);
            lw(cr, 1.4);
        } else if is_dark {
            rgba(cr, 1.0, 1.0, 1.0, 0.12);
            lw(cr, 1.0);
        } else {
            rgba(cr, 0.0, 0.0, 0.0, 0.12);
            lw(cr, 1.0);
        }
        stroke(cr);

        let icon_sz = 46.0;
        let icon_x = item.x + (item.w - icon_sz) * 0.5;
        let icon_y = item.y + if win.minimized { 14.0 } else { 20.0 };
        draw_icon_png(api, wp_api, cr, &win.icon_stem, icon_x, icon_y, icon_sz);

        if win.minimized {
            let mtxt = "Minimized";
            let mw = measure_text_w(api, cr, mtxt, 9.2, true);
            let mpw = mw + 10.0;
            let mpx = item.x + (item.w - mpw) * 0.5;
            let mpy = item.y + 66.0;
            rounded_rect(api, cr, mpx, mpy, mpw, 15.0, 7.5);
            rgba(cr, acc.r, acc.g, acc.b, if is_sel { 0.88 } else { 0.30 });
            fill(cr);
            let (mr, mg, mb) = if is_sel { (1.0, 1.0, 1.0) } else { (fg_r, fg_g, fg_b) };
            draw_text_line(api, cr, mtxt, mpx + 5.0, mpy + 10.8, 9.2, true, mr, mg, mb, 0.95);
        }

        let lbl = truncate_chars(&win.title, 18);
        let tw = measure_text_w(api, cr, &lbl, 11.2, is_sel);
        draw_text_line(
            api,
            cr,
            &lbl,
            item.x + (item.w - tw) * 0.5,
            item.y + item.h - 14.0,
            11.2,
            is_sel,
            fg_r,
            fg_g,
            fg_b,
            if is_sel { 1.0 } else { 0.88 },
        );
    }

    let sel_title = snap
        .windows
        .get(sel_idx)
        .map(|w| {
            if w.minimized {
                format!("{} (Minimized)", w.title)
            } else {
                w.title.clone()
            }
        })
        .unwrap_or_default();
    let max_title_ch = ((cw * 0.48) / 6.5).max(16.0) as usize;
    let footer_title = truncate_chars(&sel_title, max_title_ch);
    draw_text_line(
        api,
        cr,
        &footer_title,
        cx + 18.0,
        cy + ch - 13.0,
        11.5,
        true,
        fg_r,
        fg_g,
        fg_b,
        0.95,
    );

    let hint = "Tab / Arrows / Scroll  ·  Release Alt to switch  ·  Esc";
    let hw = measure_text_w(api, cr, hint, 10.5, false);
    if cw - hw - 36.0 > measure_text_w(api, cr, &footer_title, 11.5, true) + 12.0 {
        draw_text_line(
            api,
            cr,
            hint,
            cx + cw - 18.0 - hw,
            cy + ch - 13.0,
            10.5,
            false,
            sub_r,
            sub_g,
            sub_b,
            0.88,
        );
    }

    c_destroy(cr);
    s_flush(surf);
    s_destroy(surf);
}
