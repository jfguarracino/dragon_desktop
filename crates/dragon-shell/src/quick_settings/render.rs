//! Cairo renderer for the unified Quick Settings Popover (frosted glass card, 2×2 toggle pills,
//! instant Volume & Brightness sliders, and Battery + Settings/Lock/Power footer).

use super::glyphs::{draw_contrast_glyph, draw_gear_glyph, draw_moon_glyph, draw_sun_glyph};
use super::{
    qs_tile_rect, QsHit, QS_BRIGHT_ROW_Y, QS_FOOTER_BTN_SZ, QS_FOOTER_BTN_Y, QS_FOOTER_Y,
    QS_GLASS_CHIP_W, QS_GLASS_CHIP_X, QS_H, QS_HDR_H, QS_HDR_Y, QS_LOCK_BTN_X, QS_MUTE_BTN_W,
    QS_MUTE_BTN_X, QS_PAD_X, QS_POWER_BTN_X, QS_RADIUS, QS_SETTINGS_BTN_X, QS_SLIDER_ROW_H,
    QS_SLIDER_W, QS_SLIDER_X, QS_VOL_ROW_Y, QS_W,
};
use crate::config::BesThemeState;
use crate::render::tray_glyphs::{
    draw_battery_glyph, draw_bluetooth_glyph, draw_network_glyph, draw_volume_glyph,
};
use crate::render::{draw_lock_button_squircle, draw_power_button_squircle};
use crate::status::{LiveStatus, NET_WIFI, NET_WIRED, PWR_AC_ONLY, PWR_CHARGING};
use crate::wallpaper::{paint_frosted_backdrop, WallpaperImageApi};
use dragon_common::cairo::{
    CairoApi, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD, CAIRO_FONT_WEIGHT_NORMAL,
    CAIRO_OPERATOR_CLEAR, CAIRO_OPERATOR_OVER,
};
use dragon_common::config::Rgb;
use std::f64::consts::PI;
use std::ffi::{c_void, CString};

#[allow(clippy::too_many_arguments)]
unsafe fn draw_slider_row(
    api: &CairoApi,
    cr: *mut c_void,
    row_y: i32,
    pct: i32,
    is_light: bool,
    fg: Rgb,
    accent: Rgb,
    hovered: bool,
) {
    let (Some(rgba), Some(fill), Some(arc), Some(sel_font), Some(font_sz), Some(mto), Some(show), Some(nsub)) = (
        api.set_source_rgba,
        api.fill,
        api.arc,
        api.select_font_face,
        api.set_font_size,
        api.move_to,
        api.show_text,
        api.new_sub_path,
    ) else {
        return;
    };
    let cy = row_y as f64 + QS_SLIDER_ROW_H as f64 * 0.5;
    let sx = QS_SLIDER_X as f64;
    let sw = QS_SLIDER_W as f64;
    let th = 7.0;
    let frac = (pct.clamp(0, 100) as f64) / 100.0;

    if is_light {
        rgba(cr, fg.r, fg.g, fg.b, 0.12);
    } else {
        rgba(cr, 1.0, 1.0, 1.0, 0.14);
    }
    api.rounded_rect_path(cr, sx, cy - th * 0.5, sw, th, th * 0.5);
    fill(cr);

    let fill_w = (sw * frac).max(th);
    rgba(cr, accent.r, accent.g, accent.b, if hovered { 1.0 } else { 0.92 });
    api.rounded_rect_path(cr, sx, cy - th * 0.5, fill_w, th, th * 0.5);
    fill(cr);

    let kx = sx + sw * frac;
    let kr = if hovered { 8.0 } else { 7.0 };
    rgba(cr, 0.0, 0.0, 0.0, if is_light { 0.16 } else { 0.34 });
    nsub(cr);
    arc(cr, kx, cy + 1.0, kr + 0.5, 0.0, 2.0 * PI);
    fill(cr);

    rgba(cr, 1.0, 1.0, 1.0, 0.98);
    nsub(cr);
    arc(cr, kx, cy, kr, 0.0, 2.0 * PI);
    fill(cr);

    sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    font_sz(cr, 11.0);
    rgba(cr, fg.r, fg.g, fg.b, 0.85);
    mto(cr, sx + sw + 12.0, cy + 4.0);
    if let Ok(cp) = CString::new(format!("{pct}%")) {
        show(cr, cp.as_ptr());
    }
}

/// Renders the unified Quick Settings Popover into an ARGB32 shared-memory pixel buffer.
///
/// # Safety
/// `map` must point to a writable ARGB32 buffer of at least `stride * QS_H` bytes.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render_quick_settings_surface(
    api: &CairoApi,
    wp_api: &WallpaperImageApi,
    map: *mut u8,
    stride: i32,
    theme: &BesThemeState,
    status: LiveStatus,
    night_light_on: bool,
    brightness_pct: i32,
    hover: QsHit,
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
    let cs = cs_data(map, 0 /* ARGB32 */, QS_W, QS_H, stride);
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
        let is_dark_theme = !is_light;
        let fg = theme.menu_bg.contrasting_fg();
        let acc_fg = theme.menu_accent.contrasting_fg();

        // Ambient shadow + 16px-rounded floating card (frosted blurred wallpaper in Glass mode).
        rgba(cr, 0.0, 0.0, 0.0, if is_light { 0.10 } else { 0.28 });
        api.rounded_rect_path(
            cr,
            0.5,
            2.0,
            QS_W as f64 - 1.0,
            QS_H as f64 - 2.0,
            QS_RADIUS + 0.5,
        );
        fill(cr);

        if theme.is_glass {
            paint_frosted_backdrop(
                api,
                wp_api,
                cr,
                1.5,
                1.5,
                QS_W as f64 - 3.0,
                QS_H as f64 - 3.0,
                QS_RADIUS,
                screen_origin.0 as f64 + 1.5,
                screen_origin.1 as f64 + 1.5,
                theme.menu_bg,
                0.76,
                (1.0, 1.0, 1.0, if is_light { 0.70 } else { 0.26 }),
                if is_light { 0.74 } else { 0.22 },
            );
        } else {
            rgba(cr, theme.menu_bg.r, theme.menu_bg.g, theme.menu_bg.b, 0.98);
            api.rounded_rect_path(cr, 1.5, 1.5, QS_W as f64 - 3.0, QS_H as f64 - 3.0, QS_RADIUS);
            fill(cr);

            rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.90);
            lw(cr, 1.0);
            api.rounded_rect_path(cr, 1.5, 1.5, QS_W as f64 - 3.0, QS_H as f64 - 3.0, QS_RADIUS);
            stroke(cr);

            rgba(cr, 1.0, 1.0, 1.0, if is_light { 0.65 } else { 0.12 });
            lw(cr, 1.0);
            mto(cr, QS_RADIUS + 2.0, 2.5);
            lto(cr, QS_W as f64 - QS_RADIUS - 2.0, 2.5);
            stroke(cr);
        }

        // Header row: date/time on left + Glass/Solid toggle chip on right.
        let (_, _, time_txt) = status.format_tray_strings();
        sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
        font_sz(cr, 12.0);
        rgba(cr, fg.r, fg.g, fg.b, 0.90);
        mto(cr, QS_PAD_X as f64 + 2.0, QS_HDR_Y as f64 + 17.5);
        if let Ok(ct) = CString::new(time_txt) {
            show(cr, ct.as_ptr());
        }

        let glass_hov = hover == QsHit::ToggleGlass;
        if theme.is_glass {
            rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, if glass_hov { 0.98 } else { 0.88 });
        } else if glass_hov {
            rgba(cr, fg.r, fg.g, fg.b, 0.14);
        } else if is_light {
            rgba(cr, fg.r, fg.g, fg.b, 0.065);
        } else {
            rgba(cr, 1.0, 1.0, 1.0, 0.085);
        }
        api.rounded_rect_path(
            cr,
            QS_GLASS_CHIP_X as f64,
            QS_HDR_Y as f64,
            QS_GLASS_CHIP_W as f64,
            QS_HDR_H as f64,
            13.0,
        );
        fill(cr);
        let g_fg = if theme.is_glass { acc_fg } else { fg };
        rgba(cr, g_fg.r, g_fg.g, g_fg.b, 0.95);
        font_sz(cr, 10.6);
        mto(cr, QS_GLASS_CHIP_X as f64 + 14.0, QS_HDR_Y as f64 + 17.0);
        let glass_lbl = if theme.is_glass { c"Frosted On" } else { c"Glass Off" };
        show(cr, glass_lbl.as_ptr());

        // 2×2 Toggle Pills: Wi-Fi, Bluetooth, Night Light, Dark Mode.
        let wifi_on =
            status.net_kind == NET_WIFI || status.net_kind == NET_WIRED || status.wifi_radio_on;
        let wifi_title = if status.net_kind == NET_WIRED { "Ethernet" } else { "Wi-Fi" };
        let wifi_sub = match status.net_kind {
            NET_WIFI => "Connected",
            NET_WIRED => "Connected",
            _ if status.wifi_radio_on => "On · Select…",
            _ => "Off",
        };
        let bt_sub = if status.bt_connected {
            "Connected"
        } else if status.bt_on {
            "On"
        } else {
            "Off"
        };
        let tiles = [
            (QsHit::ToggleWifi, wifi_on, wifi_title, wifi_sub),
            (QsHit::ToggleBluetooth, status.bt_on, "Bluetooth", bt_sub),
            (
                QsHit::ToggleNightLight,
                night_light_on,
                "Night Light",
                if night_light_on { "3400K Warm" } else { "Off" },
            ),
            (
                QsHit::ToggleDarkMode,
                is_dark_theme,
                "Dark Mode",
                if is_dark_theme { "Slate-Ink" } else { "Alabaster" },
            ),
        ];

        for (idx, (hit, active, title, sub)) in tiles.into_iter().enumerate() {
            let (tx, ty, tw, th) = qs_tile_rect(idx);
            let hovered = hover == hit;
            if active {
                rgba(
                    cr,
                    theme.menu_accent.r,
                    theme.menu_accent.g,
                    theme.menu_accent.b,
                    if hovered { 1.0 } else { 0.92 },
                );
            } else if hovered {
                if is_light {
                    rgba(cr, fg.r, fg.g, fg.b, 0.12);
                } else {
                    rgba(cr, 1.0, 1.0, 1.0, 0.13);
                }
            } else if is_light {
                rgba(cr, fg.r, fg.g, fg.b, 0.06);
            } else {
                rgba(cr, 1.0, 1.0, 1.0, 0.075);
            }
            api.rounded_rect_path(cr, tx as f64, ty as f64, tw as f64, th as f64, 12.0);
            fill(cr);

            let tfg = if active { acc_fg } else { fg };
            let icx = tx as f64 + 22.0;
            let icy = ty as f64 + th as f64 * 0.5;
            match idx {
                0 => draw_network_glyph(
                    api, cr, icx, icy, 17.0, tfg, tfg, status.net_kind, status.net_signal,
                ),
                1 => draw_bluetooth_glyph(api, cr, icx, icy, 17.0, tfg, tfg, status.bt_connected),
                2 => draw_moon_glyph(api, cr, icx, icy, 7.5, tfg),
                _ => draw_contrast_glyph(api, cr, icx, icy, 7.5, tfg),
            }

            sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
            font_sz(cr, 11.8);
            rgba(cr, tfg.r, tfg.g, tfg.b, 0.98);
            mto(cr, tx as f64 + 42.0, ty as f64 + 24.0);
            if let Ok(ct) = CString::new(title) {
                show(cr, ct.as_ptr());
            }

            sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_NORMAL);
            font_sz(cr, 9.8);
            rgba(cr, tfg.r, tfg.g, tfg.b, 0.76);
            mto(cr, tx as f64 + 42.0, ty as f64 + 39.5);
            if let Ok(cs_sub) = CString::new(sub) {
                show(cr, cs_sub.as_ptr());
            }
        }

        // Instant Volume slider row.
        let vol_cy = QS_VOL_ROW_Y as f64 + QS_SLIDER_ROW_H as f64 * 0.5;
        if hover == QsHit::VolMute {
            rgba(cr, fg.r, fg.g, fg.b, 0.10);
            api.rounded_rect_path(
                cr,
                QS_MUTE_BTN_X as f64,
                vol_cy - 15.0,
                QS_MUTE_BTN_W as f64,
                30.0,
                9.0,
            );
            fill(cr);
        }
        draw_volume_glyph(
            api,
            cr,
            QS_MUTE_BTN_X as f64 + QS_MUTE_BTN_W as f64 * 0.5,
            vol_cy,
            17.0,
            fg,
            theme.menu_accent,
            status.vol_pct,
            status.vol_muted,
        );
        let eff_vol = if status.vol_muted { 0 } else { status.vol_pct.clamp(0, 100) };
        draw_slider_row(
            api,
            cr,
            QS_VOL_ROW_Y,
            eff_vol,
            is_light,
            fg,
            theme.menu_accent,
            hover == QsHit::VolSlider,
        );

        // Instant Brightness slider row.
        let br_cy = QS_BRIGHT_ROW_Y as f64 + QS_SLIDER_ROW_H as f64 * 0.5;
        draw_sun_glyph(
            api,
            cr,
            QS_MUTE_BTN_X as f64 + QS_MUTE_BTN_W as f64 * 0.5,
            br_cy,
            8.0,
            fg,
        );
        draw_slider_row(
            api,
            cr,
            QS_BRIGHT_ROW_Y,
            brightness_pct.clamp(10, 100),
            is_light,
            fg,
            theme.menu_accent,
            hover == QsHit::BrightSlider,
        );

        // Footer divider & Battery + Settings/Lock/Power icon pills.
        rgba(cr, theme.border.r, theme.border.g, theme.border.b, 0.35);
        lw(cr, 1.0);
        mto(cr, QS_PAD_X as f64, QS_FOOTER_Y as f64);
        lto(cr, (QS_W - QS_PAD_X) as f64, QS_FOOTER_Y as f64);
        stroke(cr);

        let fcy = QS_FOOTER_BTN_Y as f64 + QS_FOOTER_BTN_SZ as f64 * 0.5;
        draw_battery_glyph(
            api,
            cr,
            QS_PAD_X as f64 + 12.0,
            fcy,
            16.0,
            fg,
            theme.menu_accent,
            status.pwr_state,
            status.bat_pct,
        );
        let bat_label = match status.pwr_state {
            PWR_AC_ONLY => "AC Power".to_string(),
            PWR_CHARGING => format!("{}% · Charging", status.bat_pct),
            _ => format!("{}%", status.bat_pct),
        };
        sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
        font_sz(cr, 11.2);
        rgba(cr, fg.r, fg.g, fg.b, 0.85);
        mto(cr, QS_PAD_X as f64 + 30.0, fcy + 4.0);
        if let Ok(cb) = CString::new(bat_label) {
            show(cr, cb.as_ptr());
        }

        for &(bx, hit) in &[
            (QS_SETTINGS_BTN_X, QsHit::OpenSettings),
            (QS_LOCK_BTN_X, QsHit::LockScreen),
            (QS_POWER_BTN_X, QsHit::PowerMenu),
        ] {
            let hov = hover == hit;
            if hov {
                rgba(cr, theme.menu_accent.r, theme.menu_accent.g, theme.menu_accent.b, 0.92);
            } else if is_light {
                rgba(cr, fg.r, fg.g, fg.b, 0.065);
            } else {
                rgba(cr, 1.0, 1.0, 1.0, 0.08);
            }
            api.rounded_rect_path(
                cr,
                bx as f64,
                QS_FOOTER_BTN_Y as f64,
                QS_FOOTER_BTN_SZ as f64,
                QS_FOOTER_BTN_SZ as f64,
                10.0,
            );
            fill(cr);

            let cx = bx as f64 + QS_FOOTER_BTN_SZ as f64 * 0.5;
            match hit {
                QsHit::OpenSettings => {
                    draw_gear_glyph(api, cr, cx, fcy, 8.0, if hov { acc_fg } else { fg });
                }
                QsHit::LockScreen => {
                    let hov_acc = dragon_common::config::parse_hex_rgb(
                        theme.accent_color.hover_hex_for_theme(theme.is_dark),
                        theme.accent,
                    );
                    draw_lock_button_squircle(api, cr, cx, fcy, 20.0, hov, theme.accent, hov_acc);
                }
                _ => {
                    draw_power_button_squircle(api, cr, cx, fcy, 20.0, hov);
                }
            }
        }
    }

    flush(cs);
    c_destroy(cr);
    s_destroy(cs);
}
