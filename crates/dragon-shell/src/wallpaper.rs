//! Native Vector SVG (`librsvg-2.so.2`) and Raster Photo (`libgdk_pixbuf-2.0.so.0`)
//! Desktop Wallpaper Renderer for BesOS (`libbesos-desktop-icons.so`).

pub mod blur;
mod pixbuf;
mod rsvg;
#[cfg(test)]
mod tests;

pub use blur::{box_blur_argb32, downscale_2x_argb32, paint_frosted_backdrop, FROSTED_BLUR_RADIUS};

use crate::icon_cache::{
    effective_device_scale, normalize_icon_px, IconCacheKey, IconSurfaceCache,
};
use dragon_common::accent::{is_system_accent_svg, recolor_system_svg_bytes, AccentColor};
use dragon_common::cairo::{CairoApi, CAIRO_FORMAT_ARGB32, CAIRO_STATUS_SUCCESS};
use dragon_common::icon_color::{load_recolored_svg_bytes_for_stem, AronnaxIconColor};
use dragon_common::sys::{dlopen, dlsym, RTLD_LAZY};
use std::ffi::{c_char, c_void};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

pub(super) type GObjectUnrefFn = unsafe extern "C" fn(*mut c_void);

pub(super) unsafe fn opt_sym<T: Copy>(handle: *mut c_void, name: &[u8]) -> Option<T> {
    if handle.is_null() {
        return None;
    }
    let p = dlsym(handle, name.as_ptr() as *const c_char);
    if p.is_null() {
        None
    } else {
        Some(*(&p as *const *mut c_void as *const T))
    }
}

/// Computes an aspect-preserving centered fill rectangle (`scale-crop`) matching
/// Weston's `background-type=scale-crop` geometry.
pub fn compute_aspect_fill_rect(
    src_w: f64,
    src_h: f64,
    dst_w: i32,
    dst_h: i32,
) -> (f64, f64, f64, f64) {
    let dw = dst_w.max(1) as f64;
    let dh = dst_h.max(1) as f64;
    if src_w <= 0.0 || src_h <= 0.0 {
        return (0.0, 0.0, dw, dh);
    }
    let sc = (dw / src_w).max(dh / src_h);
    let vw = src_w * sc;
    let vh = src_h * sc;
    let vx = (dw - vw) * 0.5;
    let vy = (dh - vh) * 0.5;
    (vx, vy, vw, vh)
}

/// Computes an aspect-preserving centered fit rectangle inside `(x, y, target_w, target_h)`.
pub fn compute_aspect_fit_rect(
    src_w: f64,
    src_h: f64,
    x: f64,
    y: f64,
    target_w: f64,
    target_h: f64,
) -> (f64, f64, f64, f64) {
    let dw = target_w.max(1.0);
    let dh = target_h.max(1.0);
    if src_w <= 0.0 || src_h <= 0.0 {
        return (x, y, dw, dh);
    }
    let sc = (dw / src_w).min(dh / src_h);
    let vw = src_w * sc;
    let vh = src_h * sc;
    let vx = x + (dw - vw) * 0.5;
    let vy = y + (dh - vh) * 0.5;
    (vx, vy, vw, vh)
}

/// Builds a content-sensitive cache key for `path` incorporating file size & mtime
/// so overwriting a custom `.svg` wallpaper in place triggers an immediate repaint.
pub fn wallpaper_cache_key(path: &str) -> String {
    if let Ok(meta) = fs::metadata(path) {
        format!(
            "{}|{}:{}.{}",
            path,
            meta.len(),
            meta.mtime(),
            meta.mtime_nsec()
        )
    } else {
        path.to_string()
    }
}

/// Returns true when `path` has an `.svg` extension (case-insensitive).
pub fn is_svg_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("svg"))
        .unwrap_or(false)
}

/// Returns true when `path` has a `.png` extension (case-insensitive).
pub fn is_png_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("png"))
        .unwrap_or(false)
}

/// Lazy `dlopen` dispatch table for `librsvg-2.so.2`, `libgdk_pixbuf-2.0.so.0`,
/// and `libgobject-2.0.so.0`.
pub struct WallpaperImageApi {
    rsvg_probed: bool,
    pixbuf_probed: bool,
    gobj_probed: bool,
    rsvg_new_from_file: Option<rsvg::RsvgNewFromFileFn>,
    rsvg_new_from_data: Option<rsvg::RsvgNewFromDataFn>,
    rsvg_get_intrinsic_dims: Option<rsvg::RsvgGetIntrinsicDimsFn>,
    rsvg_get_intrinsic_px: Option<rsvg::RsvgGetIntrinsicPxFn>,
    rsvg_render_doc: Option<rsvg::RsvgRenderDocFn>,
    pixbuf_new_from_file: Option<pixbuf::GdkPixbufNewFromFileFn>,
    pixbuf_get_width: Option<pixbuf::GdkPixbufIntFn>,
    pixbuf_get_height: Option<pixbuf::GdkPixbufIntFn>,
    pixbuf_get_rowstride: Option<pixbuf::GdkPixbufIntFn>,
    pixbuf_get_n_channels: Option<pixbuf::GdkPixbufIntFn>,
    pixbuf_get_pixels: Option<pixbuf::GdkPixbufPixelsFn>,
    g_object_unref: Option<GObjectUnrefFn>,
    icon_cache: Option<IconSurfaceCache>,
    blurred_bg_surface: *mut c_void,
    blurred_bg_w: i32,
    blurred_bg_h: i32,
    blurred_log_w: i32,
    blurred_log_h: i32,
    pub(super) active_accent: AccentColor,
    pub(super) active_dark: bool,
}

impl WallpaperImageApi {
    pub const fn empty() -> Self {
        Self {
            rsvg_probed: false,
            pixbuf_probed: false,
            gobj_probed: false,
            rsvg_new_from_file: None,
            rsvg_new_from_data: None,
            rsvg_get_intrinsic_dims: None,
            rsvg_get_intrinsic_px: None,
            rsvg_render_doc: None,
            pixbuf_new_from_file: None,
            pixbuf_get_width: None,
            pixbuf_get_height: None,
            pixbuf_get_rowstride: None,
            pixbuf_get_n_channels: None,
            pixbuf_get_pixels: None,
            g_object_unref: None,
            icon_cache: None,
            blurred_bg_surface: std::ptr::null_mut(),
            blurred_bg_w: 0,
            blurred_bg_h: 0,
            blurred_log_w: 0,
            blurred_log_h: 0,
            active_accent: AccentColor::Teal,
            active_dark: false,
        }
    }

    /// Updates the active system accent color and Light/Dark polarity used when
    /// recoloring native system SVG icons and built-in SVG wallpapers.
    pub fn set_active_accent(&mut self, accent: AccentColor, is_dark: bool) {
        self.active_accent = accent;
        self.active_dark = is_dark;
    }

    /// Rebuilds the cached pre-blurred wallpaper surface from `clean_bg` for logical desktop
    /// size `(log_w, log_h)`. One-time CPU work on wallpaper load or display resize; 0ms/frame after.
    ///
    /// # Safety
    /// `clean_bg` must be a valid Cairo image surface pointer.
    pub unsafe fn refresh_blurred_backdrop(
        &mut self,
        api: &CairoApi,
        clean_bg: *mut c_void,
        log_w: i32,
        log_h: i32,
    ) -> bool {
        if !self.blurred_bg_surface.is_null() {
            if let Some(destroy_surf) = api.surface_destroy {
                destroy_surf(self.blurred_bg_surface);
            }
            self.blurred_bg_surface = std::ptr::null_mut();
            self.blurred_bg_w = 0;
            self.blurred_bg_h = 0;
        }
        if let Some((surf, bw, bh)) =
            blur::build_blurred_cairo_surface(api, clean_bg, FROSTED_BLUR_RADIUS)
        {
            self.blurred_bg_surface = surf;
            self.blurred_bg_w = bw;
            self.blurred_bg_h = bh;
            self.blurred_log_w = log_w.max(1);
            self.blurred_log_h = log_h.max(1);
            true
        } else {
            false
        }
    }

    /// Returns `(blurred_surface, bw, bh, logical_desktop_w, logical_desktop_h)` if cached.
    #[inline]
    pub fn blurred_backdrop(&self) -> Option<(*mut c_void, i32, i32, i32, i32)> {
        if self.blurred_bg_surface.is_null() || self.blurred_bg_w <= 0 || self.blurred_bg_h <= 0 {
            None
        } else {
            Some((
                self.blurred_bg_surface,
                self.blurred_bg_w,
                self.blurred_bg_h,
                self.blurred_log_w,
                self.blurred_log_h,
            ))
        }
    }

    fn ensure_icon_cache(&mut self) -> &mut IconSurfaceCache {
        self.icon_cache.get_or_insert_with(IconSurfaceCache::new)
    }

    pub(super) unsafe fn ensure_gobject(&mut self) {
        if self.gobj_probed {
            return;
        }
        self.gobj_probed = true;
        let h = dlopen(c"libgobject-2.0.so.0".as_ptr(), RTLD_LAZY);
        self.g_object_unref = opt_sym(h, b"g_object_unref\0");
    }

    /// Cached `Path::exists()` check for system icon files.
    pub fn path_exists_cached(&mut self, path: &str) -> bool {
        self.ensure_icon_cache().path_exists_cached(path)
    }

    /// Draws a PNG icon at `(x, y, target_sz)` using a pre-rasterized in-memory ARGB32 surface
    /// matched to the active Cairo CTM device scale (used only for third-party raster icons).
    ///
    /// # Safety
    /// `cr` must be a valid `cairo_t*` and callers must hold `InternalCairoGuard`.
    pub unsafe fn draw_cached_png(
        &mut self,
        api: &CairoApi,
        cr: *mut c_void,
        path: &str,
        x: f64,
        y: f64,
        target_sz: f64,
    ) -> bool {
        if cr.is_null() || path.is_empty() || target_sz <= 0.0 {
            return false;
        }
        let dev_scale = effective_device_scale(api, cr);
        let px = normalize_icon_px((target_sz * dev_scale).round() as i32);
        let surf = self.ensure_icon_cache().get_or_load_png(api, path, px);
        if let Some(s) = surf {
            IconSurfaceCache::blit_surface(api, cr, s, x, y, px, target_sz);
            true
        } else {
            false
        }
    }

    /// Draws an `.svg` icon file at exact physical device resolution (`target_sz * dev_scale`),
    /// caching the pre-rasterized ARGB32 surface in memory so repeated frames are a 1:1 blit.
    ///
    /// # Safety
    /// `cr` must be a valid `cairo_t*` and callers must hold `InternalCairoGuard`.
    pub unsafe fn draw_cached_svg(
        &mut self,
        api: &CairoApi,
        cr: *mut c_void,
        path: &str,
        x: f64,
        y: f64,
        target_sz: f64,
    ) -> bool {
        if cr.is_null() || path.is_empty() || target_sz <= 0.0 {
            return false;
        }
        let dev_scale = effective_device_scale(api, cr);
        let px = normalize_icon_px((target_sz * dev_scale).round() as i32);
        let recolor = self.active_accent != AccentColor::Teal && is_system_accent_svg(path);
        let (acc_tag, dark_tag) = if recolor {
            (self.active_accent.as_str(), self.active_dark)
        } else {
            ("teal", false)
        };
        let key = IconCacheKey::svg_file(path, acc_tag, dark_tag, px);
        if let Some(cached) = self.ensure_icon_cache().get(&key) {
            return if let Some(s) = cached {
                IconSurfaceCache::blit_surface(api, cr, s, x, y, px, target_sz);
                true
            } else {
                false
            };
        }
        let recolored_bytes = if recolor {
            fs::read(path)
                .ok()
                .map(|raw| recolor_system_svg_bytes(&raw, self.active_accent, self.active_dark).into_owned())
        } else {
            None
        };
        let (Some(create_surf), Some(status_fn), Some(create_cr), Some(destroy_cr), Some(destroy_surf)) = (
            api.image_surface_create,
            api.surface_status,
            api.create,
            api.destroy,
            api.surface_destroy,
        ) else {
            return if let Some(ref b) = recolored_bytes {
                self.render_svg_bytes_scaled(cr, b, x, y, target_sz, target_sz)
            } else {
                self.render_svg_file_scaled(cr, path, x, y, target_sz, target_sz)
            };
        };
        let surf = create_surf(CAIRO_FORMAT_ARGB32, px, px);
        if surf.is_null() || status_fn(surf) != CAIRO_STATUS_SUCCESS {
            if !surf.is_null() {
                destroy_surf(surf);
            }
            return if let Some(ref b) = recolored_bytes {
                self.render_svg_bytes_scaled(cr, b, x, y, target_sz, target_sz)
            } else {
                self.render_svg_file_scaled(cr, path, x, y, target_sz, target_sz)
            };
        }
        let tmp_cr = create_cr(surf);
        let rendered = if !tmp_cr.is_null() {
            let ok = if let Some(ref b) = recolored_bytes {
                self.render_svg_bytes_scaled(tmp_cr, b, 0.0, 0.0, px as f64, px as f64)
            } else {
                self.render_svg_file_scaled(tmp_cr, path, 0.0, 0.0, px as f64, px as f64)
            };
            destroy_cr(tmp_cr);
            ok
        } else {
            false
        };
        if !rendered {
            destroy_surf(surf);
            self.ensure_icon_cache().insert(api, key, None);
            return false;
        }
        if let Some(flush) = api.surface_flush {
            flush(surf);
        }
        self.ensure_icon_cache().insert(api, key, Some(surf));
        IconSurfaceCache::blit_surface(api, cr, surf, x, y, px, target_sz);
        true
    }

    /// Draws an icon from `path`, rendering `.svg` files natively at physical device resolution
    /// via `librsvg` and falling back to PNG decoding only for third-party raster icons.
    ///
    /// # Safety
    /// `cr` must be a valid `cairo_t*` and callers must hold `InternalCairoGuard`.
    pub unsafe fn draw_cached_icon(
        &mut self,
        api: &CairoApi,
        cr: *mut c_void,
        path: &str,
        x: f64,
        y: f64,
        target_sz: f64,
    ) -> bool {
        if is_svg_path(path) {
            self.draw_cached_svg(api, cr, path, x, y, target_sz)
        } else {
            self.draw_cached_png(api, cr, path, x, y, target_sz)
        }
    }

    /// Draws a recolorable BesOS SVG icon using a pre-rasterized in-memory ARGB32 surface
    /// matched to the active Cairo CTM device scale, eliminating per-frame `librsvg` overhead.
    ///
    /// # Safety
    /// `cr` must be a valid `cairo_t*` and callers must hold `InternalCairoGuard`.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn draw_cached_recolored_svg(
        &mut self,
        api: &CairoApi,
        cr: *mut c_void,
        stem: &str,
        icon_color: AronnaxIconColor,
        x: f64,
        y: f64,
        target_sz: f64,
    ) -> bool {
        if cr.is_null() || stem.is_empty() || target_sz <= 0.0 {
            return false;
        }
        let dev_scale = effective_device_scale(api, cr);
        let px = normalize_icon_px((target_sz * dev_scale).round() as i32);
        let key = IconCacheKey::svg(
            stem,
            icon_color,
            self.active_accent.as_str(),
            self.active_accent != AccentColor::Teal && self.active_dark,
            px,
        );
        if let Some(cached) = self.ensure_icon_cache().get(&key) {
            return if let Some(s) = cached {
                IconSurfaceCache::blit_surface(api, cr, s, x, y, px, target_sz);
                true
            } else {
                false
            };
        }
        let Some(mut svg_bytes) = load_recolored_svg_bytes_for_stem(stem, icon_color) else {
            self.ensure_icon_cache().insert(api, key, None);
            return false;
        };
        if icon_color == AronnaxIconColor::Default && self.active_accent != AccentColor::Teal {
            svg_bytes = recolor_system_svg_bytes(&svg_bytes, self.active_accent, self.active_dark)
                .into_owned();
        }
        let (Some(create_surf), Some(status_fn), Some(create_cr), Some(destroy_cr), Some(destroy_surf)) = (
            api.image_surface_create,
            api.surface_status,
            api.create,
            api.destroy,
            api.surface_destroy,
        ) else {
            return self.render_svg_bytes_scaled(cr, &svg_bytes, x, y, target_sz, target_sz);
        };
        let surf = create_surf(CAIRO_FORMAT_ARGB32, px, px);
        if surf.is_null() || status_fn(surf) != CAIRO_STATUS_SUCCESS {
            if !surf.is_null() {
                destroy_surf(surf);
            }
            return self.render_svg_bytes_scaled(cr, &svg_bytes, x, y, target_sz, target_sz);
        }
        let tmp_cr = create_cr(surf);
        let rendered = if !tmp_cr.is_null() {
            let ok = self.render_svg_bytes_scaled(tmp_cr, &svg_bytes, 0.0, 0.0, px as f64, px as f64);
            destroy_cr(tmp_cr);
            ok
        } else {
            false
        };
        if !rendered {
            destroy_surf(surf);
            self.ensure_icon_cache().insert(api, key, None);
            return false;
        }
        if let Some(flush) = api.surface_flush {
            flush(surf);
        }
        self.ensure_icon_cache().insert(api, key, Some(surf));
        IconSurfaceCache::blit_surface(api, cr, surf, x, y, px, target_sz);
        true
    }
}
