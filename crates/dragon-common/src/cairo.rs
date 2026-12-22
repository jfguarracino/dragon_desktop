//! Runtime Cairo & Pango dispatch table resolved dynamically via `RTLD_NEXT`.

use crate::sys::{resolve_next, resolve_sym};
use std::f64::consts::PI;
use std::ffi::{c_char, c_int, c_void};
use std::mem::transmute;

pub const CAIRO_STATUS_SUCCESS: c_int = 0;
pub const CAIRO_FORMAT_ARGB32: c_int = 0;
pub const CAIRO_OPERATOR_CLEAR: c_int = 0;
pub const CAIRO_OPERATOR_SOURCE: c_int = 1;
pub const CAIRO_OPERATOR_OVER: c_int = 2;
pub const CAIRO_FILTER_BEST: c_int = 2;
pub const CAIRO_FILL_RULE_EVEN_ODD: c_int = 1;
pub const CAIRO_LINE_CAP_ROUND: c_int = 1;
pub const CAIRO_LINE_JOIN_ROUND: c_int = 1;
pub const CAIRO_FONT_SLANT_NORMAL: c_int = 0;
pub const CAIRO_FONT_WEIGHT_NORMAL: c_int = 0;
pub const CAIRO_FONT_WEIGHT_BOLD: c_int = 1;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CairoMatrix {
    pub xx: f64,
    pub yx: f64,
    pub xy: f64,
    pub yy: f64,
    pub x0: f64,
    pub y0: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CairoTextExtents {
    pub x_bearing: f64,
    pub y_bearing: f64,
    pub width: f64,
    pub height: f64,
    pub x_advance: f64,
    pub y_advance: f64,
}

#[derive(Clone, Copy)]
pub struct CairoApi {
    pub create: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    pub get_target: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub surface_status: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub surface_flush: Option<unsafe extern "C" fn(*mut c_void)>,
    pub surface_mark_dirty: Option<unsafe extern "C" fn(*mut c_void)>,
    pub surface_destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    pub image_surface_create: Option<unsafe extern "C" fn(c_int, c_int, c_int) -> *mut c_void>,
    pub image_surface_create_for_data:
        Option<unsafe extern "C" fn(*mut u8, c_int, c_int, c_int, c_int) -> *mut c_void>,
    pub image_surface_create_from_png: Option<unsafe extern "C" fn(*const c_char) -> *mut c_void>,
    pub image_surface_get_width: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub image_surface_get_height: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub image_surface_get_stride: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub image_surface_get_data: Option<unsafe extern "C" fn(*mut c_void) -> *const u8>,
    pub save: Option<unsafe extern "C" fn(*mut c_void)>,
    pub restore: Option<unsafe extern "C" fn(*mut c_void)>,
    pub identity_matrix: Option<unsafe extern "C" fn(*mut c_void)>,
    pub translate: Option<unsafe extern "C" fn(*mut c_void, f64, f64)>,
    pub scale: Option<unsafe extern "C" fn(*mut c_void, f64, f64)>,
    pub set_operator: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    pub set_fill_rule: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    pub set_source_rgba: Option<unsafe extern "C" fn(*mut c_void, f64, f64, f64, f64)>,
    pub set_source_rgb: Option<unsafe extern "C" fn(*mut c_void, f64, f64, f64)>,
    pub set_source_surface: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, f64, f64)>,
    pub get_source: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub pattern_set_filter: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    pub new_path: Option<unsafe extern "C" fn(*mut c_void)>,
    pub new_sub_path: Option<unsafe extern "C" fn(*mut c_void)>,
    pub close_path: Option<unsafe extern "C" fn(*mut c_void)>,
    pub arc: Option<unsafe extern "C" fn(*mut c_void, f64, f64, f64, f64, f64)>,
    pub arc_negative: Option<unsafe extern "C" fn(*mut c_void, f64, f64, f64, f64, f64)>,
    pub move_to: Option<unsafe extern "C" fn(*mut c_void, f64, f64)>,
    pub line_to: Option<unsafe extern "C" fn(*mut c_void, f64, f64)>,
    pub rectangle: Option<unsafe extern "C" fn(*mut c_void, f64, f64, f64, f64)>,
    pub clip: Option<unsafe extern "C" fn(*mut c_void)>,
    pub reset_clip: Option<unsafe extern "C" fn(*mut c_void)>,
    pub paint: Option<unsafe extern "C" fn(*mut c_void)>,
    pub fill: Option<unsafe extern "C" fn(*mut c_void)>,
    pub fill_preserve: Option<unsafe extern "C" fn(*mut c_void)>,
    pub stroke: Option<unsafe extern "C" fn(*mut c_void)>,
    pub set_line_width: Option<unsafe extern "C" fn(*mut c_void, f64)>,
    pub set_line_cap: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    pub set_line_join: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    pub select_font_face: Option<unsafe extern "C" fn(*mut c_void, *const c_char, c_int, c_int)>,
    pub set_font_size: Option<unsafe extern "C" fn(*mut c_void, f64)>,
    pub text_extents:
        Option<unsafe extern "C" fn(*mut c_void, *const c_char, *mut CairoTextExtents)>,
    pub show_text: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    pub get_matrix: Option<unsafe extern "C" fn(*mut c_void, *mut CairoMatrix)>,
    pub clip_extents:
        Option<unsafe extern "C" fn(*mut c_void, *mut f64, *mut f64, *mut f64, *mut f64)>,
    pub pango_layout_set_text: Option<unsafe extern "C" fn(*mut c_void, *const c_char, c_int)>,
}

unsafe fn opt_fn<T: Copy>(ptr: *mut c_void) -> Option<T> {
    if ptr.is_null() {
        None
    } else {
        Some(*(&ptr as *const *mut c_void as *const T))
    }
}

impl CairoApi {
    pub const fn empty() -> Self {
        Self {
            create: None,
            destroy: None,
            get_target: None,
            surface_status: None,
            surface_flush: None,
            surface_mark_dirty: None,
            surface_destroy: None,
            image_surface_create: None,
            image_surface_create_for_data: None,
            image_surface_create_from_png: None,
            image_surface_get_width: None,
            image_surface_get_height: None,
            image_surface_get_stride: None,
            image_surface_get_data: None,
            save: None,
            restore: None,
            identity_matrix: None,
            translate: None,
            scale: None,
            set_operator: None,
            set_fill_rule: None,
            set_source_rgba: None,
            set_source_rgb: None,
            set_source_surface: None,
            get_source: None,
            pattern_set_filter: None,
            new_path: None,
            new_sub_path: None,
            close_path: None,
            arc: None,
            arc_negative: None,
            move_to: None,
            line_to: None,
            rectangle: None,
            clip: None,
            reset_clip: None,
            paint: None,
            fill: None,
            fill_preserve: None,
            stroke: None,
            set_line_width: None,
            set_line_cap: None,
            set_line_join: None,
            select_font_face: None,
            set_font_size: None,
            text_extents: None,
            show_text: None,
            get_matrix: None,
            clip_extents: None,
            pango_layout_set_text: None,
        }
    }

    /// Populates missing function pointers dynamically without recursing into local hooks.
    ///
    /// # Safety
    /// Calls `dlsym` across loaded shared objects in the current process.
    pub unsafe fn resolve_missing(&mut self) {
        macro_rules! load {
            ($field:ident, $resolver:ident, $sym:literal) => {
                if self.$field.is_none() {
                    self.$field = opt_fn($resolver($sym));
                }
            };
        }

        load!(create, resolve_next, b"cairo_create\0");
        load!(destroy, resolve_next, b"cairo_destroy\0");
        load!(get_target, resolve_sym, b"cairo_get_target\0");
        load!(surface_status, resolve_sym, b"cairo_surface_status\0");
        load!(surface_flush, resolve_sym, b"cairo_surface_flush\0");
        load!(surface_mark_dirty, resolve_sym, b"cairo_surface_mark_dirty\0");
        load!(surface_destroy, resolve_sym, b"cairo_surface_destroy\0");
        load!(image_surface_create, resolve_sym, b"cairo_image_surface_create\0");
        load!(image_surface_create_for_data, resolve_sym, b"cairo_image_surface_create_for_data\0");
        load!(image_surface_create_from_png, resolve_sym, b"cairo_image_surface_create_from_png\0");
        load!(image_surface_get_width, resolve_sym, b"cairo_image_surface_get_width\0");
        load!(image_surface_get_height, resolve_sym, b"cairo_image_surface_get_height\0");
        load!(image_surface_get_stride, resolve_sym, b"cairo_image_surface_get_stride\0");
        load!(image_surface_get_data, resolve_sym, b"cairo_image_surface_get_data\0");
        load!(save, resolve_sym, b"cairo_save\0");
        load!(restore, resolve_sym, b"cairo_restore\0");
        load!(identity_matrix, resolve_sym, b"cairo_identity_matrix\0");
        load!(translate, resolve_sym, b"cairo_translate\0");
        load!(scale, resolve_sym, b"cairo_scale\0");
        load!(set_operator, resolve_next, b"cairo_set_operator\0");
        load!(set_fill_rule, resolve_sym, b"cairo_set_fill_rule\0");
        load!(set_source_rgba, resolve_next, b"cairo_set_source_rgba\0");
        load!(set_source_rgb, resolve_next, b"cairo_set_source_rgb\0");
        load!(set_source_surface, resolve_sym, b"cairo_set_source_surface\0");
        load!(get_source, resolve_sym, b"cairo_get_source\0");
        load!(pattern_set_filter, resolve_sym, b"cairo_pattern_set_filter\0");
        load!(new_path, resolve_sym, b"cairo_new_path\0");
        load!(new_sub_path, resolve_sym, b"cairo_new_sub_path\0");
        load!(close_path, resolve_sym, b"cairo_close_path\0");
        load!(arc, resolve_sym, b"cairo_arc\0");
        load!(arc_negative, resolve_sym, b"cairo_arc_negative\0");
        load!(move_to, resolve_next, b"cairo_move_to\0");
        load!(line_to, resolve_sym, b"cairo_line_to\0");
        load!(rectangle, resolve_next, b"cairo_rectangle\0");
        load!(clip, resolve_sym, b"cairo_clip\0");
        load!(reset_clip, resolve_sym, b"cairo_reset_clip\0");
        load!(paint, resolve_next, b"cairo_paint\0");
        load!(fill, resolve_next, b"cairo_fill\0");
        load!(fill_preserve, resolve_sym, b"cairo_fill_preserve\0");
        load!(stroke, resolve_sym, b"cairo_stroke\0");
        load!(set_line_width, resolve_next, b"cairo_set_line_width\0");
        load!(set_line_cap, resolve_sym, b"cairo_set_line_cap\0");
        load!(set_line_join, resolve_sym, b"cairo_set_line_join\0");
        load!(select_font_face, resolve_next, b"cairo_select_font_face\0");
        load!(set_font_size, resolve_sym, b"cairo_set_font_size\0");
        load!(text_extents, resolve_sym, b"cairo_text_extents\0");
        load!(show_text, resolve_next, b"cairo_show_text\0");
        load!(get_matrix, resolve_sym, b"cairo_get_matrix\0");
        load!(clip_extents, resolve_sym, b"cairo_clip_extents\0");
        load!(pango_layout_set_text, resolve_next, b"pango_layout_set_text\0");
    }

    /// Appends a rounded rectangle subpath (`rad <= 0.5` degrades cleanly to `rectangle`).
    ///
    /// # Safety
    /// `cr` must be a valid, non-null `cairo_t*` pointer.
    pub unsafe fn rounded_rect_path(&self, cr: *mut c_void, x: f64, y: f64, w: f64, h: f64, rad: f64) {
        if rad <= 0.5 {
            if let Some(f) = self.rectangle {
                f(cr, x, y, w, h);
            }
            return;
        }
        let r = rad.min(w * 0.5).min(h * 0.5);
        let deg = PI / 180.0;
        if let (Some(nsub), Some(arc), Some(close)) = (self.new_sub_path, self.arc, self.close_path)
        {
            nsub(cr);
            arc(cr, x + w - r, y + r, r, -90.0 * deg, 0.0);
            arc(cr, x + w - r, y + h - r, r, 0.0, 90.0 * deg);
            arc(cr, x + r, y + h - r, r, 90.0 * deg, 180.0 * deg);
            arc(cr, x + r, y + r, r, 180.0 * deg, 270.0 * deg);
            close(cr);
        } else if let Some(f) = self.rectangle {
            f(cr, x, y, w, h);
        }
    }
}

/// Ensures `transmute` stays checked against size invariants in `CairoApi`.
const _: fn(*mut c_void) = {
    unsafe fn check(p: *mut c_void) {
        let _: unsafe extern "C" fn(*mut c_void) = transmute(p);
    }
    |p| unsafe { check(p) }
};
