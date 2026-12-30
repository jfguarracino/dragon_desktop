//! Shared BesOS Red Squircle Power Button rendering and launcher helpers.

use crate::gtk_sys::*;
use std::f64::consts::PI;
use std::ffi::c_void;
use std::path::Path;
use std::process::Command;

/// Appends a rounded rectangle (squircle) subpath onto a Cairo context.
///
/// # Safety
/// `cr` must be a valid, non-null `cairo_t*` pointer.
pub unsafe fn add_rounded_rect_path(cr: *mut c_void, x: f64, y: f64, w: f64, h: f64, rad: f64) {
    let mut r = rad;
    let half = 0.5 * w.min(h);
    if r > half {
        r = half;
    }
    if r <= 0.1 {
        cairo_rectangle(cr, x, y, w, h);
        return;
    }
    let deg = PI / 180.0;
    cairo_new_sub_path(cr);
    cairo_arc(cr, x + w - r, y + r, r, -90.0 * deg, 0.0);
    cairo_arc(cr, x + w - r, y + h - r, r, 0.0, 90.0 * deg);
    cairo_arc(cr, x + r, y + h - r, r, 90.0 * deg, 180.0 * deg);
    cairo_arc(cr, x + r, y + r, r, 180.0 * deg, 270.0 * deg);
    cairo_close_path(cr);
}

/// Draws the IEC 60417-5009 standby/power symbol centered at `(cx, cy)`.
///
/// # Safety
/// `cr` must be a valid, non-null `cairo_t*` pointer.
pub unsafe fn draw_power_glyph_cairo(
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    radius: f64,
    stroke_w: f64,
    rgb: (f64, f64, f64),
) {
    let (r, g, b) = rgb;
    let deg = PI / 180.0;
    cairo_save(cr);
    cairo_set_source_rgba(cr, r, g, b, 1.0);
    cairo_set_line_width(cr, stroke_w);
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);

    let arc_cy = cy + radius * 0.10;
    cairo_new_sub_path(cr);
    cairo_arc(cr, cx, arc_cy, radius, -50.0 * deg, 230.0 * deg);
    cairo_stroke(cr);

    cairo_new_sub_path(cr);
    cairo_move_to(cr, cx, arc_cy - radius * 1.18);
    cairo_line_to(cr, cx, arc_cy);
    cairo_stroke(cr);
    cairo_restore(cr);
}

/// Draws the canonical BesOS Power Button:
/// red squircle fill (`#DC2626`, `#EF4444` hover), crisp `#FFFFFF` outline, and `#FFFFFF` power glyph.
///
/// # Safety
/// `cr` must be a valid, non-null `cairo_t*` pointer.
pub unsafe fn draw_power_squircle_cairo(
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    sz: f64,
    hovered: bool,
) {
    let half = sz * 0.5;
    let outline_w = (sz * 0.08).max(1.4);
    let inset = outline_w * 0.5 + 0.5;
    let box_sz = (sz - inset * 2.0).max(4.0);
    let rad = box_sz * 0.25;

    cairo_save(cr);
    add_rounded_rect_path(cr, cx - half + inset, cy - half + inset, box_sz, box_sz, rad);
    if hovered {
        cairo_set_source_rgba(cr, 0.937, 0.267, 0.267, 1.0); // #EF4444
    } else {
        cairo_set_source_rgba(cr, 0.863, 0.149, 0.149, 1.0); // #DC2626
    }
    cairo_fill_preserve(cr);

    cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 0.98); // #FFFFFF white outline
    cairo_set_line_width(cr, outline_w);
    cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);
    cairo_stroke(cr);

    let glyph_r = (box_sz * 0.24).max(3.0);
    let glyph_w = (box_sz * 0.105).max(1.6);
    draw_power_glyph_cairo(cr, cx, cy, glyph_r, glyph_w, (1.0, 1.0, 1.0));
    cairo_restore(cr);
}

unsafe extern "C" fn on_draw_power_squircle(
    widget: *mut c_void,
    cr: *mut c_void,
    _data: *mut c_void,
) -> gboolean {
    let w = gtk_widget_get_allocated_width(widget).max(1) as f64;
    let h = gtk_widget_get_allocated_height(widget).max(1) as f64;
    let sz = w.min(h);
    draw_power_squircle_cairo(cr, w * 0.5, h * 0.5, sz, false);
    0
}

/// Creates a `GtkDrawingArea` rendering the BesOS red squircle power icon at `size_px x size_px`.
///
/// # Safety
/// Must be called on the active GTK3 main thread after `gtk_init`.
pub unsafe fn build_power_squircle_widget(size_px: i32) -> *mut c_void {
    let area = gtk_drawing_area_new();
    gtk_widget_set_size_request(area, size_px, size_px);
    g_signal_connect_data(
        area,
        c"draw".as_ptr(),
        Some(to_g_callback_draw(on_draw_power_squircle)),
        std::ptr::null_mut(),
        None,
        0,
    );
    area
}

/// Resolves a BesOS desktop helper binary path, supporting installed runtime and build trees.
fn resolve_bes_binary(name: &str) -> String {
    let installed = format!("/usr/local/bin/{}", name);
    if Path::new(&installed).exists() {
        return installed;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(name);
            if sibling.exists() {
                return sibling.to_string_lossy().into_owned();
            }
        }
    }
    installed
}

/// Resolves the `bes-power` executable path, supporting installed runtime and build trees.
pub fn resolve_bes_power_binary() -> String {
    resolve_bes_binary("bes-power")
}

/// Spawns the BesOS Power Options dialog (`bes-power`).
pub fn spawn_power_window() -> std::io::Result<std::process::Child> {
    let bin = resolve_bes_power_binary();
    Command::new(bin).spawn()
}

/// Draws the BesOS Teal Squircle Lock Screen icon:
/// teal squircle fill (`#0F766E`, `#14B8A6` hover), crisp `#FFFFFF` outline, and `#FFFFFF` padlock.
///
/// # Safety
/// `cr` must be a valid, non-null `cairo_t*` pointer.
pub unsafe fn draw_lock_squircle_cairo(
    cr: *mut c_void,
    cx: f64,
    cy: f64,
    sz: f64,
    hovered: bool,
) {
    let half = sz * 0.5;
    let outline_w = (sz * 0.08).max(1.4);
    let inset = outline_w * 0.5 + 0.5;
    let box_sz = (sz - inset * 2.0).max(4.0);
    let rad = box_sz * 0.25;

    let theme = crate::system_status::load_active_theme_with_fallback(false);
    let accent_color = theme.accent_color();
    let hex = if hovered {
        accent_color.hover_hex_for_theme(theme.is_dark())
    } else {
        accent_color.hex_for_theme(theme.is_dark())
    };
    let (fr, fg, fb) = crate::color::ColorRgb::from_hex(hex)
        .map(|c| c.floats())
        .unwrap_or(if hovered {
            (0.078, 0.722, 0.651)
        } else {
            (0.059, 0.463, 0.431)
        });

    cairo_save(cr);
    add_rounded_rect_path(cr, cx - half + inset, cy - half + inset, box_sz, box_sz, rad);
    cairo_set_source_rgba(cr, fr, fg, fb, 1.0);
    cairo_fill_preserve(cr);

    cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 0.98);
    cairo_set_line_width(cr, outline_w);
    cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);
    cairo_stroke(cr);

    // Padlock shackle arch
    let sr = (box_sz * 0.145).max(2.2);
    let shackle_cy = cy - box_sz * 0.13;
    let body_top = cy - box_sz * 0.02;
    cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 1.0);
    cairo_set_line_width(cr, (box_sz * 0.09).max(1.3));
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);
    cairo_new_sub_path(cr);
    cairo_arc(cr, cx, shackle_cy, sr, PI, 2.0 * PI);
    cairo_move_to(cr, cx - sr, shackle_cy);
    cairo_line_to(cr, cx - sr, body_top);
    cairo_move_to(cr, cx + sr, shackle_cy);
    cairo_line_to(cr, cx + sr, body_top);
    cairo_stroke(cr);

    // Padlock body
    let bw = box_sz * 0.48;
    let bh = box_sz * 0.36;
    add_rounded_rect_path(cr, cx - bw * 0.5, body_top, bw, bh, (bw * 0.18).max(1.5));
    cairo_fill(cr);

    // Crisp keyhole dot
    cairo_set_source_rgba(cr, fr, fg, fb, 1.0);
    cairo_new_sub_path(cr);
    cairo_arc(
        cr,
        cx,
        body_top + bh * 0.46,
        (box_sz * 0.055).max(1.0),
        0.0,
        2.0 * PI,
    );
    cairo_fill(cr);
    cairo_restore(cr);
}

unsafe extern "C" fn on_draw_lock_squircle(
    widget: *mut c_void,
    cr: *mut c_void,
    _data: *mut c_void,
) -> gboolean {
    let w = gtk_widget_get_allocated_width(widget).max(1) as f64;
    let h = gtk_widget_get_allocated_height(widget).max(1) as f64;
    let sz = w.min(h);
    draw_lock_squircle_cairo(cr, w * 0.5, h * 0.5, sz, false);
    0
}

/// Creates a `GtkDrawingArea` rendering the BesOS teal squircle lock icon at `size_px x size_px`.
///
/// # Safety
/// Must be called on the active GTK3 main thread after `gtk_init`.
pub unsafe fn build_lock_squircle_widget(size_px: i32) -> *mut c_void {
    let area = gtk_drawing_area_new();
    gtk_widget_set_size_request(area, size_px, size_px);
    g_signal_connect_data(
        area,
        c"draw".as_ptr(),
        Some(to_g_callback_draw(on_draw_lock_squircle)),
        std::ptr::null_mut(),
        None,
        0,
    );
    area
}

/// Resolves the `bes-session-lock` executable path, supporting installed runtime and build trees.
pub fn resolve_bes_lock_binary() -> String {
    resolve_bes_binary("bes-session-lock")
}

/// Spawns the BesOS Lock Screen (`bes-session-lock`).
pub fn spawn_lock_screen() -> std::io::Result<std::process::Child> {
    let bin = resolve_bes_lock_binary();
    Command::new(bin).spawn()
}
