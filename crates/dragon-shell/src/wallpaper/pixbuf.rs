//! `libgdk_pixbuf-2.0.so.0` dynamic binding and raster image decoding to Cairo ARGB32 surfaces.

use super::{opt_sym, WallpaperImageApi};
use dragon_common::cairo::{CairoApi, CAIRO_FORMAT_ARGB32, CAIRO_STATUS_SUCCESS};
use dragon_common::sys::{dlopen, RTLD_LAZY};
use std::ffi::{c_char, c_int, c_void, CString};

pub(super) type GdkPixbufNewFromFileFn =
    unsafe extern "C" fn(*const c_char, *mut *mut c_void) -> *mut c_void;
pub(super) type GdkPixbufIntFn = unsafe extern "C" fn(*mut c_void) -> c_int;
pub(super) type GdkPixbufPixelsFn = unsafe extern "C" fn(*mut c_void) -> *const u8;

impl WallpaperImageApi {
    unsafe fn ensure_pixbuf(&mut self) {
        if self.pixbuf_probed {
            return;
        }
        self.pixbuf_probed = true;
        self.ensure_gobject();
        let h = dlopen(c"libgdk_pixbuf-2.0.so.0".as_ptr(), RTLD_LAZY);
        if !h.is_null() {
            self.pixbuf_new_from_file = opt_sym(h, b"gdk_pixbuf_new_from_file\0");
            self.pixbuf_get_width = opt_sym(h, b"gdk_pixbuf_get_width\0");
            self.pixbuf_get_height = opt_sym(h, b"gdk_pixbuf_get_height\0");
            self.pixbuf_get_rowstride = opt_sym(h, b"gdk_pixbuf_get_rowstride\0");
            self.pixbuf_get_n_channels = opt_sym(h, b"gdk_pixbuf_get_n_channels\0");
            self.pixbuf_get_pixels = opt_sym(h, b"gdk_pixbuf_get_pixels\0");
        }
    }

    /// Loads any raster image supported by `gdk-pixbuf` (JPEG, WebP, BMP, GIF, PNG)
    /// into a fresh Cairo `ARGB32` image surface. Caller must destroy the returned surface.
    ///
    /// # Safety
    /// Caller must hold any reentrancy guard if `gdk-pixbuf` delegates to `librsvg`.
    pub unsafe fn load_pixbuf_surface(&mut self, api: &CairoApi, path: &str) -> *mut c_void {
        self.ensure_pixbuf();
        let (
            Some(pb_new),
            Some(pb_w),
            Some(pb_h),
            Some(pb_stride),
            Some(pb_ch),
            Some(pb_px),
        ) = (
            self.pixbuf_new_from_file,
            self.pixbuf_get_width,
            self.pixbuf_get_height,
            self.pixbuf_get_rowstride,
            self.pixbuf_get_n_channels,
            self.pixbuf_get_pixels,
        )
        else {
            return std::ptr::null_mut();
        };
        let (Some(cs_create), Some(s_status), Some(s_data), Some(s_stride), Some(s_destroy)) = (
            api.image_surface_create,
            api.surface_status,
            api.image_surface_get_data,
            api.image_surface_get_stride,
            api.surface_destroy,
        ) else {
            return std::ptr::null_mut();
        };

        let Ok(c_path) = CString::new(path) else {
            return std::ptr::null_mut();
        };
        let pb = pb_new(c_path.as_ptr(), std::ptr::null_mut());
        if pb.is_null() {
            return std::ptr::null_mut();
        }

        let w = pb_w(pb);
        let h = pb_h(pb);
        let src_stride = pb_stride(pb);
        let n_ch = pb_ch(pb);
        let src_ptr = pb_px(pb);

        let mut out_surf = std::ptr::null_mut();
        if w > 0 && h > 0 && src_stride > 0 && (n_ch == 3 || n_ch == 4) && !src_ptr.is_null() {
            let surf = cs_create(CAIRO_FORMAT_ARGB32, w, h);
            if !surf.is_null() && s_status(surf) == CAIRO_STATUS_SUCCESS {
                if let Some(flush) = api.surface_flush {
                    flush(surf);
                }
                let dst_ptr = s_data(surf) as *mut u8;
                let dst_stride = s_stride(surf);
                if !dst_ptr.is_null() && dst_stride >= w * 4 {
                    for y in 0..(h as usize) {
                        let srow = src_ptr.add(y * src_stride as usize);
                        let drow = dst_ptr.add(y * dst_stride as usize);
                        if n_ch == 3 {
                            for x in 0..(w as usize) {
                                let r = *srow.add(x * 3);
                                let g = *srow.add(x * 3 + 1);
                                let b = *srow.add(x * 3 + 2);
                                *drow.add(x * 4) = b;
                                *drow.add(x * 4 + 1) = g;
                                *drow.add(x * 4 + 2) = r;
                                *drow.add(x * 4 + 3) = 255;
                            }
                        } else {
                            for x in 0..(w as usize) {
                                let r = *srow.add(x * 4) as u16;
                                let g = *srow.add(x * 4 + 1) as u16;
                                let b = *srow.add(x * 4 + 2) as u16;
                                let a = *srow.add(x * 4 + 3) as u16;
                                // Cairo ARGB32 on little-endian stores premultiplied [B, G, R, A]
                                *drow.add(x * 4) = ((b * a + 127) / 255) as u8;
                                *drow.add(x * 4 + 1) = ((g * a + 127) / 255) as u8;
                                *drow.add(x * 4 + 2) = ((r * a + 127) / 255) as u8;
                                *drow.add(x * 4 + 3) = a as u8;
                            }
                        }
                    }
                    if let Some(mark_dirty) = api.surface_mark_dirty {
                        mark_dirty(surf);
                    }
                    out_surf = surf;
                } else {
                    s_destroy(surf);
                }
            } else if !surf.is_null() {
                s_destroy(surf);
            }
        }

        if let Some(unref) = self.g_object_unref {
            unref(pb);
        }
        out_surf
    }
}
