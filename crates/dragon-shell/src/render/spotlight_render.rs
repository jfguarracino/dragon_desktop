//! Centered opt-in Dragon Spotlight Cairo renderer.

use super::common::{draw_icon_with_color, resolve_app_icon_path, truncate_chars};
use crate::config::BesThemeState;
use crate::spotlight::{
    SpotlightHit, SPOTLIGHT_CLEAR_X, SPOTLIGHT_H, SPOTLIGHT_INPUT_H, SPOTLIGHT_INPUT_W,
    SPOTLIGHT_INPUT_X, SPOTLIGHT_INPUT_Y, SPOTLIGHT_LIST_Y, SPOTLIGHT_MAX_ROWS, SPOTLIGHT_RADIUS,
    SPOTLIGHT_ROW_H, SPOTLIGHT_ROW_STEP, SPOTLIGHT_W,
};
use crate::wallpaper::{paint_frosted_backdrop, WallpaperImageApi};
use dragon_common::cairo::{
    CairoApi, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD, CAIRO_FONT_WEIGHT_NORMAL,
    CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER,
};
use dragon_common::icon_color::AronnaxIconColor;
use dragon_common::menu_catalog::MenuAppEntry;
use std::f64::consts::PI;
use std::ffi::CString;

/// Renders the centered Dragon Spotlight card into an ARGB32 shared-memory pixel buffer.
///
/// # Safety
/// `map` must point to a writable ARGB32 buffer of at least `stride * SPOTLIGHT_H` bytes.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_spotlight_surface(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    map: *mut u8,
    stride: i32,
    theme: &BesThemeState,
    icon_color: AronnaxIconColor,
    query: &str,
    entries: &[MenuAppEntry],
    scroll_offset: usize,
    selected_row: usize,
    hover: SpotlightHit,
    screen_origin: (i32, i32),
) {
    let (Some(cs_data), Some(c_create), Some(c_destroy), Some(s_destroy), Some(flush)) = (
        api.image_surface_create_for_data,
        api.create,
        api.destroy,
        api.surface_destroy,
        api.surface_flush,
    ) else {
        return;
    };
    let cs = cs_data(map, 0 /* ARGB32 */, SPOTLIGHT_W, SPOTLIGHT_H, stride);
    if cs.is_null() {
        return;
    }
    let cr = c_create(cs);
    if cr.is_null() {
        s_destroy(cs);
        return;
    }

    if let (
        Some(set_op),
        Some(paint),
        Some(rgba),
        Some(fill),
        Some(lw),
        Some(stroke),
        Some(arc),
        Some(mto),
        Some(lto),
        Some(sel_font),
        Some(font_sz),
        Some(show),
    ) = (
        api.set_operator,
        api.paint,
        api.set_source_rgba,
        api.fill,
        api.set_line_width,
        api.stroke,
        api.arc,
        api.move_to,
        api.line_to,
        api.select_font_face,
        api.set_font_size,
        api.show_text,
    ) {
        set_op(cr, CAIRO_OPERATOR_CLEAR);
        paint(cr);
        set_op(cr, CAIRO_OPERATOR_OVER);

        let is_light = theme.menu_bg.luma() > 140.0;
        let main_fg = theme.menu_bg.contrasting_fg();
        let acc_fg = theme.menu_accent.contrasting_fg();

        // Ambient shadow & 16px-rounded floating Spotlight card (frosted backdrop in Glass mode).
        rgba(cr, 0.0, 0.0, 0.0, if is_light { 0.11 } else { 0.30 });
        api.rounded_rect_path(
            cr,
            0.5,
            2.0,
            SPOTLIGHT_W as f64 - 1.0,
            SPOTLIGHT_H as f64 - 2.0,
            SPOTLIGHT_RADIUS + 0.5,
        );
        fill(cr);

        if theme.is_glass {
            paint_frosted_backdrop(
                api,
                wp_api,
                cr,
                1.5,
                1.5,
                SPOTLIGHT_W as f64 - 3.0,
                SPOTLIGHT_H as f64 - 3.0,
                SPOTLIGHT_RADIUS,
                screen_origin.0 as f64 + 1.5,
                screen_origin.1 as f64 + 1.5,
                theme.menu_bg,
                0.78,
                (1.0, 1.0, 1.0, if is_light { 0.70 } else { 0.26 }),
                if is_light { 0.74 } else { 0.22 },
            );
        } else {
            rgba(cr, theme.menu_bg.r, theme.menu_bg.g, theme.menu_bg.b, 0.98);
            api.rounded_rect_path(
                cr,
                1.5,
                1.5,
                SPOTLIGHT_W as f64 - 3.0,
                SPOTLIGHT_H as f64 - 3.0,
                SPOTLIGHT_RADIUS,
            );
            fill(cr);

            rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.90);
            lw(cr, 1.1);
            api.rounded_rect_path(
                cr,
                1.5,
                1.5,
                SPOTLIGHT_W as f64 - 3.0,
                SPOTLIGHT_H as f64 - 3.0,
                SPOTLIGHT_RADIUS,
            );
            stroke(cr);

            rgba(cr, 1.0, 1.0, 1.0, if is_light { 0.70 } else { 0.14 });
            lw(cr, 1.0);
            mto(cr, SPOTLIGHT_RADIUS + 2.0, 2.5);
            lto(cr, SPOTLIGHT_W as f64 - SPOTLIGHT_RADIUS - 2.0, 2.5);
            stroke(cr);
        }

        // Prominent borderless search pill.
        let sx = SPOTLIGHT_INPUT_X as f64;
        let sy = SPOTLIGHT_INPUT_Y as f64;
        let sw = SPOTLIGHT_INPUT_W as f64;
        let sh = SPOTLIGHT_INPUT_H as f64;
        let sr = 14.0;
        if is_light {
            rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.06);
        } else {
            rgba(cr, 1.0, 1.0, 1.0, 0.08);
        }
        api.rounded_rect_path(cr, sx, sy, sw, sh, sr);
        fill(cr);

        rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.72);
        lw(cr, 1.5);
        api.rounded_rect_path(cr, sx + 0.5, sy + 0.5, sw - 1.0, sh - 1.0, sr - 0.5);
        stroke(cr);

        // Magnifying glass glyph.
        let mx = sx + 22.0;
        let my = sy + sh * 0.5 - 1.5;
        rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.92);
        lw(cr, 1.8);
        arc(cr, mx, my, 6.0, 0.0, 2.0 * PI);
        stroke(cr);
        mto(cr, mx + 4.4, my + 4.4);
        lto(cr, mx + 9.2, my + 9.2);
        stroke(cr);

        sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_NORMAL);
        font_sz(cr, 15.0);
        let input_txt = if query.is_empty() {
            rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.45);
            "Spotlight Search — apps & recent files...".to_string()
        } else {
            rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.98);
            format!("{}|", truncate_chars(query, 40))
        };
        mto(cr, sx + 42.0, sy + sh * 0.5 + 5.5);
        if let Ok(ct) = CString::new(input_txt) {
            show(cr, ct.as_ptr());
        }

        if !query.is_empty() {
            let cx = (SPOTLIGHT_CLEAR_X + 12) as f64;
            let cy = sy + sh * 0.5;
            if hover == SpotlightHit::Clear {
                rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.92);
                api.rounded_rect_path(cr, cx - 11.0, cy - 11.0, 22.0, 22.0, 11.0);
                fill(cr);
                rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.98);
            } else {
                rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.62);
            }
            lw(cr, 1.6);
            mto(cr, cx - 3.8, cy - 3.8);
            lto(cr, cx + 3.8, cy + 3.8);
            stroke(cr);
            mto(cr, cx + 3.8, cy - 3.8);
            lto(cr, cx - 3.8, cy + 3.8);
            stroke(cr);
        } else {
            let bx = sx + sw - 46.0;
            let by = sy + 12.0;
            rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.09);
            api.rounded_rect_path(cr, bx, by, 34.0, 22.0, 6.0);
            fill(cr);
            sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
            font_sz(cr, 9.5);
            rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.55);
            mto(cr, bx + 7.5, by + 14.5);
            show(cr, c"ESC".as_ptr());
        }

        // Hairline separator below search pill.
        rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.35);
        lw(cr, 1.0);
        mto(cr, 16.0, 68.0);
        lto(cr, SPOTLIGHT_W as f64 - 16.0, 68.0);
        stroke(cr);

        let start = scroll_offset.min(entries.len());
        let slice_end = (start + SPOTLIGHT_MAX_ROWS).min(entries.len());
        let visible = &entries[start..slice_end];

        if visible.is_empty() {
            sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_NORMAL);
            font_sz(cr, 12.5);
            rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.58);
            mto(cr, 28.0, SPOTLIGHT_LIST_Y as f64 + 34.0);
            show(cr, c"No matching applications or recent files".as_ptr());
        } else {
            let row_w = if entries.len() > SPOTLIGHT_MAX_ROWS {
                (SPOTLIGHT_W - 40) as f64
            } else {
                (SPOTLIGHT_W - 32) as f64
            };
            for (r, item) in visible.iter().enumerate() {
                let ry = SPOTLIGHT_LIST_Y as f64 + r as f64 * SPOTLIGHT_ROW_STEP as f64;
                let active = r == selected_row;
                let hovered = hover == SpotlightHit::Row(r);
                if active {
                    rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.95);
                    api.rounded_rect_path(cr, 16.0, ry, row_w, SPOTLIGHT_ROW_H as f64, 11.0);
                    fill(cr);
                } else if hovered {
                    if is_light {
                        rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.07);
                    } else {
                        rgba(cr, 1.0, 1.0, 1.0, 0.08);
                    }
                    api.rounded_rect_path(cr, 16.0, ry, row_w, SPOTLIGHT_ROW_H as f64, 11.0);
                    fill(cr);
                }

                let icon_path = resolve_app_icon_path(wp_api, item);
                draw_icon_with_color(
                    api, wp_api, cr, &item.icon_stem, &icon_path, icon_color, 26.0, ry + 8.0, 28.0,
                );

                let tfg = if active { acc_fg } else { main_fg };
                sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
                font_sz(cr, 12.5);
                rgba(cr, tfg.r, tfg.g, tfg.b, 0.98);
                mto(cr, 64.0, ry + 19.0);
                if let Ok(ct) = CString::new(truncate_chars(&item.title, 44)) {
                    show(cr, ct.as_ptr());
                }

                sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_NORMAL);
                font_sz(cr, 10.2);
                rgba(cr, tfg.r, tfg.g, tfg.b, 0.72);
                mto(cr, 64.0, ry + 34.0);
                if let Ok(cs_sub) = CString::new(truncate_chars(&item.subtitle, 54)) {
                    show(cr, cs_sub.as_ptr());
                }

                if active {
                    sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
                    font_sz(cr, 10.0);
                    rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.85);
                    mto(cr, 16.0 + row_w - 44.0, ry + 26.0);
                    show(cr, c"Enter".as_ptr());
                }
            }

            if entries.len() > SPOTLIGHT_MAX_ROWS {
                let track_x = SPOTLIGHT_W as f64 - 12.0;
                let track_y = SPOTLIGHT_LIST_Y as f64;
                let track_h = (SPOTLIGHT_MAX_ROWS as f64) * SPOTLIGHT_ROW_STEP as f64 - 4.0;
                rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.30);
                api.rounded_rect_path(cr, track_x, track_y, 4.0, track_h, 2.0);
                fill(cr);

                let max_scroll = entries.len().saturating_sub(SPOTLIGHT_MAX_ROWS).max(1) as f64;
                let thumb_h =
                    ((SPOTLIGHT_MAX_ROWS as f64 / entries.len() as f64) * track_h).max(24.0);
                let thumb_y =
                    track_y + (scroll_offset as f64 / max_scroll).min(1.0) * (track_h - thumb_h);
                rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.80);
                api.rounded_rect_path(cr, track_x, thumb_y, 4.0, thumb_h, 2.0);
                fill(cr);
            }
        }
    }

    flush(cs);
    c_destroy(cr);
    s_destroy(cs);
}
