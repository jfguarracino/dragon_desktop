//! Vector glyphs for Quick Settings toggle pills, Brightness slider, and Settings footer button.

use dragon_common::cairo::{CairoApi, CAIRO_LINE_CAP_ROUND};
use dragon_common::config::Rgb;
use std::f64::consts::PI;
use std::ffi::c_void;

pub(super) unsafe fn draw_moon_glyph(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    r: f64,
    col: Rgb,
) {
    let (Some(rgba), Some(lw), Some(arc), Some(stroke), Some(nsub)) = (
        api.set_source_rgba,
        api.set_line_width,
        api.arc,
        api.stroke,
        api.new_sub_path,
    ) else {
        return;
    };
    rgba(cr, col.r, col.g, col.b, 0.96);
    lw(cr, 1.7);
    nsub(cr);
    arc(cr, cx, cy, r, -0.35 * PI, 1.15 * PI);
    stroke(cr);
    nsub(cr);
    arc(cr, cx + r * 0.42, cy - r * 0.28, r * 0.72, 0.25 * PI, 1.10 * PI);
    stroke(cr);
}

pub(super) unsafe fn draw_contrast_glyph(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    r: f64,
    col: Rgb,
) {
    let (Some(rgba), Some(lw), Some(arc), Some(stroke), Some(fill), Some(nsub)) = (
        api.set_source_rgba,
        api.set_line_width,
        api.arc,
        api.stroke,
        api.fill,
        api.new_sub_path,
    ) else {
        return;
    };
    rgba(cr, col.r, col.g, col.b, 0.96);
    lw(cr, 1.6);
    nsub(cr);
    arc(cr, cx, cy, r, 0.0, 2.0 * PI);
    stroke(cr);
    nsub(cr);
    arc(cr, cx, cy, r - 1.2, -0.5 * PI, 0.5 * PI);
    fill(cr);
}

pub(super) unsafe fn draw_sun_glyph(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    r: f64,
    col: Rgb,
) {
    let (
        Some(rgba),
        Some(lw),
        Some(lcap),
        Some(arc),
        Some(mto),
        Some(lto),
        Some(stroke),
        Some(nsub),
    ) = (
        api.set_source_rgba,
        api.set_line_width,
        api.set_line_cap,
        api.arc,
        api.move_to,
        api.line_to,
        api.stroke,
        api.new_sub_path,
    )
    else {
        return;
    };
    rgba(cr, col.r, col.g, col.b, 0.92);
    lw(cr, 1.6);
    lcap(cr, CAIRO_LINE_CAP_ROUND);
    nsub(cr);
    arc(cr, cx, cy, r * 0.48, 0.0, 2.0 * PI);
    stroke(cr);
    for i in 0..8 {
        let ang = (i as f64) * PI * 0.25;
        let (sin_a, cos_a) = ang.sin_cos();
        mto(cr, cx + cos_a * r * 0.78, cy + sin_a * r * 0.78);
        lto(cr, cx + cos_a * r * 1.06, cy + sin_a * r * 1.06);
        stroke(cr);
    }
}

pub(super) unsafe fn draw_gear_glyph(
    api: &CairoApi,
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    r: f64,
    col: Rgb,
) {
    let (
        Some(rgba),
        Some(lw),
        Some(lcap),
        Some(arc),
        Some(mto),
        Some(lto),
        Some(stroke),
        Some(nsub),
    ) = (
        api.set_source_rgba,
        api.set_line_width,
        api.set_line_cap,
        api.arc,
        api.move_to,
        api.line_to,
        api.stroke,
        api.new_sub_path,
    )
    else {
        return;
    };
    rgba(cr, col.r, col.g, col.b, 0.94);
    lw(cr, 1.7);
    lcap(cr, CAIRO_LINE_CAP_ROUND);
    nsub(cr);
    arc(cr, cx, cy, r * 0.44, 0.0, 2.0 * PI);
    stroke(cr);
    for i in 0..6 {
        let ang = (i as f64) * PI / 3.0;
        let (sin_a, cos_a) = ang.sin_cos();
        mto(cr, cx + cos_a * r * 0.64, cy + sin_a * r * 0.64);
        lto(cr, cx + cos_a * r * 0.98, cy + sin_a * r * 0.98);
        stroke(cr);
    }
}
