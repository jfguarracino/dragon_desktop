//! Terminal window frame layout, 12px outer silhouette, ghost controls, and corner touchups.

use crate::draw::{surface_is_ok, with_surface_canvas, Canvas};
use crate::palette::{control_colors, TermTheme};
use crate::state::{FrameLayout, HookState, WestonBtnRect};
use dragon_common::cairo::{
    CAIRO_FILL_RULE_EVEN_ODD, CAIRO_FONT_WEIGHT_BOLD, CAIRO_OPERATOR_OVER, CAIRO_OPERATOR_SOURCE,
};
use std::ffi::{c_void, CString};

/// Computes continuous BesOS 12px outer frame & inner client geometry from Weston button boxes.
pub fn compute_frame_layout(
    surf_w: i32,
    surf_h: i32,
    client_w: i32,
    sorted_btns: &[WestonBtnRect],
) -> Option<FrameLayout> {
    if surf_w < 160 || surf_h < 90 || sorted_btns.is_empty() {
        return None;
    }
    let close_b = sorted_btns[sorted_btns.len() - 1];
    // Maximized libtoytoolkit surfaces span the full surface width with zero shadow margin.
    let is_maximized_surface = client_w > 0 && client_w >= surf_w;
    let mut margin = if is_maximized_surface {
        0
    } else {
        (close_b.y.round() as i32 - 6).max(0)
    };
    if margin > 48 {
        margin = 32;
    }

    let (fx, fy) = (margin, margin);
    let (fw, fh) = (surf_w - 2 * margin, surf_h - 2 * margin);
    if fw < 80 || fh < 60 {
        return None;
    }

    let mut header_h = (close_b.y + close_b.h + 5.0).round() as i32 - fy;
    if !(22..=48).contains(&header_h) {
        header_h = 27;
    }

    let side_b = if margin == 0 && client_w == surf_w { 0 } else { 6 };
    let (cx, cy) = (fx + side_b, fy + header_h);
    let (cw, ch) = (fw - 2 * side_b, fh - header_h - side_b);
    if cw <= 20 || ch <= 20 {
        return None;
    }

    let rad = if margin > 0 { 12.0 } else { 0.0 };
    let inner_rad = (rad - side_b as f64).max(0.0);

    Some(FrameLayout {
        fx,
        fy,
        fw,
        fh,
        side_b,
        header_h,
        cx,
        cy,
        cw,
        ch,
        rad,
        inner_rad,
    })
}

/// Sorts detected Weston frame buttons strictly left-to-right.
pub fn sort_buttons_lr(btns: &[WestonBtnRect]) -> Vec<WestonBtnRect> {
    let mut out = btns.to_vec();
    out.sort_by(|a, b| a.x.total_cmp(&b.x));
    out
}

unsafe fn draw_ghost_control(
    c: &Canvas<'_>,
    b: WestonBtnRect,
    kind: usize,
    hovered: bool,
    theme: &TermTheme,
) {
    let cx = b.x + b.w * 0.5;
    let cy = b.y + b.h * 0.5;
    let (sw, sh) = (22.0, 20.0);
    let (bg, bg_alpha, fg) = control_colors(kind, hovered, theme.is_dark, theme.accent);

    c.save();
    if bg_alpha > 0.0 {
        c.new_path();
        c.rounded_rect(cx - sw * 0.5, cy - sh * 0.5, sw, sh, 10.0);
        c.set_rgba(bg, bg_alpha);
        c.fill();
    }

    c.set_rgba(fg, 1.0);
    c.set_line_width(1.6);
    c.set_round_caps();
    c.new_path();
    if kind == 2 {
        c.move_to(cx - 3.6, cy - 3.6);
        c.line_to(cx + 3.6, cy + 3.6);
        c.move_to(cx + 3.6, cy - 3.6);
        c.line_to(cx - 3.6, cy + 3.6);
    } else if kind == 1 {
        c.rounded_rect(cx - 4.0, cy - 4.0, 8.0, 8.0, 1.2);
    } else {
        c.move_to(cx - 4.2, cy + 0.5);
        c.line_to(cx + 4.2, cy + 0.5);
    }
    c.stroke();
    c.restore();
}

unsafe fn draw_header_emblem_and_title(
    c: &Canvas<'_>,
    layout: FrameLayout,
    theme: &TermTheme,
    last_title: &str,
    first_btn_x: f64,
) {
    let (fx, fy, fw) = (layout.fx as f64, layout.fy as f64, layout.fw as f64);
    let bx = fx + 12.0;
    let by = fy + (layout.header_h as f64 - 14.0) * 0.5;

    c.new_path();
    c.rounded_rect(bx, by, 16.0, 14.0, 3.5);
    c.set_rgba(theme.accent, 0.95);
    c.fill();

    c.set_rgba(theme.accent.contrasting_fg(), 1.0);
    c.set_line_width(1.5);
    c.set_round_caps();
    c.new_path();
    c.move_to(bx + 4.0, by + 4.5);
    c.line_to(bx + 7.2, by + 7.0);
    c.line_to(bx + 4.0, by + 9.5);
    c.move_to(bx + 8.5, by + 9.5);
    c.line_to(bx + 12.0, by + 9.5);
    c.stroke();

    let raw_title = if last_title.is_empty() || last_title == "Wayland Terminal" {
        "BesOS Terminal"
    } else {
        last_title
    };
    let Ok(c_title) = CString::new(raw_title) else {
        return;
    };
    if c.api.show_text.is_none() || !c.select_bes_font(CAIRO_FONT_WEIGHT_BOLD, 12.0) {
        return;
    }
    let Some(text_w) = c.text_width(&c_title) else {
        return;
    };

    c.set_rgba(theme.header_bg.contrasting_fg(), 0.98);
    let max_title_x = first_btn_x - 12.0;
    let mut tx = bx + 24.0;
    if tx + text_w < max_title_x {
        let centered = fx + (fw - text_w) * 0.5;
        if centered > tx && centered + text_w < max_title_x {
            tx = centered;
        }
    }
    c.move_to(tx, fy + layout.header_h as f64 * 0.5 + 4.5);
    c.show_text(&c_title);
}

pub(crate) unsafe fn draw_besos_terminal_frame(st: &mut HookState, slot_idx: usize) {
    let slot = st.slots[slot_idx];
    if slot.target.is_null() || slot.n_btns < 1 || !surface_is_ok(&st.api, slot.target) {
        return;
    }

    st.reload_theme_if_needed();

    let sorted = sort_buttons_lr(&slot.btns[..slot.n_btns.min(4)]);
    let Some(layout) = compute_frame_layout(slot.surf_w, slot.surf_h, st.client_w, &sorted) else {
        return;
    };

    st.frame_valid = true;
    st.last_layout = layout;

    let api = st.api;
    let theme = st.theme;
    let last_title = st.last_title.as_str();
    let (fx, fy, fw, fh) = (layout.fx as f64, layout.fy as f64, layout.fw as f64, layout.fh as f64);
    let (cx, cy, cw, ch) = (layout.cx as f64, layout.cy as f64, layout.cw as f64, layout.ch as f64);

    with_surface_canvas(&api, slot.target, |c| {
        c.paint_12px_window_shadow((slot.surf_w, slot.surf_h), (fx, fy, fw, fh), layout.rad);

        c.save();
        c.new_path();
        c.rounded_rect(fx, fy, fw, fh, layout.rad);
        c.clip();

        c.set_op(CAIRO_OPERATOR_SOURCE);
        c.set_fill_rule(CAIRO_FILL_RULE_EVEN_ODD);
        c.new_path();
        c.rect(fx, fy, fw, fh);
        c.draw_client_cutout_reverse(cx, cy, cw, ch, layout.inner_rad);
        c.set_rgba(theme.header_bg, 1.0);
        c.fill();

        if layout.inner_rad > 0.5 {
            c.save();
            c.set_fill_rule(CAIRO_FILL_RULE_EVEN_ODD);
            c.new_path();
            c.rect(cx, cy, cw, ch);
            c.draw_client_cutout_reverse(cx, cy, cw, ch, layout.inner_rad);
            c.set_rgba(theme.header_bg, 1.0);
            c.fill();
            c.restore();
        }

        c.set_op(CAIRO_OPERATOR_OVER);
        c.set_rgba(theme.border, 0.90);
        c.set_line_width(1.0);
        c.new_path();
        c.move_to(fx + 1.0, cy - 0.5);
        c.line_to(fx + fw - 1.0, cy - 0.5);
        c.stroke();

        let border_rad = if layout.rad > 1.0 { layout.rad - 0.5 } else { 0.0 };
        c.stroke_rounded_border((fx, fy, fw, fh), border_rad, theme.border, 0.96);

        draw_header_emblem_and_title(c, layout, &theme, last_title, sorted[0].x);

        let n = sorted.len();
        for (i, b) in sorted.iter().enumerate() {
            let kind = if i == n - 1 {
                2
            } else if n >= 3 && i == 0 {
                0
            } else {
                1
            };
            let hovered = b.fill_gray > 0.92 || b.fill_gray < 0.80;
            draw_ghost_control(c, *b, kind, hovered, &theme);
        }

        c.restore();
    });
}

pub(crate) unsafe fn touchup_terminal_corners(
    st: &HookState,
    target: *mut c_void,
    surf_w: i32,
    surf_h: i32,
) {
    let l = st.last_layout;
    if !st.frame_valid || target.is_null() || l.fx + l.fw > surf_w || l.fy + l.fh > surf_h {
        return;
    }
    let rad = if l.fx > 0 { 12.0 } else { 0.0 };
    if rad <= 1.0 {
        return;
    }

    let api = st.api;
    let theme = st.theme;
    let (bx, by, bw, bh) = (l.fx as f64, l.fy as f64, l.fw as f64, l.fh as f64);
    let ir = (rad - l.side_b as f64).max(0.0);

    with_surface_canvas(&api, target, |c| {
        c.paint_12px_window_shadow((surf_w, surf_h), (bx, by, bw, bh), rad);

        c.save();
        c.new_path();
        c.rounded_rect(bx, by, bw, bh, rad);
        c.clip();

        c.set_op(CAIRO_OPERATOR_SOURCE);
        c.set_fill_rule(CAIRO_FILL_RULE_EVEN_ODD);
        c.new_path();
        c.rect(bx, by + l.header_h as f64, bw, bh - l.header_h as f64);
        c.draw_client_cutout_reverse(
            bx + l.side_b as f64,
            by + l.header_h as f64,
            bw - 2.0 * l.side_b as f64,
            bh - l.header_h as f64 - l.side_b as f64,
            ir,
        );
        c.set_rgba(theme.header_bg, 1.0);
        c.fill();

        c.set_op(CAIRO_OPERATOR_OVER);
        c.stroke_rounded_border((bx, by, bw, bh), rad - 0.5, theme.border, 0.96);
        c.restore();
    });
}
