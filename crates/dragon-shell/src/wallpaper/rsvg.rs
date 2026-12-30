//! `librsvg-2.so.2` dynamic binding and SVG rendering into Cairo contexts/surfaces.

use super::{compute_aspect_fill_rect, compute_aspect_fit_rect, opt_sym, WallpaperImageApi};
use dragon_common::accent::{is_system_accent_svg, recolor_system_svg_bytes, AccentColor};
use dragon_common::cairo::{CairoApi, CAIRO_OPERATOR_OVER, CAIRO_OPERATOR_SOURCE};
use dragon_common::config::Rgb;
use dragon_common::sys::{dlopen, RTLD_LAZY};
use std::ffi::{c_char, c_int, c_void, CString};
use std::fs;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct RsvgRectangle {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

pub(super) type RsvgNewFromFileFn =
    unsafe extern "C" fn(*const c_char, *mut *mut c_void) -> *mut c_void;
pub(super) type RsvgNewFromDataFn =
    unsafe extern "C" fn(*const u8, usize, *mut *mut c_void) -> *mut c_void;
pub(super) type RsvgGetIntrinsicDimsFn = unsafe extern "C" fn(
    *mut c_void,
    *mut c_int,
    *mut c_void,
    *mut c_int,
    *mut c_void,
    *mut c_int,
    *mut RsvgRectangle,
);
pub(super) type RsvgGetIntrinsicPxFn = unsafe extern "C" fn(*mut c_void, *mut f64, *mut f64) -> c_int;
pub(super) type RsvgRenderDocFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *const RsvgRectangle, *mut *mut c_void) -> c_int;

impl WallpaperImageApi {
    unsafe fn ensure_rsvg(&mut self) {
        if self.rsvg_probed {
            return;
        }
        self.rsvg_probed = true;
        self.ensure_gobject();
        let h = dlopen(c"librsvg-2.so.2".as_ptr(), RTLD_LAZY);
        if !h.is_null() {
            self.rsvg_new_from_file = opt_sym(h, b"rsvg_handle_new_from_file\0");
            self.rsvg_new_from_data = opt_sym(h, b"rsvg_handle_new_from_data\0");
            self.rsvg_get_intrinsic_dims = opt_sym(h, b"rsvg_handle_get_intrinsic_dimensions\0");
            self.rsvg_get_intrinsic_px =
                opt_sym(h, b"rsvg_handle_get_intrinsic_size_in_pixels\0");
            self.rsvg_render_doc = opt_sym(h, b"rsvg_handle_render_document\0");
        }
    }

    unsafe fn measure_rsvg_dims(&self, handle: *mut c_void) -> (f64, f64) {
        let mut src_w = 0.0f64;
        let mut src_h = 0.0f64;
        if let Some(get_dims) = self.rsvg_get_intrinsic_dims {
            let mut has_vb: c_int = 0;
            let mut vb = RsvgRectangle::default();
            get_dims(
                handle,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut has_vb,
                &mut vb,
            );
            if has_vb != 0 && vb.width > 0.0 && vb.height > 0.0 {
                src_w = vb.width;
                src_h = vb.height;
            }
        }
        if (src_w <= 0.0 || src_h <= 0.0) && self.rsvg_get_intrinsic_px.is_some() {
            let mut pw = 0.0f64;
            let mut ph = 0.0f64;
            if let Some(get_px) = self.rsvg_get_intrinsic_px {
                if get_px(handle, &mut pw, &mut ph) != 0 && pw > 0.0 && ph > 0.0 {
                    src_w = pw;
                    src_h = ph;
                }
            }
        }
        (src_w, src_h)
    }

    /// Renders in-memory `.svg` bytes cleanly into `(x, y, target_w, target_h)` on `cr`.
    ///
    /// # Safety
    /// `cr` must be a valid `cairo_t*`, and callers in intercepted contexts must hold
    /// `InternalCairoGuard` so temporary Cairo contexts inside `librsvg` do not reenter.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn render_svg_bytes_scaled(
        &mut self,
        cr: *mut c_void,
        svg_bytes: &[u8],
        x: f64,
        y: f64,
        target_w: f64,
        target_h: f64,
    ) -> bool {
        if cr.is_null() || svg_bytes.is_empty() || target_w <= 0.0 || target_h <= 0.0 {
            return false;
        }
        self.ensure_rsvg();
        let (Some(new_from_data), Some(render_doc)) =
            (self.rsvg_new_from_data, self.rsvg_render_doc)
        else {
            return false;
        };
        let handle = new_from_data(svg_bytes.as_ptr(), svg_bytes.len(), std::ptr::null_mut());
        if handle.is_null() {
            return false;
        }
        let (src_w, src_h) = self.measure_rsvg_dims(handle);
        let (vx, vy, vw, vh) = compute_aspect_fit_rect(src_w, src_h, x, y, target_w, target_h);
        let viewport = RsvgRectangle {
            x: vx,
            y: vy,
            width: vw,
            height: vh,
        };
        let ok = render_doc(handle, cr, &viewport, std::ptr::null_mut()) != 0;
        if let Some(unref) = self.g_object_unref {
            unref(handle);
        }
        ok
    }

    /// Renders an `.svg` file directly into `(x, y, target_w, target_h)` on `cr`
    /// while preserving aspect ratio.
    ///
    /// # Safety
    /// `cr` must be a valid `cairo_t*`, and callers in intercepted contexts must hold
    /// `InternalCairoGuard` so temporary Cairo contexts inside `librsvg` do not reenter.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn render_svg_file_scaled(
        &mut self,
        cr: *mut c_void,
        path: &str,
        x: f64,
        y: f64,
        target_w: f64,
        target_h: f64,
    ) -> bool {
        if cr.is_null() || path.is_empty() || target_w <= 0.0 || target_h <= 0.0 {
            return false;
        }
        self.ensure_rsvg();
        let (Some(new_from_file), Some(render_doc)) =
            (self.rsvg_new_from_file, self.rsvg_render_doc)
        else {
            return false;
        };
        let handle = if self.active_accent != AccentColor::Teal && is_system_accent_svg(path) {
            if let (Some(new_from_data), Ok(raw)) = (self.rsvg_new_from_data, fs::read(path)) {
                let recolored = recolor_system_svg_bytes(&raw, self.active_accent, self.active_dark);
                new_from_data(recolored.as_ptr(), recolored.len(), std::ptr::null_mut())
            } else {
                let Ok(c_path) = CString::new(path) else {
                    return false;
                };
                new_from_file(c_path.as_ptr(), std::ptr::null_mut())
            }
        } else {
            let Ok(c_path) = CString::new(path) else {
                return false;
            };
            new_from_file(c_path.as_ptr(), std::ptr::null_mut())
        };
        if handle.is_null() {
            return false;
        }
        let (src_w, src_h) = self.measure_rsvg_dims(handle);
        let (vx, vy, vw, vh) = compute_aspect_fit_rect(src_w, src_h, x, y, target_w, target_h);
        let viewport = RsvgRectangle {
            x: vx,
            y: vy,
            width: vw,
            height: vh,
        };
        let ok = render_doc(handle, cr, &viewport, std::ptr::null_mut()) != 0;
        if let Some(unref) = self.g_object_unref {
            unref(handle);
        }
        ok
    }

    /// Renders an `.svg` file directly onto `dst_surface` (`w × h`) at native vector resolution
    /// using aspect-fill (`scale-crop`, centered) over a solid `bg` backdrop.
    ///
    /// # Safety
    /// Caller must hold any reentrancy guard around intercepted `cairo_destroy` before calling,
    /// because `librsvg` may create and destroy temporary Cairo contexts internally.
    pub unsafe fn render_svg_to_surface(
        &mut self,
        api: &CairoApi,
        dst_surface: *mut c_void,
        w: i32,
        h: i32,
        bg: Rgb,
        path: &str,
    ) -> bool {
        if dst_surface.is_null() || w <= 0 || h <= 0 {
            return false;
        }
        self.ensure_rsvg();
        let (Some(new_from_file), Some(render_doc)) =
            (self.rsvg_new_from_file, self.rsvg_render_doc)
        else {
            return false;
        };
        let (
            Some(c_create),
            Some(c_destroy),
            Some(set_op),
            Some(set_rgba),
            Some(paint),
        ) = (
            api.create,
            api.destroy,
            api.set_operator,
            api.set_source_rgba,
            api.paint,
        )
        else {
            return false;
        };

        let handle = if self.active_accent != AccentColor::Teal && is_system_accent_svg(path) {
            if let (Some(new_from_data), Ok(raw)) = (self.rsvg_new_from_data, fs::read(path)) {
                let recolored = recolor_system_svg_bytes(&raw, self.active_accent, self.active_dark);
                new_from_data(recolored.as_ptr(), recolored.len(), std::ptr::null_mut())
            } else {
                let Ok(c_path) = CString::new(path) else {
                    return false;
                };
                new_from_file(c_path.as_ptr(), std::ptr::null_mut())
            }
        } else {
            let Ok(c_path) = CString::new(path) else {
                return false;
            };
            new_from_file(c_path.as_ptr(), std::ptr::null_mut())
        };
        if handle.is_null() {
            return false;
        }

        let (src_w, src_h) = self.measure_rsvg_dims(handle);
        let (vx, vy, vw, vh) = compute_aspect_fill_rect(src_w, src_h, w, h);
        let viewport = RsvgRectangle {
            x: vx,
            y: vy,
            width: vw,
            height: vh,
        };

        let mut ok = false;
        let cr = c_create(dst_surface);
        if !cr.is_null() {
            set_op(cr, CAIRO_OPERATOR_SOURCE);
            set_rgba(cr, bg.r, bg.g, bg.b, 1.0);
            paint(cr);
            set_op(cr, CAIRO_OPERATOR_OVER);
            ok = render_doc(handle, cr, &viewport, std::ptr::null_mut()) != 0;
            c_destroy(cr);
        }
        if let Some(unref) = self.g_object_unref {
            unref(handle);
        }
        ok
    }
}
