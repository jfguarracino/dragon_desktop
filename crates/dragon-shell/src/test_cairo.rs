//! Shared Cairo test dynamic-loading helper for unit tests in `desktop-icons-hook`.

use dragon_common::cairo::CairoApi;
use dragon_common::sys::{dlopen, dlsym, RTLD_LAZY};
use std::ffi::{c_char, c_void, CStr};

unsafe fn sym<T: Copy>(h: *mut c_void, name: &[u8]) -> Option<T> {
    let p = dlsym(h, name.as_ptr() as *const c_char);
    if p.is_null() {
        None
    } else {
        Some(*(&p as *const *mut c_void as *const T))
    }
}

/// Returns `true` if `soname` can be loaded via `dlopen(..., RTLD_LAZY)`.
///
/// # Safety
/// Calls dynamic linker `dlopen`.
pub unsafe fn has_shared_lib(soname: &CStr) -> bool {
    !dlopen(soname.as_ptr(), RTLD_LAZY).is_null()
}

/// Loads `libcairo.so.2` via `dlopen` and resolves all symbols needed by Cairo unit tests.
/// Returns `None` if `libcairo.so.2` is unavailable in the test environment.
///
/// # Safety
/// Calls `dlopen`/`dlsym` to load function pointers from `libcairo.so.2`.
pub unsafe fn load_cairo_api() -> Option<CairoApi> {
    let h = dlopen(c"libcairo.so.2".as_ptr(), RTLD_LAZY);
    if h.is_null() {
        return None;
    }
    let mut api = CairoApi::empty();
    macro_rules! load {
        ($field:ident, $name:literal) => {
            api.$field = sym(h, $name);
        };
    }
    load!(create, b"cairo_create\0");
    load!(destroy, b"cairo_destroy\0");
    load!(get_target, b"cairo_get_target\0");
    load!(surface_status, b"cairo_surface_status\0");
    load!(surface_flush, b"cairo_surface_flush\0");
    load!(surface_mark_dirty, b"cairo_surface_mark_dirty\0");
    load!(surface_destroy, b"cairo_surface_destroy\0");
    load!(image_surface_create, b"cairo_image_surface_create\0");
    load!(image_surface_create_for_data, b"cairo_image_surface_create_for_data\0");
    load!(image_surface_create_from_png, b"cairo_image_surface_create_from_png\0");
    load!(image_surface_get_width, b"cairo_image_surface_get_width\0");
    load!(image_surface_get_height, b"cairo_image_surface_get_height\0");
    load!(image_surface_get_stride, b"cairo_image_surface_get_stride\0");
    load!(image_surface_get_data, b"cairo_image_surface_get_data\0");
    load!(save, b"cairo_save\0");
    load!(restore, b"cairo_restore\0");
    load!(identity_matrix, b"cairo_identity_matrix\0");
    load!(translate, b"cairo_translate\0");
    load!(scale, b"cairo_scale\0");
    load!(get_matrix, b"cairo_get_matrix\0");
    load!(set_operator, b"cairo_set_operator\0");
    load!(set_fill_rule, b"cairo_set_fill_rule\0");
    load!(set_source_rgba, b"cairo_set_source_rgba\0");
    load!(set_source_rgb, b"cairo_set_source_rgb\0");
    load!(set_source_surface, b"cairo_set_source_surface\0");
    load!(get_source, b"cairo_get_source\0");
    load!(pattern_set_filter, b"cairo_pattern_set_filter\0");
    load!(new_path, b"cairo_new_path\0");
    load!(new_sub_path, b"cairo_new_sub_path\0");
    load!(close_path, b"cairo_close_path\0");
    load!(arc, b"cairo_arc\0");
    load!(arc_negative, b"cairo_arc_negative\0");
    load!(move_to, b"cairo_move_to\0");
    load!(line_to, b"cairo_line_to\0");
    load!(rectangle, b"cairo_rectangle\0");
    load!(clip, b"cairo_clip\0");
    load!(reset_clip, b"cairo_reset_clip\0");
    load!(paint, b"cairo_paint\0");
    load!(fill, b"cairo_fill\0");
    load!(fill_preserve, b"cairo_fill_preserve\0");
    load!(stroke, b"cairo_stroke\0");
    load!(set_line_width, b"cairo_set_line_width\0");
    load!(set_line_cap, b"cairo_set_line_cap\0");
    load!(set_line_join, b"cairo_set_line_join\0");
    load!(select_font_face, b"cairo_select_font_face\0");
    load!(set_font_size, b"cairo_set_font_size\0");
    load!(text_extents, b"cairo_text_extents\0");
    load!(show_text, b"cairo_show_text\0");
    Some(api)
}
