//! Crisp vector Cairo status tray glyphs: Bluetooth, Volume, Network, and Battery.

use crate::status::{NET_WIFI, NET_WIRED, PWR_AC_ONLY, PWR_CHARGING, PWR_DISCHARGING};
use dragon_common::cairo::{CairoApi, CAIRO_LINE_CAP_ROUND, CAIRO_LINE_JOIN_ROUND};
use dragon_common::config::Rgb;
use std::f64::consts::PI;
use std::ffi::c_void;

/// Draws a crisp geometric Bluetooth bind-rune glyph for the status tray (shown only when ON).
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn draw_bluetooth_glyph(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    sz: f64,
    fg: Rgb,
    accent: Rgb,
    connected: bool,
) {
    let (
        Some(save),
        Some(restore),
        Some(lcap),
        Some(ljoin),
        Some(lw),
        Some(rgba),
        Some(nsub),
        Some(arc),
        Some(mto),
        Some(lto),
        Some(stroke),
        Some(fill),
    ) = (
        api.save,
        api.restore,
        api.set_line_cap,
        api.set_line_join,
        api.set_line_width,
        api.set_source_rgba,
        api.new_sub_path,
        api.arc,
        api.move_to,
        api.line_to,
        api.stroke,
        api.fill,
    )
    else {
        return;
    };

    save(cr);
    lcap(cr, CAIRO_LINE_CAP_ROUND);
    ljoin(cr, CAIRO_LINE_JOIN_ROUND);
    lw(cr, (sz * 0.115).max(1.5));

    let half_h = sz * 0.44;
    let w_r = sz * 0.27;
    let w_l = sz * 0.23;

    if connected {
        rgba(cr, accent.r, accent.g, accent.b, 1.0);
    } else {
        rgba(cr, fg.r, fg.g, fg.b, 0.95);
    }

    nsub(cr);
    mto(cr, cx - w_l, cy - half_h * 0.46);
    lto(cr, cx + w_r, cy + half_h * 0.48);
    lto(cr, cx, cy + half_h);
    lto(cr, cx, cy - half_h);
    lto(cr, cx + w_r, cy - half_h * 0.48);
    lto(cr, cx - w_l, cy + half_h * 0.46);
    stroke(cr);

    if connected {
        let dot_r = (sz * 0.085).max(1.4);
        rgba(cr, accent.r, accent.g, accent.b, 1.0);
        nsub(cr);
        arc(cr, cx + w_r + sz * 0.14, cy, dot_r, 0.0, 2.0 * PI);
        fill(cr);
        nsub(cr);
        arc(cr, cx - w_l - sz * 0.14, cy, dot_r, 0.0, 2.0 * PI);
        fill(cr);
    }

    restore(cr);
}

/// Draws a crisp geometric Speaker + acoustic wave glyph for the status tray.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn draw_volume_glyph(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    sz: f64,
    fg: Rgb,
    accent: Rgb,
    vol_pct: i32,
    muted: bool,
) {
    let (
        Some(save),
        Some(restore),
        Some(lcap),
        Some(ljoin),
        Some(lw),
        Some(rgba),
        Some(nsub),
        Some(arc),
        Some(mto),
        Some(lto),
        Some(close_p),
        Some(stroke),
        Some(fill),
    ) = (
        api.save,
        api.restore,
        api.set_line_cap,
        api.set_line_join,
        api.set_line_width,
        api.set_source_rgba,
        api.new_sub_path,
        api.arc,
        api.move_to,
        api.line_to,
        api.close_path,
        api.stroke,
        api.fill,
    )
    else {
        return;
    };

    save(cr);
    lcap(cr, CAIRO_LINE_CAP_ROUND);
    ljoin(cr, CAIRO_LINE_JOIN_ROUND);

    let is_silent = muted || vol_pct <= 0;
    if is_silent {
        rgba(cr, fg.r, fg.g, fg.b, 0.55);
    } else {
        rgba(cr, fg.r, fg.g, fg.b, 0.95);
    }

    let x0 = cx - sz * 0.44;
    let x1 = cx - sz * 0.22;
    let x2 = cx + sz * 0.04;
    let h_box = sz * 0.17;
    let h_horn = sz * 0.38;
    nsub(cr);
    mto(cr, x0, cy - h_box);
    lto(cr, x1, cy - h_box);
    lto(cr, x2, cy - h_horn);
    lto(cr, x2, cy + h_horn);
    lto(cr, x1, cy + h_box);
    lto(cr, x0, cy + h_box);
    close_p(cr);
    fill(cr);

    lw(cr, (sz * 0.105).max(1.3));
    if is_silent {
        rgba(cr, 0.88, 0.28, 0.28, 0.96);
        let mx = cx + sz * 0.28;
        let mr = sz * 0.16;
        nsub(cr);
        mto(cr, mx - mr, cy - mr);
        lto(cr, mx + mr, cy + mr);
        stroke(cr);
        nsub(cr);
        mto(cr, mx + mr, cy - mr);
        lto(cr, mx - mr, cy + mr);
        stroke(cr);
    } else {
        rgba(cr, accent.r, accent.g, accent.b, 0.98);
        nsub(cr);
        arc(cr, x2, cy, sz * 0.22, -0.75, 0.75);
        stroke(cr);
        if vol_pct > 45 {
            nsub(cr);
            arc(cr, x2, cy, sz * 0.39, -0.78, 0.78);
            stroke(cr);
        }
    }

    restore(cr);
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn draw_network_glyph(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    sz: f64,
    fg: Rgb,
    accent: Rgb,
    net_kind: i32,
    sig: i32,
) {
    let (
        Some(save),
        Some(restore),
        Some(lcap),
        Some(ljoin),
        Some(lw),
        Some(rgba),
        Some(nsub),
        Some(arc),
        Some(mto),
        Some(lto),
        Some(stroke),
        Some(fill),
    ) = (
        api.save,
        api.restore,
        api.set_line_cap,
        api.set_line_join,
        api.set_line_width,
        api.set_source_rgba,
        api.new_sub_path,
        api.arc,
        api.move_to,
        api.line_to,
        api.stroke,
        api.fill,
    )
    else {
        return;
    };

    save(cr);
    lcap(cr, CAIRO_LINE_CAP_ROUND);
    ljoin(cr, CAIRO_LINE_JOIN_ROUND);
    lw(cr, (sz * 0.11).max(1.5));
    let deg = PI / 180.0;

    if net_kind == NET_WIFI {
        let base_y = cy + sz * 0.34;
        for (i, thresh) in [1, 40, 72].iter().enumerate() {
            let rad = sz * (0.28 + i as f64 * 0.22);
            let lit = sig >= *thresh;
            rgba(cr, fg.r, fg.g, fg.b, if lit { 0.96 } else { 0.30 });
            nsub(cr);
            arc(cr, cx, base_y, rad, -135.0 * deg, -45.0 * deg);
            stroke(cr);
        }
        rgba(cr, accent.r, accent.g, accent.b, 1.0);
        nsub(cr);
        arc(cr, cx, base_y, (sz * 0.10).max(1.8), 0.0, 2.0 * PI);
        fill(cr);
    } else if net_kind == NET_WIRED {
        let w = sz * 0.78;
        let h = sz * 0.62;
        rgba(cr, fg.r, fg.g, fg.b, 0.95);
        api.rounded_rect_path(cr, cx - w * 0.5, cy - h * 0.5, w, h, sz * 0.10);
        stroke(cr);
        mto(cr, cx - sz * 0.16, cy - sz * 0.12);
        lto(cr, cx + sz * 0.16, cy - sz * 0.12);
        stroke(cr);
        rgba(cr, accent.r, accent.g, accent.b, 1.0);
        nsub(cr);
        arc(cr, cx, cy + sz * 0.12, (sz * 0.11).max(2.0), 0.0, 2.0 * PI);
        fill(cr);
    } else {
        let base_y = cy + sz * 0.34;
        rgba(cr, fg.r, fg.g, fg.b, 0.40);
        nsub(cr);
        arc(cr, cx, base_y, sz * 0.52, -135.0 * deg, -45.0 * deg);
        stroke(cr);
        nsub(cr);
        arc(cr, cx, base_y, sz * 0.28, -135.0 * deg, -45.0 * deg);
        stroke(cr);
        rgba(cr, 0.94, 0.33, 0.31, 0.95);
        mto(cr, cx - sz * 0.36, cy + sz * 0.34);
        lto(cr, cx + sz * 0.36, cy - sz * 0.34);
        stroke(cr);
    }
    restore(cr);
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn draw_battery_glyph(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    sz: f64,
    fg: Rgb,
    accent: Rgb,
    pwr_state: i32,
    pct: i32,
) {
    let (
        Some(save),
        Some(restore),
        Some(lcap),
        Some(ljoin),
        Some(lw),
        Some(rgba),
        Some(stroke),
        Some(fill),
        Some(mto),
        Some(lto),
    ) = (
        api.save,
        api.restore,
        api.set_line_cap,
        api.set_line_join,
        api.set_line_width,
        api.set_source_rgba,
        api.stroke,
        api.fill,
        api.move_to,
        api.line_to,
    )
    else {
        return;
    };

    save(cr);
    lcap(cr, CAIRO_LINE_CAP_ROUND);
    ljoin(cr, CAIRO_LINE_JOIN_ROUND);

    let bw = sz * 1.10;
    let bh = sz * 0.64;
    let bx = cx - bw * 0.54;
    let by = cy - bh * 0.50;

    lw(cr, (sz * 0.09).max(1.4));
    rgba(cr, fg.r, fg.g, fg.b, 0.92);
    api.rounded_rect_path(cr, bx, by, bw, bh, sz * 0.14);
    stroke(cr);

    api.rounded_rect_path(
        cr,
        bx + bw + 1.0,
        cy - bh * 0.24,
        (sz * 0.12).max(2.2),
        bh * 0.48,
        1.0,
    );
    fill(cr);

    let pad = (sz * 0.12).max(2.0);
    let inner_w = bw - 2.0 * pad;
    let inner_h = bh - 2.0 * pad;
    let mut frac = if pwr_state == PWR_AC_ONLY {
        1.0
    } else {
        pct as f64 / 100.0
    };
    if frac < 0.08 {
        frac = 0.08;
    }

    if pwr_state == PWR_DISCHARGING && pct <= 20 {
        rgba(cr, 0.94, 0.27, 0.27, 0.95);
    } else if pwr_state == PWR_CHARGING {
        rgba(cr, 0.98, 0.78, 0.18, 0.95);
    } else {
        rgba(cr, accent.r, accent.g, accent.b, 0.95);
    }
    api.rounded_rect_path(cr, bx + pad, by + pad, inner_w * frac, inner_h, sz * 0.06);
    fill(cr);

    if pwr_state == PWR_CHARGING || pwr_state == PWR_AC_ONLY {
        rgba(cr, fg.r, fg.g, fg.b, 1.0);
        lw(cr, (sz * 0.10).max(1.3));
        let mx = bx + bw * 0.50;
        mto(cr, mx + sz * 0.10, cy - bh * 0.42);
        lto(cr, mx - sz * 0.12, cy + sz * 0.02);
        lto(cr, mx + sz * 0.06, cy + sz * 0.02);
        lto(cr, mx - sz * 0.10, cy + bh * 0.42);
        stroke(cr);
    }

    restore(cr);
}
