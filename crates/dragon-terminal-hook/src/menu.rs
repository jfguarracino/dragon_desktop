//! High-contrast BesOS repaint for `weston-terminal`'s right-click rollout context menus.

use crate::draw::{surface_is_ok, with_surface_canvas};
use crate::palette::terminal_menu_palette;
use crate::state::HookState;
use dragon_common::cairo::{
    CAIRO_FONT_WEIGHT_BOLD, CAIRO_FONT_WEIGHT_NORMAL, CAIRO_OPERATOR_OVER, CAIRO_OPERATOR_SOURCE,
};
use std::ffi::CString;

/// Repaints `weston-terminal`'s `libtoytoolkit` right-click rollout menu using BesOS's
/// high-contrast rollout menu palette: black text on white in Light Mode, white text on
/// black in Dark Mode (with frosted translucency in Glass themes and WCAG teal hover pills).
pub(crate) unsafe fn draw_besos_terminal_menu(st: &mut HookState, slot_idx: usize) {
    let slot = st.slots[slot_idx];
    if slot.target.is_null()
        || !slot.has_menu_rect
        || st.menu_items.is_empty()
        || !surface_is_ok(&st.api, slot.target)
    {
        return;
    }

    st.reload_theme_if_needed();

    let (rx, ry, rw, rh) = slot.menu_rect;
    if rw < 30.0 || rh < 16.0 || slot.surf_w <= 0 || slot.surf_h <= 0 {
        return;
    }

    // Expand slightly over toytoolkit's 3px light-gray inner frame while staying inside surface bounds.
    let max_pad_r = (slot.surf_w as f64 - (rx + rw)).max(0.0);
    let max_pad_b = (slot.surf_h as f64 - (ry + rh)).max(0.0);
    let pad = 3.0_f64
        .min(rx.max(0.0))
        .min(ry.max(0.0))
        .min(max_pad_r)
        .min(max_pad_b);
    let ox = (rx - pad).max(0.0);
    let oy = (ry - pad).max(0.0);
    let ow = (rw + pad * 2.0).min(slot.surf_w as f64 - ox);
    let oh = (rh + pad * 2.0).min(slot.surf_h as f64 - oy);
    let rad = 8.0_f64.min(ow * 0.25).min(oh * 0.25);

    let api = st.api;
    let pal = terminal_menu_palette(st.theme.is_dark, st.theme.is_glass, st.theme.accent);
    let items = &st.menu_items;

    with_surface_canvas(&api, slot.target, |c| {
        if ox >= 2.0 && oy >= 2.0 {
            c.paint_12px_window_shadow((slot.surf_w, slot.surf_h), (ox, oy, ow, oh), rad);
        }
        if c.api.select_font_face.is_none()
            || c.api.set_font_size.is_none()
            || c.api.show_text.is_none()
        {
            return;
        }

        c.save();
        c.new_path();
        c.rounded_rect(ox, oy, ow, oh, rad);
        c.clip();

        c.set_op(CAIRO_OPERATOR_SOURCE);
        c.new_path();
        c.rounded_rect(ox, oy, ow, oh, rad);
        c.set_rgba(pal.bg, pal.bg_alpha);
        c.fill();

        c.set_op(CAIRO_OPERATOR_OVER);
        for item in items {
            if item.hovered && item.row_h >= 10.0 {
                c.new_path();
                c.rounded_rect(
                    ox + 4.0,
                    item.row_y + 1.0,
                    (ow - 8.0).max(4.0),
                    (item.row_h - 2.0).max(8.0),
                    5.0,
                );
                c.set_rgba(pal.hover_bg, 0.98);
                c.fill();
            }

            let fg = if item.hovered { pal.hover_fg } else { pal.fg };
            c.set_rgba(fg, 1.0);
            let weight = if item.hovered {
                CAIRO_FONT_WEIGHT_BOLD
            } else {
                CAIRO_FONT_WEIGHT_NORMAL
            };
            c.select_bes_font(weight, 12.0);
            c.move_to(item.x, item.y);
            if let Ok(c_lbl) = CString::new(item.label.as_str()) {
                c.show_text(&c_lbl);
            }
        }

        c.stroke_rounded_border((ox, oy, ow, oh), (rad - 0.5).max(0.0), pal.border, pal.border_alpha);
        c.restore();
    });
}
