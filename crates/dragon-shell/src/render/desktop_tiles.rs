//! Box-free desktop icon tiles, selection spotlight/underline, vector fallbacks, and drag-icon buffer.

use crate::config::BesThemeState;
use crate::desktop_items::{DesktopIconHint, DesktopItem};
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::{
    CairoApi, CairoTextExtents, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD,
    CAIRO_LINE_CAP_ROUND, CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER,
};
use dragon_common::config::Rgb;
use dragon_common::icon_color::{is_recolorable_icon_stem, AronnaxIconColor};
use std::f64::consts::PI;
use std::ffi::{c_void, CString};

/// Padding and pixel dimensions for the Wayland floating drag-icon surface (`wl_data_device::start_drag`).
pub const DRAG_ICON_PAD: i32 = 6;
pub const DRAG_ICON_W: i32 = 108;
pub const DRAG_ICON_H: i32 = 112;

/// Derives a crisp, high-contrast selection accent color tailored to the active
/// wallpaper luminance (`bg_luma`) so box-free selected desktop icons and labels
/// stay unmistakably legible across dark, light, and photographic wallpapers.
pub(crate) fn desktop_selection_accent(theme_accent: Rgb, bg_luma: f64) -> Rgb {
    if bg_luma <= 140.0 {
        if theme_accent.luma() < 155.0 {
            let max_c = theme_accent.r.max(theme_accent.g).max(theme_accent.b).max(0.01);
            let boost = (0.78 / max_c).clamp(1.0, 2.55);
            Rgb::new(
                (theme_accent.r * boost + 0.14).clamp(0.0, 1.0),
                (theme_accent.g * boost + 0.14).clamp(0.0, 1.0),
                (theme_accent.b * boost + 0.14).clamp(0.0, 1.0),
            )
        } else {
            theme_accent
        }
    } else if theme_accent.luma() > 95.0 {
        Rgb::new(
            (theme_accent.r * 0.52).clamp(0.0, 1.0),
            (theme_accent.g * 0.52).clamp(0.0, 1.0),
            (theme_accent.b * 0.52).clamp(0.0, 1.0),
        )
    } else {
        theme_accent
    }
}

/// Draws a soft, zero-rectangle circular spotlight aura centered behind a desktop icon.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_soft_icon_glow(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    color: Rgb,
    outer_r: f64,
    alpha_scale: f64,
) {
    let (Some(rgba), Some(nsub), Some(arc), Some(fill)) =
        (api.set_source_rgba, api.new_sub_path, api.arc, api.fill)
    else {
        return;
    };
    for (r_frac, a) in [
        (1.00, 0.028),
        (0.88, 0.034),
        (0.76, 0.040),
        (0.64, 0.046),
        (0.52, 0.050),
        (0.40, 0.052),
    ] {
        rgba(cr, color.r, color.g, color.b, (a * alpha_scale).min(0.65));
        nsub(cr);
        arc(cr, cx, cy, outer_r * r_frac, 0.0, 2.0 * PI);
        fill(cr);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_centered_text_styled(
    api: &CairoApi,
    cr: *mut c_void,
    fg: Rgb,
    shadow: (f64, f64, f64, f64),
    strong_shadow: bool,
    cx: f64,
    y: f64,
    text: &str,
) -> f64 {
    let Ok(c_txt) = CString::new(text) else {
        return 0.0;
    };
    let (Some(ext_fn), Some(rgba), Some(mto), Some(show)) =
        (api.text_extents, api.set_source_rgba, api.move_to, api.show_text)
    else {
        return 0.0;
    };
    let mut ext = CairoTextExtents::default();
    ext_fn(cr, c_txt.as_ptr(), &mut ext);
    let tx = cx - (ext.width * 0.5 + ext.x_bearing);

    rgba(cr, shadow.0, shadow.1, shadow.2, shadow.3);
    if strong_shadow {
        for (dx, dy) in [(-1.0, 1.0), (1.0, 1.0), (0.0, 1.5), (0.0, -0.7)] {
            mto(cr, tx + dx, y + dy);
            show(cr, c_txt.as_ptr());
        }
    } else {
        mto(cr, tx + 1.0, y + 1.0);
        show(cr, c_txt.as_ptr());
    }

    rgba(cr, fg.r, fg.g, fg.b, 0.99);
    mto(cr, tx, y);
    show(cr, c_txt.as_ptr());
    ext.width
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_vector_desktop_icon(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    y: f64,
    hint: DesktopIconHint,
    theme: &BesThemeState,
    icon_color: AronnaxIconColor,
    elevated: bool,
) {
    let (
        Some(save),
        Some(restore),
        Some(rgba),
        Some(fill),
        Some(fill_p),
        Some(lw),
        Some(stroke),
        Some(mto),
        Some(lto),
        Some(arc),
    ) = (
        api.save,
        api.restore,
        api.set_source_rgba,
        api.fill,
        api.fill_preserve,
        api.set_line_width,
        api.stroke,
        api.move_to,
        api.line_to,
        api.arc,
    )
    else {
        return;
    };
    save(cr);
    let sz = if elevated { 62.0 } else { 56.0 };
    let x0 = cx - sz * 0.5;
    let y0 = if elevated { y + 5.0 } else { y + 10.0 };
    match hint {
        DesktopIconHint::Folder => {
            let (light, dark) = if icon_color == AronnaxIconColor::Default {
                let pal = theme.accent_color.palette();
                let (l_hex, d_hex) = if theme.is_dark {
                    (pal.dark_hex, pal.mid_hex)
                } else {
                    (pal.mid_hex, pal.light_hex)
                };
                (
                    dragon_common::config::parse_hex_rgb(l_hex, theme.accent),
                    dragon_common::config::parse_hex_rgb(d_hex, theme.accent),
                )
            } else {
                let pal = icon_color.palette();
                (pal.light_rgb(), pal.dark_rgb())
            };
            rgba(cr, dark.r, dark.g, dark.b, 0.96);
            api.rounded_rect_path(cr, x0 + 3.0, y0 + 6.0, 22.0, 12.0, 4.0);
            fill(cr);
            rgba(cr, light.r, light.g, light.b, 0.98);
            api.rounded_rect_path(cr, x0 + 2.0, y0 + 13.0, sz - 4.0, sz - 18.0, 7.0);
            fill_p(cr);
            rgba(cr, dark.r, dark.g, dark.b, 0.85);
            lw(cr, 1.4);
            stroke(cr);
        }
        DesktopIconHint::ImageFile | DesktopIconHint::VideoFile => {
            let is_video = hint == DesktopIconHint::VideoFile;
            rgba(cr, 0.95, 0.97, 0.99, 0.96);
            api.rounded_rect_path(cr, x0 + 7.0, y0 + 2.0, sz - 14.0, sz - 4.0, 6.0);
            fill_p(cr);
            rgba(cr, 0.35, 0.42, 0.52, 0.90);
            lw(cr, 1.4);
            stroke(cr);
            if is_video {
                rgba(cr, 0.14, 0.22, 0.30, 0.96);
            } else {
                rgba(cr, 0.06, 0.52, 0.68, 0.92);
            }
            api.rounded_rect_path(cr, x0 + 11.0, y0 + 8.0, sz - 22.0, sz - 20.0, 4.0);
            fill(cr);
            if is_video {
                rgba(cr, 1.0, 1.0, 1.0, 0.96);
                mto(cr, cx - 5.0, y0 + 19.0);
                lto(cr, cx + 8.0, y0 + 26.0);
                lto(cr, cx - 5.0, y0 + 33.0);
                fill(cr);
            } else {
                rgba(cr, 1.0, 0.92, 0.55, 0.96);
                arc(cr, x0 + 20.0, y0 + 17.0, 4.0, 0.0, 2.0 * PI);
                fill(cr);
                rgba(cr, 0.95, 0.98, 0.99, 0.92);
                mto(cr, x0 + 13.0, y0 + 38.0);
                lto(cr, cx - 2.0, y0 + 24.0);
                lto(cr, cx + 6.0, y0 + 31.0);
                lto(cr, cx + 11.0, y0 + 26.0);
                lto(cr, x0 + sz - 13.0, y0 + 38.0);
                fill(cr);
            }
        }
        _ => {
            rgba(cr, 0.96, 0.97, 0.99, 0.97);
            api.rounded_rect_path(cr, x0 + 8.0, y0 + 2.0, sz - 16.0, sz - 4.0, 6.0);
            fill_p(cr);
            rgba(cr, 0.38, 0.45, 0.55, 0.88);
            lw(cr, 1.4);
            stroke(cr);
            rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.95);
            api.rounded_rect_path(cr, x0 + 14.0, y0 + 12.0, sz - 28.0, 5.0, 2.0);
            fill(cr);
            rgba(cr, 0.30, 0.36, 0.44, 0.72);
            lw(cr, 2.0);
            for (i, frac) in [0.95, 0.82, 0.90, 0.60].iter().enumerate() {
                let ly = y0 + 24.0 + i as f64 * 7.0;
                mto(cr, x0 + 14.0, ly);
                lto(cr, x0 + 14.0 + (sz - 28.0) * frac, ly);
                stroke(cr);
            }
        }
    }
    restore(cr);
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_desktop_item_tile(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    cr: *mut c_void,
    theme: &BesThemeState,
    bg_luma: f64,
    icon_color: AronnaxIconColor,
    item: &DesktopItem,
    selected: bool,
    elevated: bool,
    strong_label_shadow: bool,
) {
    let cx = item.x + item.w * 0.5;
    let is_lifted = selected || elevated;
    let sel_accent = desktop_selection_accent(theme.accent, bg_luma);

    // Selected desktop icons never draw an outer rectangle: instead they get a soft,
    // circular spotlight glow behind the lifted glyph and an accented label + underline.
    if selected {
        let glow_alpha = if bg_luma > 140.0 { 0.72 } else { 0.92 };
        draw_soft_icon_glow(api, cr, cx, item.y + 38.0, sel_accent, 37.0, glow_alpha);
    }

    let target = if is_lifted { 64.0 } else { 58.0 };
    let ix = cx - target * 0.5;
    let iy = if is_lifted {
        item.y + 6.0
    } else {
        item.y + 8.0 + (64.0 - target) * 0.5
    };

    let mut drew_icon = false;
    if is_recolorable_icon_stem(&item.icon_stem)
        && wp_api.draw_cached_recolored_svg(api, cr, &item.icon_stem, icon_color, ix, iy, target)
    {
        drew_icon = true;
    }
    if !drew_icon
        && !item.icon_primary.is_empty()
        && (wp_api.draw_cached_icon(api, cr, &item.icon_primary, ix, iy, target)
            || (!item.icon_fallback.is_empty()
                && wp_api.draw_cached_icon(api, cr, &item.icon_fallback, ix, iy, target)))
    {
        drew_icon = true;
    }

    if !drew_icon {
        draw_vector_desktop_icon(
            api, cr, cx, item.y, item.icon_hint, theme, icon_color, is_lifted,
        );
    }

    if let (Some(sel_font), Some(font_sz)) = (api.select_font_face, api.set_font_size) {
        sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
        font_sz(cr, 12.0);
        let (fg, shadow) = if selected {
            let sh = if bg_luma > 140.0 {
                (1.0, 1.0, 1.0, 0.72)
            } else {
                (0.0, 0.0, 0.0, 0.90)
            };
            (sel_accent, sh)
        } else if bg_luma > 140.0 {
            (Rgb::new(0.10, 0.12, 0.17), (1.0, 1.0, 1.0, 0.45))
        } else {
            (Rgb::new(0.97, 0.98, 0.99), (0.0, 0.0, 0.0, 0.85))
        };

        let mut max_w = draw_centered_text_styled(
            api, cr, fg, shadow, strong_label_shadow, cx, item.y + 82.0, &item.label1,
        );
        if let Some(ref l2) = item.label2 {
            let w2 = draw_centered_text_styled(
                api, cr, fg, shadow, strong_label_shadow, cx, item.y + 97.0, l2,
            );
            max_w = max_w.max(w2);
        }

        if selected {
            if let (
                Some(save),
                Some(restore),
                Some(rgba),
                Some(lw),
                Some(lcap),
                Some(mto),
                Some(lto),
                Some(stroke),
            ) = (
                api.save,
                api.restore,
                api.set_source_rgba,
                api.set_line_width,
                api.set_line_cap,
                api.move_to,
                api.line_to,
                api.stroke,
            ) {
                let uy = if item.label2.is_some() {
                    item.y + 102.5
                } else {
                    item.y + 87.5
                };
                let half_w = (max_w * 0.44).clamp(11.0, 24.0);
                save(cr);
                lcap(cr, CAIRO_LINE_CAP_ROUND);
                lw(cr, 2.6);
                rgba(cr, shadow.0, shadow.1, shadow.2, shadow.3 * 0.85);
                mto(cr, cx - half_w, uy + 1.0);
                lto(cr, cx + half_w, uy + 1.0);
                stroke(cr);
                rgba(cr, sel_accent.r, sel_accent.g, sel_accent.b, 0.96);
                mto(cr, cx - half_w, uy);
                lto(cr, cx + half_w, uy);
                stroke(cr);
                restore(cr);
            }
        }
    }
}

/// Renders a translucent elevated desktop icon tile into a `DRAG_ICON_W × DRAG_ICON_H` ARGB32
/// SHM buffer for native Wayland cross-window drag-and-drop (`wl_data_device::start_drag`).
///
/// # Safety
/// `map` must point to a writable ARGB32 buffer of at least `stride * DRAG_ICON_H` bytes.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_drag_icon_surface(
    api: &CairoApi,
    wp_api: &mut WallpaperImageApi,
    map: *mut u8,
    stride: i32,
    theme: &BesThemeState,
    icon_color: AronnaxIconColor,
    item: &DesktopItem,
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

    let cs = cs_data(map, 0 /* ARGB32 */, DRAG_ICON_W, DRAG_ICON_H, stride);
    if cs.is_null() {
        return;
    }
    let cr = c_create(cs);
    if cr.is_null() {
        s_destroy(cs);
        return;
    }

    if let (Some(set_op), Some(paint)) = (api.set_operator, api.paint) {
        set_op(cr, CAIRO_OPERATOR_CLEAR);
        paint(cr);
        set_op(cr, CAIRO_OPERATOR_OVER);
    }

    let mut tile = item.clone();
    tile.x = DRAG_ICON_PAD as f64;
    tile.y = DRAG_ICON_PAD as f64;

    let cx = tile.x + tile.w * 0.5;
    let cy = tile.y + 38.0;
    let glow_accent = desktop_selection_accent(theme.accent, 40.0);
    draw_soft_icon_glow(api, cr, cx, cy, Rgb::new(0.02, 0.04, 0.08), 38.0, 1.9);
    draw_soft_icon_glow(api, cr, cx, cy, glow_accent, 34.0, 1.05);

    draw_desktop_item_tile(api, wp_api, cr, theme, 40.0, icon_color, &tile, false, true, true);

    flush(cs);
    c_destroy(cr);
    s_destroy(cs);
}
