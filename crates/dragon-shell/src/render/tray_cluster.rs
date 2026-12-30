//! Status tray cluster layout/drawing and Power / Lock squircle button glyphs.

use super::tray_glyphs::{
    draw_battery_glyph, draw_bluetooth_glyph, draw_network_glyph, draw_volume_glyph,
};
use crate::config::TrayHitRects;
use crate::status::LiveStatus;
use dragon_common::cairo::{
    CairoApi, CairoTextExtents, CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD,
    CAIRO_LINE_CAP_ROUND, CAIRO_LINE_JOIN_ROUND,
};
use dragon_common::config::Rgb;
use std::f64::consts::PI;
use std::ffi::{c_void, CString};

/// Draws the canonical BesOS Red Squircle Power Button (red fill, white outline, white power symbol).
///
/// # Safety
/// `cr` must be a valid, non-null `cairo_t*` pointer.
pub unsafe fn draw_power_button_squircle(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    sz: f64,
    hovered: bool,
) {
    let (
        Some(save),
        Some(restore),
        Some(rgba),
        Some(fill_p),
        Some(lw),
        Some(lcap),
        Some(ljoin),
        Some(stroke),
        Some(nsub),
        Some(arc),
        Some(mto),
        Some(lto),
    ) = (
        api.save,
        api.restore,
        api.set_source_rgba,
        api.fill_preserve,
        api.set_line_width,
        api.set_line_cap,
        api.set_line_join,
        api.stroke,
        api.new_sub_path,
        api.arc,
        api.move_to,
        api.line_to,
    )
    else {
        return;
    };

    let half = sz * 0.5;
    let outline_w = (sz * 0.08).max(1.4);
    let inset = outline_w * 0.5 + 0.5;
    let box_sz = (sz - inset * 2.0).max(4.0);
    let rad = box_sz * 0.25;
    let deg = PI / 180.0;

    save(cr);
    api.rounded_rect_path(cr, cx - half + inset, cy - half + inset, box_sz, box_sz, rad);
    if hovered {
        rgba(cr, 0.937, 0.267, 0.267, 1.0); // #EF4444
    } else {
        rgba(cr, 0.863, 0.149, 0.149, 1.0); // #DC2626
    }
    fill_p(cr);

    rgba(cr, 1.0, 1.0, 1.0, 0.98);
    lw(cr, outline_w);
    ljoin(cr, CAIRO_LINE_JOIN_ROUND);
    stroke(cr);

    let pr = (box_sz * 0.24).max(3.0);
    let pcy = cy + pr * 0.10;
    rgba(cr, 1.0, 1.0, 1.0, 1.0);
    lw(cr, (box_sz * 0.105).max(1.6));
    lcap(cr, CAIRO_LINE_CAP_ROUND);
    ljoin(cr, CAIRO_LINE_JOIN_ROUND);

    nsub(cr);
    arc(cr, cx, pcy, pr, -50.0 * deg, 230.0 * deg);
    stroke(cr);

    nsub(cr);
    mto(cr, cx, pcy - pr * 1.18);
    lto(cr, cx, pcy);
    stroke(cr);
    restore(cr);
}

/// Draws the BesOS Accent Squircle Lock Screen Button (active accent fill, contrasting padlock).
///
/// # Safety
/// `cr` must be a valid, non-null `cairo_t*` pointer.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_lock_button_squircle(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    sz: f64,
    hovered: bool,
    accent: Rgb,
    hover_accent: Rgb,
) {
    let (
        Some(save),
        Some(restore),
        Some(rgba),
        Some(fill),
        Some(fill_p),
        Some(lw),
        Some(lcap),
        Some(ljoin),
        Some(stroke),
        Some(nsub),
        Some(arc),
        Some(mto),
        Some(lto),
    ) = (
        api.save,
        api.restore,
        api.set_source_rgba,
        api.fill,
        api.fill_preserve,
        api.set_line_width,
        api.set_line_cap,
        api.set_line_join,
        api.stroke,
        api.new_sub_path,
        api.arc,
        api.move_to,
        api.line_to,
    )
    else {
        return;
    };

    let half = sz * 0.5;
    let outline_w = (sz * 0.08).max(1.4);
    let inset = outline_w * 0.5 + 0.5;
    let box_sz = (sz - inset * 2.0).max(4.0);
    let rad = box_sz * 0.25;

    save(cr);
    api.rounded_rect_path(cr, cx - half + inset, cy - half + inset, box_sz, box_sz, rad);
    let fill_rgb = if hovered { hover_accent } else { accent };
    let glyph = if fill_rgb.luma() > 150.0 {
        Rgb::new(0.08, 0.10, 0.14)
    } else {
        Rgb::new(1.0, 1.0, 1.0)
    };
    rgba(cr, fill_rgb.r, fill_rgb.g, fill_rgb.b, 1.0);
    fill_p(cr);

    rgba(cr, glyph.r, glyph.g, glyph.b, 0.98);
    lw(cr, outline_w);
    ljoin(cr, CAIRO_LINE_JOIN_ROUND);
    stroke(cr);

    let sr = (box_sz * 0.145).max(2.2);
    let shackle_cy = cy - box_sz * 0.13;
    let body_top = cy - box_sz * 0.02;
    rgba(cr, glyph.r, glyph.g, glyph.b, 1.0);
    lw(cr, (box_sz * 0.09).max(1.3));
    lcap(cr, CAIRO_LINE_CAP_ROUND);
    ljoin(cr, CAIRO_LINE_JOIN_ROUND);
    nsub(cr);
    mto(cr, cx - sr, body_top);
    lto(cr, cx - sr, shackle_cy);
    arc(cr, cx, shackle_cy, sr, PI, 2.0 * PI);
    lto(cr, cx + sr, body_top);
    stroke(cr);

    let bw = box_sz * 0.48;
    let bh = box_sz * 0.36;
    api.rounded_rect_path(cr, cx - bw * 0.5, body_top, bw, bh, (bw * 0.18).max(1.5));
    fill(cr);

    rgba(cr, fill_rgb.r, fill_rgb.g, fill_rgb.b, 1.0);
    nsub(cr);
    arc(cr, cx, body_top + bh * 0.46, (box_sz * 0.055).max(1.0), 0.0, 2.0 * PI);
    fill(cr);
    restore(cr);
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn measure_tray_width(
    api: &CairoApi,
    cr: *mut c_void,
    scale_f: f64,
    bt_on: bool,
    vol_txt: &str,
    net_txt: &str,
    pwr_txt: &str,
    time_txt: &str,
) -> f64 {
    let fsz = 12.0 * scale_f;
    let glyph_sz = 16.0 * scale_f;
    let gap = 10.0 * scale_f;
    let bt_w = if bt_on { glyph_sz * 1.10 + gap } else { 0.0 };
    let (Some(sel_font), Some(font_sz), Some(ext_fn)) =
        (api.select_font_face, api.set_font_size, api.text_extents)
    else {
        return 275.0 * scale_f + bt_w;
    };
    sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    font_sz(cr, fsz);
    let mut ev = CairoTextExtents::default();
    let mut en = CairoTextExtents::default();
    let mut ep = CairoTextExtents::default();
    let mut et = CairoTextExtents::default();
    if let Ok(c) = CString::new(vol_txt) {
        ext_fn(cr, c.as_ptr(), &mut ev);
    }
    if let Ok(c) = CString::new(net_txt) {
        ext_fn(cr, c.as_ptr(), &mut en);
    }
    if let Ok(c) = CString::new(pwr_txt) {
        ext_fn(cr, c.as_ptr(), &mut ep);
    }
    if let Ok(c) = CString::new(time_txt) {
        ext_fn(cr, c.as_ptr(), &mut et);
    }

    bt_w + (glyph_sz + 4.0 * scale_f + ev.width + gap)
        + (glyph_sz + 5.0 * scale_f + en.width + gap)
        + (glyph_sz * 1.2 + 5.0 * scale_f + ep.width + gap)
        + (8.0 * scale_f + et.width)
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_tray_cluster(
    api: &CairoApi,
    cr: *mut c_void,
    start_x: f64,
    cy: f64,
    scale_f: f64,
    fg: Rgb,
    accent: Rgb,
    border: Rgb,
    status: LiveStatus,
    vol_txt: &str,
    net_txt: &str,
    pwr_txt: &str,
    time_txt: &str,
    pill_chrome: Option<(bool, bool)>,
) -> TrayHitRects {
    let fsz = 12.0 * scale_f;
    let glyph_sz = 16.0 * scale_f;
    let gap = 10.0 * scale_f;
    let mut rects = TrayHitRects::empty();
    let hit_y0 = cy - 17.0 * scale_f;
    let hit_y1 = cy + 17.0 * scale_f;
    let (
        Some(sel_font),
        Some(font_sz),
        Some(ext_fn),
        Some(rgba),
        Some(mto),
        Some(lto),
        Some(lw),
        Some(stroke),
        Some(show),
    ) = (
        api.select_font_face,
        api.set_font_size,
        api.text_extents,
        api.set_source_rgba,
        api.move_to,
        api.line_to,
        api.set_line_width,
        api.stroke,
        api.show_text,
    )
    else {
        return rects;
    };

    if let Some((hovered, active)) = pill_chrome {
        let content_w = measure_tray_width(
            api, cr, scale_f, status.bt_on, vol_txt, net_txt, pwr_txt, time_txt,
        );
        let pad_x = 10.0 * scale_f;
        let px0 = start_x - pad_x;
        let pw = content_w + pad_x * 2.0;
        let ph = 30.0 * scale_f;
        let py0 = cy - ph * 0.5;
        let rad = 10.0 * scale_f;
        rects.pill = Some((px0, py0 - 3.0 * scale_f, px0 + pw, py0 + ph + 3.0 * scale_f));
        if let Some(fill) = api.fill {
            let is_dark_fg = fg.luma() < 120.0;
            if active {
                rgba(cr, accent.r, accent.g, accent.b, 0.18);
            } else if hovered {
                if is_dark_fg {
                    rgba(cr, fg.r, fg.g, fg.b, 0.10);
                } else {
                    rgba(cr, 1.0, 1.0, 1.0, 0.12);
                }
            } else if is_dark_fg {
                rgba(cr, fg.r, fg.g, fg.b, 0.045);
            } else {
                rgba(cr, 1.0, 1.0, 1.0, 0.055);
            }
            api.rounded_rect_path(cr, px0, py0, pw, ph, rad);
            fill(cr);
            if active {
                rgba(cr, accent.r, accent.g, accent.b, 0.55);
                lw(cr, 1.0);
                api.rounded_rect_path(cr, px0 + 0.5, py0 + 0.5, pw - 1.0, ph - 1.0, rad);
                stroke(cr);
            }
        }
    }

    sel_font(cr, c"Bes Sans Serif".as_ptr(), CAIRO_FONT_SLANT_NORMAL, CAIRO_FONT_WEIGHT_BOLD);
    font_sz(cr, fsz);

    let mut ex = CairoTextExtents::default();
    let mut x = start_x;

    if status.bt_on {
        let bt_x0 = x - 5.0 * scale_f;
        draw_bluetooth_glyph(api, cr, x + glyph_sz * 0.55, cy, glyph_sz, fg, accent, status.bt_connected);
        let bt_slot = glyph_sz * 1.10;
        rects.bt = Some((bt_x0, hit_y0, x + bt_slot + 3.0 * scale_f, hit_y1));
        x += bt_slot + gap;
    }

    let vol_x0 = x - 4.0 * scale_f;
    draw_volume_glyph(api, cr, x + glyph_sz * 0.5, cy, glyph_sz, fg, accent, status.vol_pct, status.vol_muted);
    x += glyph_sz + 4.0 * scale_f;
    if let Ok(c) = CString::new(vol_txt) {
        ext_fn(cr, c.as_ptr(), &mut ex);
        rgba(cr, fg.r, fg.g, fg.b, 0.94);
        mto(cr, x, cy + ex.height * 0.36);
        show(cr, c.as_ptr());
        rects.vol = Some((vol_x0, hit_y0, x + ex.width + 4.0 * scale_f, hit_y1));
        x += ex.width + gap;
    } else {
        rects.vol = Some((vol_x0, hit_y0, x + 4.0 * scale_f, hit_y1));
    }

    let net_x0 = x - 4.0 * scale_f;
    draw_network_glyph(api, cr, x + glyph_sz * 0.5, cy, glyph_sz, fg, accent, status.net_kind, status.net_signal);
    x += glyph_sz + 5.0 * scale_f;
    if let Ok(c) = CString::new(net_txt) {
        ext_fn(cr, c.as_ptr(), &mut ex);
        rgba(cr, fg.r, fg.g, fg.b, 0.94);
        mto(cr, x, cy + ex.height * 0.36);
        show(cr, c.as_ptr());
        rects.net = Some((net_x0, hit_y0, x + ex.width + 4.0 * scale_f, hit_y1));
        x += ex.width + gap;
    } else {
        rects.net = Some((net_x0, hit_y0, x + 4.0 * scale_f, hit_y1));
    }

    draw_battery_glyph(api, cr, x + glyph_sz * 0.6, cy, glyph_sz, fg, accent, status.pwr_state, status.bat_pct);
    x += glyph_sz * 1.2 + 5.0 * scale_f;
    if let Ok(c) = CString::new(pwr_txt) {
        ext_fn(cr, c.as_ptr(), &mut ex);
        rgba(cr, fg.r, fg.g, fg.b, 0.94);
        mto(cr, x, cy + ex.height * 0.36);
        show(cr, c.as_ptr());
        x += ex.width + gap * 0.8;
    }

    rgba(cr, border.r, border.g, border.b, 0.75);
    lw(cr, scale_f.max(1.0));
    mto(cr, x, cy - 8.0 * scale_f);
    lto(cr, x, cy + 8.0 * scale_f);
    stroke(cr);
    x += 8.0 * scale_f;

    if let Ok(c) = CString::new(time_txt) {
        ext_fn(cr, c.as_ptr(), &mut ex);
        rgba(cr, fg.r, fg.g, fg.b, 0.98);
        mto(cr, x, cy + ex.height * 0.36);
        show(cr, c.as_ptr());
    }

    rects
}
