//! High-contrast BesOS rollout context menu palette and Cairo renderers (desktop & dynamic/submenu).

use super::common::{draw_icon_cached, draw_icon_with_color, truncate_chars};
use crate::config::BesThemeState;
use crate::menu::{
    CtxMenuItem, CtxMenuLayout, CTX_HIT_APPEARANCE, CTX_HIT_DISPLAY, CTX_MENU_H, CTX_MENU_W,
    CTX_PAD_X, CTX_PAD_Y, CTX_ROW_GAP, CTX_ROW_H, DYN_CTX_PAD_X,
};
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::{
    CairoApi, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD, CAIRO_FONT_WEIGHT_NORMAL,
    CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER,
};
use dragon_common::config::{parse_hex_rgb, Rgb};
use dragon_common::icon_color::AronnaxIconColor;
use std::ffi::CString;
use std::path::Path;

/// High-contrast BesOS rollout/context menu palette:
/// pure black text on white in Light Mode, pure white text on black in Dark Mode,
/// with frosted translucency in Glass themes and WCAG-verified hover accents.
#[derive(Clone, Copy, Debug)]
pub struct RolloutMenuPalette {
    pub is_dark: bool,
    pub bg: Rgb,
    pub bg_alpha: f64,
    pub fg: Rgb,
    pub border: Rgb,
    pub border_alpha: f64,
    pub separator: Rgb,
    pub separator_alpha: f64,
    pub disabled_fg: Rgb,
    pub hover_bg: Rgb,
    pub hover_fg: Rgb,
}

pub fn rollout_menu_palette(theme: &BesThemeState) -> RolloutMenuPalette {
    let is_dark = theme.window_bg.luma() <= 140.0 || theme.menu_bg.luma() <= 140.0;
    let white = Rgb::new(1.0, 1.0, 1.0);
    let black = Rgb::new(0.0, 0.0, 0.0);
    if is_dark {
        RolloutMenuPalette {
            is_dark: true,
            bg: black,
            bg_alpha: if theme.is_glass { 0.92 } else { 0.99 },
            fg: white,
            border: if theme.is_glass {
                white
            } else {
                parse_hex_rgb("#525A65", theme.border)
            },
            border_alpha: if theme.is_glass { 0.30 } else { 0.96 },
            separator: parse_hex_rgb("#333A45", theme.border),
            separator_alpha: 0.90,
            disabled_fg: parse_hex_rgb("#9CA3AF", white),
            hover_bg: parse_hex_rgb("#00A896", theme.menu_accent),
            hover_fg: black,
        }
    } else {
        RolloutMenuPalette {
            is_dark: false,
            bg: white,
            bg_alpha: if theme.is_glass { 0.94 } else { 0.99 },
            fg: black,
            border: parse_hex_rgb("#8B92A6", theme.border),
            border_alpha: if theme.is_glass { 0.72 } else { 0.96 },
            separator: parse_hex_rgb("#CBD5E1", theme.border),
            separator_alpha: 0.90,
            disabled_fg: parse_hex_rgb("#64748B", black),
            hover_bg: parse_hex_rgb("#014D4E", theme.menu_accent),
            hover_fg: white,
        }
    }
}

/// Renders the Desktop Background Right-Click Rollout Menu linking directly to
/// **Appearance** (`bes-appearance`) and **Display Settings** (`bes-display`).
///
/// # Safety
/// `map` must point to a writable ARGB32 buffer of at least `stride * CTX_MENU_H` bytes,
/// and `api` must contain valid Cairo function pointers.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_desktop_ctx_menu_surface(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    map: *mut u8,
    stride: i32,
    theme: &BesThemeState,
    roll_progress: f64,
    roll_upward: bool,
    hover_idx: i32,
    kbd_selected_row: Option<usize>,
) {
    let (Some(cs_data), Some(c_create), Some(flush), Some(c_destroy), Some(s_destroy)) = (
        api.image_surface_create_for_data,
        api.create,
        api.surface_flush,
        api.destroy,
        api.surface_destroy,
    ) else {
        return;
    };

    let cs = cs_data(map, 0 /* ARGB32 */, CTX_MENU_W, CTX_MENU_H, stride);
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

        let p = roll_progress.clamp(0.18, 1.0);
        let vis_h = (CTX_MENU_H as f64 * p).max(20.0);
        let clip_y = if roll_upward {
            CTX_MENU_H as f64 - vis_h
        } else {
            0.0
        };

        save(cr);
        rect(cr, 0.0, clip_y, CTX_MENU_W as f64, vis_h);
        clip(cr);

        let pal = rollout_menu_palette(theme);
        rgba(cr, pal.bg.r, pal.bg.g, pal.bg.b, pal.bg_alpha);
        api.rounded_rect_path(cr, 1.0, 1.0, CTX_MENU_W as f64 - 2.0, CTX_MENU_H as f64 - 2.0, 12.0);
        fill(cr);

        rgba(cr, pal.border.r, pal.border.g, pal.border.b, pal.border_alpha);
        lw(cr, 1.2);
        api.rounded_rect_path(cr, 1.0, 1.0, CTX_MENU_W as f64 - 2.0, CTX_MENU_H as f64 - 2.0, 12.0);
        stroke(cr);

        let icon_app = dragon_common::paths::resolve_icon_best("icon-appearance");
        let icon_disp = dragon_common::paths::resolve_icon_best("icon-display");
        let items: [(i32, &str, &str, &str); 2] = [
            (
                CTX_HIT_APPEARANCE,
                "Appearance",
                "Light/Dark theme & wallpaper",
                icon_app.as_str(),
            ),
            (
                CTX_HIT_DISPLAY,
                "Display Settings",
                "Monitors, resolution & layout",
                icon_disp.as_str(),
            ),
        ];

        let row_x = CTX_PAD_X as f64;
        let row_w = (CTX_MENU_W - CTX_PAD_X * 2) as f64;

        for (idx, (hit_id, title, subtitle, icon_path)) in items.iter().enumerate() {
            let ry = (CTX_PAD_Y + (idx as i32) * (CTX_ROW_H + CTX_ROW_GAP)) as f64;
            let hovered = hover_idx == *hit_id || kbd_selected_row == Some(idx);

            if hovered {
                rgba(cr, pal.hover_bg.r, pal.hover_bg.g, pal.hover_bg.b, 0.96);
                api.rounded_rect_path(cr, row_x, ry, row_w, CTX_ROW_H as f64, 8.0);
                fill(cr);
            }

            draw_icon_cached(api, wp_api, cr, icon_path, row_x + 8.0, ry + 8.0, 28.0);

            let tfg = if hovered { pal.hover_fg } else { pal.fg };
            sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
            font_sz(cr, 12.0);
            rgba(cr, tfg.r, tfg.g, tfg.b, 1.0);
            mto(cr, row_x + 44.0, ry + 19.0);
            if let Ok(ct) = CString::new(*title) {
                show(cr, ct.as_ptr());
            }

            sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_NORMAL);
            font_sz(cr, 9.8);
            rgba(cr, tfg.r, tfg.g, tfg.b, 0.78);
            mto(cr, row_x + 44.0, ry + 34.0);
            if let Ok(cs_txt) = CString::new(*subtitle) {
                show(cr, cs_txt.as_ptr());
            }

            if idx == 0 {
                let div_y = ry + CTX_ROW_H as f64 + (CTX_ROW_GAP as f64 * 0.5);
                rgba(cr, pal.separator.r, pal.separator.g, pal.separator.b, pal.separator_alpha);
                lw(cr, 1.0);
                mto(cr, row_x + 8.0, div_y);
                lto(cr, row_x + row_w - 8.0, div_y);
                stroke(cr);
            }
        }

        restore(cr);
    }

    flush(cs);
    c_destroy(cr);
    s_destroy(cs);
}

/// Renders a generalized dynamic BesOS Rollout Context Menu (or cascading submenu)
/// into a shared-memory ARGB32 pixel buffer.
///
/// # Safety
/// `map` must point to a writable ARGB32 buffer of at least `stride * layout.height` bytes,
/// and `api` must contain valid Cairo function pointers.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_dynamic_ctx_menu_surface(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    map: *mut u8,
    stride: i32,
    theme: &BesThemeState,
    icon_color: AronnaxIconColor,
    layout: &CtxMenuLayout,
    items: &[CtxMenuItem],
    roll_progress: f64,
    roll_upward: bool,
    hover_idx: i32,
    kbd_selected_row: Option<usize>,
) {
    let (Some(cs_data), Some(c_create), Some(flush), Some(c_destroy), Some(s_destroy)) = (
        api.image_surface_create_for_data,
        api.create,
        api.surface_flush,
        api.destroy,
        api.surface_destroy,
    ) else {
        return;
    };

    let cs = cs_data(map, 0 /* ARGB32 */, layout.width, layout.height, stride);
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

        let p = roll_progress.clamp(0.18, 1.0);
        let vis_h = (layout.height as f64 * p).max(20.0);
        let clip_y = if roll_upward {
            layout.height as f64 - vis_h
        } else {
            0.0
        };

        save(cr);
        rect(cr, 0.0, clip_y, layout.width as f64, vis_h);
        clip(cr);

        let pal = rollout_menu_palette(theme);
        rgba(cr, pal.bg.r, pal.bg.g, pal.bg.b, pal.bg_alpha);
        api.rounded_rect_path(cr, 1.0, 1.0, layout.width as f64 - 2.0, layout.height as f64 - 2.0, 10.0);
        fill(cr);

        rgba(cr, pal.border.r, pal.border.g, pal.border.b, pal.border_alpha);
        lw(cr, 1.2);
        api.rounded_rect_path(cr, 1.0, 1.0, layout.width as f64 - 2.0, layout.height as f64 - 2.0, 10.0);
        stroke(cr);

        let row_x = DYN_CTX_PAD_X as f64;
        let row_w = (layout.width - DYN_CTX_PAD_X * 2) as f64;

        rgba(cr, pal.separator.r, pal.separator.g, pal.separator.b, pal.separator_alpha);
        lw(cr, 1.0);
        for &sy in &layout.separator_ys {
            mto(cr, row_x + 8.0, sy as f64 + 0.5);
            lto(cr, row_x + row_w - 8.0, sy as f64 + 0.5);
            stroke(cr);
        }

        for (idx, item) in items.iter().enumerate() {
            let Some(&(ry_i, rh_i)) = layout.row_rects.get(idx) else {
                continue;
            };
            let ry = ry_i as f64;
            let rh = rh_i as f64;
            let hovered = item.enabled && (hover_idx == idx as i32 || kbd_selected_row == Some(idx));

            if hovered {
                rgba(cr, pal.hover_bg.r, pal.hover_bg.g, pal.hover_bg.b, 0.96);
                api.rounded_rect_path(cr, row_x, ry, row_w, rh, 7.0);
                fill(cr);
            }

            if let Some(ref icon_png) = item.icon_png {
                let stem = Path::new(icon_png.as_str())
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                draw_icon_with_color(
                    api, wp_api, cr, stem, icon_png, icon_color, row_x + 8.0, ry + (rh - 18.0) * 0.5,
                    18.0,
                );
            }

            let (tfg, alpha) = if !item.enabled {
                (pal.disabled_fg, 0.95)
            } else if hovered {
                (pal.hover_fg, 1.0)
            } else {
                (pal.fg, 1.0)
            };
            sel_font(
                cr,
                c"Bes Sans Serif".as_ptr(),
                CAIRO_FONT_SLANT_NORMAL,
                if hovered {
                    CAIRO_FONT_WEIGHT_BOLD
                } else {
                    CAIRO_FONT_WEIGHT_NORMAL
                },
            );
            font_sz(cr, 11.5);
            rgba(cr, tfg.r, tfg.g, tfg.b, alpha);
            mto(cr, row_x + 32.0, ry + rh * 0.65);
            if let Ok(c_lbl) = CString::new(truncate_chars(&item.label, 28)) {
                show(cr, c_lbl.as_ptr());
            }

            if item.has_submenu {
                let ax = row_x + row_w - 14.0;
                let ay = ry + rh * 0.5;
                rgba(cr, tfg.r, tfg.g, tfg.b, alpha * 0.90);
                mto(cr, ax - 3.0, ay - 4.0);
                lto(cr, ax + 3.0, ay);
                lto(cr, ax - 3.0, ay + 4.0);
                fill(cr);
            }
        }

        restore(cr);
    }

    flush(cs);
    c_destroy(cr);
    s_destroy(cs);
}
