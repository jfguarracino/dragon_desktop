//! Direct C-ABI bindings for `libgdk-3.so.0`, `libgdk_pixbuf-2.0.so.0`, and `libcairo.so.2`.

use std::ffi::{c_char, c_void};

use super::types::{gboolean, CairoTextExtents};

#[link(name = ":libgdk-3.so.0")]
extern "C" {
    pub fn gdk_display_get_default() -> *mut c_void;
    pub fn gdk_display_get_default_screen(display: *mut c_void) -> *mut c_void;

    /// Returns the RGBA visual on a GDK screen for hardware-transparent CSD corners.
    pub fn gdk_screen_get_rgba_visual(screen: *mut c_void) -> *mut c_void;

    /// Sets a GdkPixbuf as the source pattern on a Cairo context at `(pixbuf_x, pixbuf_y)`.
    pub fn gdk_cairo_set_source_pixbuf(
        cr: *mut c_void,
        pixbuf: *mut c_void,
        pixbuf_x: f64,
        pixbuf_y: f64,
    );
}

#[link(name = ":libgdk_pixbuf-2.0.so.0")]
extern "C" {
    /// Reads image header dimensions without decoding full pixel data.
    pub fn gdk_pixbuf_get_file_info(
        filename: *const c_char,
        width: *mut i32,
        height: *mut i32,
    ) -> *mut c_void;

    pub fn gdk_pixbuf_new_from_file_at_scale(
        filename: *const c_char,
        width: i32,
        height: i32,
        preserve_aspect_ratio: gboolean,
        error: *mut *mut c_void,
    ) -> *mut c_void;

    pub fn gdk_pixbuf_savev(
        pixbuf: *mut c_void,
        filename: *const c_char,
        type_: *const c_char,
        option_keys: *mut *mut c_char,
        option_values: *mut *mut c_char,
        error: *mut *mut c_void,
    ) -> gboolean;

    pub fn gdk_pixbuf_new_from_file(
        filename: *const c_char,
        error: *mut *mut c_void,
    ) -> *mut c_void;

    pub fn gdk_pixbuf_new_from_data(
        data: *const u8,
        colorspace: i32,
        has_alpha: gboolean,
        bits_per_sample: i32,
        width: i32,
        height: i32,
        rowstride: i32,
        destroy_fn: Option<unsafe extern "C" fn(*mut u8, *mut c_void)>,
        destroy_fn_data: *mut c_void,
    ) -> *mut c_void;

    /// Encodes a GdkPixbuf into a GLib-allocated buffer (must be freed with `g_free`).
    pub fn gdk_pixbuf_save_to_bufferv(
        pixbuf: *mut c_void,
        buffer: *mut *mut u8,
        buffer_size: *mut usize,
        type_: *const c_char,
        option_keys: *mut *mut c_char,
        option_values: *mut *mut c_char,
        error: *mut *mut c_void,
    ) -> gboolean;

    pub fn gdk_pixbuf_get_width(pixbuf: *mut c_void) -> i32;
    pub fn gdk_pixbuf_get_height(pixbuf: *mut c_void) -> i32;
    pub fn gdk_pixbuf_get_pixels(pixbuf: *mut c_void) -> *const u8;
    pub fn gdk_pixbuf_get_rowstride(pixbuf: *mut c_void) -> i32;
    pub fn gdk_pixbuf_get_n_channels(pixbuf: *mut c_void) -> i32;

    pub fn gdk_pixbuf_loader_new_with_type(
        image_type: *const c_char,
        error: *mut *mut c_void,
    ) -> *mut c_void;
    pub fn gdk_pixbuf_loader_set_size(loader: *mut c_void, width: i32, height: i32);
    pub fn gdk_pixbuf_loader_write(
        loader: *mut c_void,
        buf: *const u8,
        count: usize,
        error: *mut *mut c_void,
    ) -> gboolean;
    pub fn gdk_pixbuf_loader_close(loader: *mut c_void, error: *mut *mut c_void) -> gboolean;

    /// Returns the decoded GdkPixbuf owned by the loader (caller must `g_object_ref` to retain).
    pub fn gdk_pixbuf_loader_get_pixbuf(loader: *mut c_void) -> *mut c_void;

    /// Scales a GdkPixbuf (`interp_type`: `2 = GDK_INTERP_BILINEAR`).
    pub fn gdk_pixbuf_scale_simple(
        src: *mut c_void,
        dest_width: i32,
        dest_height: i32,
        interp_type: i32,
    ) -> *mut c_void;

    /// Rotates a GdkPixbuf by a multiple of 90 degrees (`0`, `90`, `180`, `270`).
    pub fn gdk_pixbuf_rotate_simple(src: *mut c_void, angle: i32) -> *mut c_void;

    /// Flips a GdkPixbuf horizontally (`horizontal = 1`) or vertically (`horizontal = 0`).
    pub fn gdk_pixbuf_flip(src: *mut c_void, horizontal: gboolean) -> *mut c_void;
}

#[link(name = ":libcairo.so.2")]
extern "C" {
    pub fn cairo_save(cr: *mut c_void);
    pub fn cairo_restore(cr: *mut c_void);
    pub fn cairo_set_source_rgba(cr: *mut c_void, red: f64, green: f64, blue: f64, alpha: f64);
    pub fn cairo_new_path(cr: *mut c_void);
    pub fn cairo_new_sub_path(cr: *mut c_void);
    pub fn cairo_close_path(cr: *mut c_void);
    pub fn cairo_arc(cr: *mut c_void, xc: f64, yc: f64, radius: f64, angle1: f64, angle2: f64);
    pub fn cairo_arc_negative(
        cr: *mut c_void,
        xc: f64,
        yc: f64,
        radius: f64,
        angle1: f64,
        angle2: f64,
    );
    pub fn cairo_rectangle(cr: *mut c_void, x: f64, y: f64, width: f64, height: f64);
    pub fn cairo_move_to(cr: *mut c_void, x: f64, y: f64);
    pub fn cairo_line_to(cr: *mut c_void, x: f64, y: f64);
    pub fn cairo_clip(cr: *mut c_void);
    pub fn cairo_paint(cr: *mut c_void);
    pub fn cairo_translate(cr: *mut c_void, tx: f64, ty: f64);
    pub fn cairo_scale(cr: *mut c_void, sx: f64, sy: f64);
    pub fn cairo_fill(cr: *mut c_void);
    pub fn cairo_fill_preserve(cr: *mut c_void);
    pub fn cairo_stroke(cr: *mut c_void);
    pub fn cairo_set_line_width(cr: *mut c_void, width: f64);
    pub fn cairo_set_line_cap(cr: *mut c_void, line_cap: i32);
    pub fn cairo_set_line_join(cr: *mut c_void, line_join: i32);
    pub fn cairo_set_dash(cr: *mut c_void, dashes: *const f64, num_dashes: i32, offset: f64);
    pub fn cairo_pattern_create_linear(x0: f64, y0: f64, x1: f64, y1: f64) -> *mut c_void;
    pub fn cairo_pattern_add_color_stop_rgba(
        pattern: *mut c_void,
        offset: f64,
        red: f64,
        green: f64,
        blue: f64,
        alpha: f64,
    );
    pub fn cairo_set_source(cr: *mut c_void, source: *mut c_void);
    pub fn cairo_pattern_destroy(pattern: *mut c_void);
    pub fn cairo_select_font_face(
        cr: *mut c_void,
        family: *const c_char,
        slant: i32,
        weight: i32,
    );
    pub fn cairo_set_font_size(cr: *mut c_void, size: f64);
    pub fn cairo_text_extents(cr: *mut c_void, utf8: *const c_char, extents: *mut CairoTextExtents);
    pub fn cairo_show_text(cr: *mut c_void, utf8: *const c_char);
}
