//! BesOS Rollout Start Menu surface renderer (frame, header, app list rows, scrollbar).

use super::common::{draw_icon_cached, draw_icon_with_color, resolve_app_icon_path, truncate_chars};
use super::rollout_panes::{draw_rollout_categories_pane, draw_rollout_search_bar};
use crate::config::{BesThemeState, BES_POS_BOTTOM};
use crate::menu::{
    MenuFocusPane, FOOTER_Y, HIT_OPEN_BES_STORE, LEFT_PANE_W, LIST_START_Y, MAX_VISIBLE_ROWS,
    MENU_H, MENU_RADIUS, MENU_W, ROW_H, ROW_STEP_Y,
};
use crate::wallpaper::{paint_frosted_backdrop, WallpaperImageApi};
use dragon_common::cairo::{
    CairoApi, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD, CAIRO_FONT_WEIGHT_NORMAL,
    CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER,
};
use dragon_common::icon_color::AronnaxIconColor;
use dragon_common::menu_catalog::{MenuAppEntry, MenuCategory};
use std::ffi::CString;

/// Renders the BesOS Start / Application rollout menu surface into a shared-memory pixel buffer.
///
/// # Safety
/// `map` must point to a writable ARGB32 buffer of at least `stride * MENU_H` bytes.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_rollout_menu_surface(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    map: *mut u8,
    stride: i32,
    theme: &BesThemeState,
    icon_color: AronnaxIconColor,
    taskbar_pos: i32,
    roll_progress: f64,
    hover_idx: i32,
    selected_cat: MenuCategory,
    search_query: &str,
    entries: &[MenuAppEntry],
    scroll_offset: usize,
    kbd_selected_row: Option<usize>,
    focus_pane: MenuFocusPane,
    search_focused: bool,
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
    let cs = cs_data(map, 0 /* ARGB32 */, MENU_W, MENU_H, stride);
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
        Some(save),
        Some(restore),
        Some(rect),
        Some(clip),
        Some(rgba),
        Some(fill),
        Some(lw),
        Some(stroke),
        Some(mto),
        Some(lto),
        Some(sel_font),
        Some(font_sz),
        Some(show),
    ) = (
        api.set_operator,
        api.paint,
        api.save,
        api.restore,
        api.rectangle,
        api.clip,
        api.set_source_rgba,
        api.fill,
        api.set_line_width,
        api.stroke,
        api.move_to,
        api.line_to,
        api.select_font_face,
        api.set_font_size,
        api.show_text,
    ) {
        set_op(cr, CAIRO_OPERATOR_CLEAR);
        paint(cr);
        set_op(cr, CAIRO_OPERATOR_OVER);

        let p = roll_progress.clamp(0.15, 1.0);
        let vis_h = MENU_H as f64 * p;
        let clip_y = if taskbar_pos == BES_POS_BOTTOM {
            MENU_H as f64 - vis_h
        } else {
            0.0
        };

        save(cr);
        rect(cr, 0.0, clip_y, MENU_W as f64, vis_h);
        clip(cr);

        // Unified 16px-rounded floating sheet with optional zero-GPU frosted backdrop in Glass mode.
        let is_light = theme.menu_bg.luma() > 140.0;
        rgba(cr, 0.0, 0.0, 0.0, if is_light { 0.08 } else { 0.24 });
        api.rounded_rect_path(
            cr,
            0.5,
            1.5,
            MENU_W as f64 - 1.0,
            MENU_H as f64 - 1.5,
            MENU_RADIUS + 0.5,
        );
        fill(cr);

        if theme.is_glass {
            let rim_a = if is_light { 0.68 } else { 0.24 };
            let spec_a = if is_light { 0.72 } else { 0.22 };
            paint_frosted_backdrop(
                api,
                wp_api,
                cr,
                1.5,
                1.5,
                MENU_W as f64 - 3.0,
                MENU_H as f64 - 3.0,
                MENU_RADIUS,
                screen_origin.0 as f64 + 1.5,
                screen_origin.1 as f64 + 1.5,
                theme.menu_bg,
                0.76,
                (1.0, 1.0, 1.0, rim_a),
                spec_a,
            );
        } else {
            rgba(cr, theme.menu_bg.r, theme.menu_bg.g, theme.menu_bg.b, 0.98);
            api.rounded_rect_path(cr, 1.5, 1.5, MENU_W as f64 - 3.0, MENU_H as f64 - 3.0, MENU_RADIUS);
            fill(cr);

            rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.88);
            lw(cr, 1.0);
            api.rounded_rect_path(cr, 1.5, 1.5, MENU_W as f64 - 3.0, MENU_H as f64 - 3.0, MENU_RADIUS);
            stroke(cr);

            rgba(cr, 1.0, 1.0, 1.0, if is_light { 0.65 } else { 0.12 });
            lw(cr, 1.0);
            mto(cr, MENU_RADIUS + 2.0, 2.5);
            lto(cr, MENU_W as f64 - MENU_RADIUS - 2.0, 2.5);
            stroke(cr);
        }

        let main_fg = theme.menu_bg.contrasting_fg();
        // Gentle tonal category rail recess instead of stark two-box gray/white split.
        if is_light {
            rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.032);
        } else {
            rgba(cr, 1.0, 1.0, 1.0, 0.036);
        }
        api.rounded_rect_path(
            cr,
            12.0,
            60.0,
            (LEFT_PANE_W - 18) as f64,
            (FOOTER_Y - 68) as f64,
            12.0,
        );
        fill(cr);

        draw_rollout_categories_pane(api, wp_api, cr, theme, selected_cat, hover_idx, focus_pane);
        draw_rollout_search_bar(api, cr, theme, search_query, hover_idx, search_focused);

        let acc_fg = theme.menu_accent.contrasting_fg();
        let right_x = (LEFT_PANE_W + 14) as f64;

        sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
        rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.95);
        font_sz(cr, 11.2);
        let section_hdr = if search_query.trim().is_empty() {
            format!("{} ({})", selected_cat.label(), entries.len())
        } else {
            format!("Search Results ({})", entries.len())
        };
        mto(cr, right_x + 4.0, 72.0);
        if let Ok(chdr) = CString::new(section_hdr) {
            show(cr, chdr.as_ptr());
        }

        rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.35);
        lw(cr, 1.0);
        mto(cr, right_x + 4.0, 79.0);
        lto(cr, MENU_W as f64 - 16.0, 79.0);
        stroke(cr);

        let start = scroll_offset.min(entries.len());
        let slice_end = (start + MAX_VISIBLE_ROWS).min(entries.len());
        let visible = &entries[start..slice_end];

        if visible.is_empty() {
            sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_NORMAL);
            font_sz(cr, 11.5);
            rgba(cr, main_fg.r, main_fg.g, main_fg.b, 0.72);
            let msg = if !search_query.trim().is_empty() {
                "No matching applications or recent files"
            } else if selected_cat == MenuCategory::RecentFiles {
                "No recently opened files found yet"
            } else {
                "No apps installed in this category yet"
            };
            mto(cr, right_x + 4.0, LIST_START_Y as f64 + 26.0);
            if let Ok(cmsg) = CString::new(msg) {
                show(cr, cmsg.as_ptr());
            }

            if search_query.trim().is_empty() && selected_cat != MenuCategory::RecentFiles {
                let by = (LIST_START_Y + 52) as f64;
                let hovered = hover_idx == HIT_OPEN_BES_STORE || focus_pane == MenuFocusPane::Apps;
                if hovered {
                    rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.95);
                } else {
                    rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.35);
                }
                api.rounded_rect_path(cr, right_x, by, (MENU_W - LEFT_PANE_W - 24) as f64, ROW_H as f64, 8.0);
                fill(cr);
                if focus_pane == MenuFocusPane::Apps {
                    rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.85);
                    lw(cr, 1.4);
                    api.rounded_rect_path(
                        cr, right_x + 1.0, by + 1.0, (MENU_W - LEFT_PANE_W - 26) as f64,
                        ROW_H as f64 - 2.0, 7.0,
                    );
                    stroke(cr);
                }
                let store_icon = dragon_common::paths::resolve_icon_best("icon-bes-store");
                draw_icon_cached(api, wp_api, cr, &store_icon, right_x + 8.0, by + 5.0, 26.0);
                let tfg = if hovered { acc_fg } else { main_fg };
                rgba(cr, tfg.r, tfg.g, tfg.b, 0.96);
                sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
                font_sz(cr, 11.5);
                mto(cr, right_x + 42.0, by + 22.0);
                show(cr, c"Browse Bes Store to install apps...".as_ptr());
            }
        } else {
            let row_w = if entries.len() > MAX_VISIBLE_ROWS {
                (MENU_W - LEFT_PANE_W - 34) as f64
            } else {
                (MENU_W - LEFT_PANE_W - 28) as f64
            };
            for (r, item) in visible.iter().enumerate() {
                let ry = LIST_START_Y as f64 + r as f64 * ROW_STEP_Y as f64;
                let kbd_sel = focus_pane == MenuFocusPane::Apps && kbd_selected_row == Some(r);
                let hovered = hover_idx == r as i32 || kbd_sel;
                if hovered {
                    rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.94);
                    api.rounded_rect_path(cr, right_x, ry, row_w, ROW_H as f64, 10.0);
                    fill(cr);
                    if kbd_sel {
                        rgba(cr, acc_fg.r, acc_fg.g, acc_fg.b, 0.78);
                        lw(cr, 1.2);
                        api.rounded_rect_path(
                            cr, right_x + 1.0, ry + 1.0, row_w - 2.0, ROW_H as f64 - 2.0, 9.0,
                        );
                        stroke(cr);
                    }
                }

                let icon_path = resolve_app_icon_path(wp_api, item);
                draw_icon_with_color(
                    api, wp_api, cr, &item.icon_stem, &icon_path, icon_color, right_x + 7.0, ry + 5.0,
                    24.0,
                );

                let tfg = if hovered { acc_fg } else { main_fg };
                sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
                font_sz(cr, 11.5);
                rgba(cr, tfg.r, tfg.g, tfg.b, 0.98);
                mto(cr, right_x + 39.0, ry + 15.0);
                if let Ok(c_t) = CString::new(truncate_chars(&item.title, 32)) {
                    show(cr, c_t.as_ptr());
                }

                sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_NORMAL);
                font_sz(cr, 9.6);
                rgba(cr, tfg.r, tfg.g, tfg.b, 0.72);
                mto(cr, right_x + 39.0, ry + 28.0);
                if let Ok(c_s) = CString::new(truncate_chars(&item.subtitle, 38)) {
                    show(cr, c_s.as_ptr());
                }
            }

            if entries.len() > MAX_VISIBLE_ROWS {
                let track_x = MENU_W as f64 - 10.0;
                let track_y = LIST_START_Y as f64;
                let track_h = (MAX_VISIBLE_ROWS as f64) * ROW_STEP_Y as f64 - 4.0;
                rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.35);
                api.rounded_rect_path(cr, track_x, track_y, 4.0, track_h, 2.0);
                fill(cr);

                let max_scroll = entries.len().saturating_sub(MAX_VISIBLE_ROWS).max(1) as f64;
                let thumb_h = ((MAX_VISIBLE_ROWS as f64 / entries.len() as f64) * track_h).max(24.0);
                let thumb_y = track_y + (scroll_offset as f64 / max_scroll).min(1.0) * (track_h - thumb_h);
                rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.80);
                api.rounded_rect_path(cr, track_x, thumb_y, 4.0, thumb_h, 2.0);
                fill(cr);
            }
        }

        restore(cr);
    }

    flush(cs);
    c_destroy(cr);
    s_destroy(cs);
}
