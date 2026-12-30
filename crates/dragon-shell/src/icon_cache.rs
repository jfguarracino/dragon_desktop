//! Bounded in-memory ARGB32 Cairo surface cache for Taskbar, Start Menu, Desktop,
//! and Workspace Overview icons (`libbesos-desktop-icons.so`).
//!
//! Eliminates repeated disk PNG decoding, `stat()` existence probes, and `librsvg`
//! XML parsing/tessellation when repainting the panel with many open windows or
//! animating/hovering the Start Menu.

use dragon_common::cairo::{
    CairoApi, CairoMatrix, CAIRO_FILTER_BEST, CAIRO_FORMAT_ARGB32, CAIRO_OPERATOR_OVER,
    CAIRO_STATUS_SUCCESS,
};
use dragon_common::icon_color::{normalize_icon_stem, AronnaxIconColor};
use std::collections::HashMap;
use std::ffi::{c_void, CString};
use std::path::Path;

const MAX_ICON_SURFACES: usize = 256;
const MAX_PATH_PROBES: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum IconCacheKind {
    Png(String),
    SvgFile {
        path: String,
        accent: &'static str,
        is_dark: bool,
    },
    RecoloredSvg {
        stem: String,
        color: &'static str,
        is_dark: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IconCacheKey {
    pub kind: IconCacheKind,
    pub target_px: i32,
}

impl IconCacheKey {
    pub fn png(path: &str, target_px: i32) -> Self {
        Self {
            kind: IconCacheKind::Png(path.to_string()),
            target_px: normalize_icon_px(target_px),
        }
    }

    pub fn svg_file(path: &str, accent: &'static str, is_dark: bool, target_px: i32) -> Self {
        Self {
            kind: IconCacheKind::SvgFile {
                path: path.to_string(),
                accent,
                is_dark,
            },
            target_px: normalize_icon_px(target_px),
        }
    }

    pub fn svg(stem: &str, color: AronnaxIconColor, sys_accent: &'static str, is_dark: bool, target_px: i32) -> Self {
        let (eff_color, eff_dark) = if color == AronnaxIconColor::Default {
            (sys_accent, is_dark)
        } else {
            (color.as_str(), false)
        };
        Self {
            kind: IconCacheKind::RecoloredSvg {
                stem: normalize_icon_stem(stem),
                color: eff_color,
                is_dark: eff_dark,
            },
            target_px: normalize_icon_px(target_px),
        }
    }
}

/// Clamps and normalizes icon physical pixel dimensions to a compact deterministic integer size
/// (supporting up to 4x HiDPI icons without downsampling).
pub fn normalize_icon_px(px: i32) -> i32 {
    px.clamp(8, 512)
}

/// Reads the active uniform device scale from `cr`'s Cairo CTM (1.0 on standard displays,
/// 2.0–4.0 on HiDPI surfaces where `cairo_scale` has been applied).
///
/// # Safety
/// `cr` must be a valid `cairo_t*` pointer (or null, in which case 1.0 is returned).
pub unsafe fn effective_device_scale(api: &CairoApi, cr: *mut c_void) -> f64 {
    if cr.is_null() {
        return 1.0;
    }
    let Some(get_mat) = api.get_matrix else {
        return 1.0;
    };
    let mut m = CairoMatrix::default();
    get_mat(cr, &mut m);
    let sx = m.xx.hypot(m.yx);
    let sy = m.xy.hypot(m.yy);
    let scale = sx.max(sy);
    if !scale.is_finite() || scale <= 0.01 {
        1.0
    } else {
        scale.clamp(1.0, 4.0)
    }
}

/// Bounded cache of pre-rasterized `CAIRO_FORMAT_ARGB32` icon surfaces and icon path probes.
pub struct IconSurfaceCache {
    surfaces: HashMap<IconCacheKey, Option<*mut c_void>>,
    path_exists: HashMap<String, bool>,
}

impl IconSurfaceCache {
    pub fn new() -> Self {
        Self {
            surfaces: HashMap::with_capacity(64),
            path_exists: HashMap::with_capacity(64),
        }
    }

    /// Cached `Path::exists()` lookup for static system icon paths (`/usr/share/icons/besos/*`).
    pub fn path_exists_cached(&mut self, path: &str) -> bool {
        if path.is_empty() {
            return false;
        }
        if let Some(&exists) = self.path_exists.get(path) {
            return exists;
        }
        if self.path_exists.len() >= MAX_PATH_PROBES {
            self.path_exists.clear();
        }
        let exists = Path::new(path).exists();
        self.path_exists.insert(path.to_string(), exists);
        exists
    }

    /// Returns a cached pre-rasterized surface for `key` if present (`Some(None)` = negative hit).
    pub fn get(&self, key: &IconCacheKey) -> Option<Option<*mut c_void>> {
        self.surfaces.get(key).copied()
    }

    /// Inserts a pre-rasterized surface, clearing old entries via `cairo_surface_destroy` when full.
    ///
    /// # Safety
    /// Any non-null surface pointer stored in the cache must be a valid `cairo_surface_t*`
    /// owned exclusively by this cache.
    pub unsafe fn insert(&mut self, api: &CairoApi, key: IconCacheKey, surf: Option<*mut c_void>) {
        if self.surfaces.len() >= MAX_ICON_SURFACES && !self.surfaces.contains_key(&key) {
            self.clear_surfaces(api);
        }
        if let Some(Some(prev)) = self.surfaces.insert(key, surf) {
            if !prev.is_null() {
                if let Some(destroy) = api.surface_destroy {
                    destroy(prev);
                }
            }
        }
    }

    /// Destroys all cached Cairo surfaces cleanly.
    ///
    /// # Safety
    /// Must only be called when no caller is mid-paint against a borrowed cached surface.
    pub unsafe fn clear_surfaces(&mut self, api: &CairoApi) {
        if let Some(destroy) = api.surface_destroy {
            for (_, maybe_surf) in self.surfaces.drain() {
                if let Some(surf) = maybe_surf {
                    if !surf.is_null() {
                        destroy(surf);
                    }
                }
            }
        } else {
            self.surfaces.clear();
        }
    }

    /// Loads & pre-scales a PNG file once into a `target_px × target_px` ARGB32 surface.
    ///
    /// # Safety
    /// Must be called under `InternalCairoGuard` when Cairo hooks are active.
    pub unsafe fn get_or_load_png(
        &mut self,
        api: &CairoApi,
        path: &str,
        target_px: i32,
    ) -> Option<*mut c_void> {
        let px = normalize_icon_px(target_px);
        let key = IconCacheKey::png(path, px);
        if let Some(cached) = self.get(&key) {
            return cached;
        }
        let surf = rasterize_png_to_surface(api, path, px);
        self.insert(api, key, surf);
        surf
    }

    /// Blits a pre-rasterized `cached_px × cached_px` surface onto `cr` at `(x, y)` with logical
    /// size `target_sz`, snapping coordinates to the physical pixel grid for razor-sharp 1:1 output
    /// on both 1x and HiDPI displays and applying `CAIRO_FILTER_BEST` whenever scaling is needed.
    ///
    /// # Safety
    /// `cr` and `surf` must be valid Cairo context and image surface pointers.
    pub unsafe fn blit_surface(
        api: &CairoApi,
        cr: *mut c_void,
        surf: *mut c_void,
        x: f64,
        y: f64,
        cached_px: i32,
        target_sz: f64,
    ) {
        if cr.is_null() || surf.is_null() {
            return;
        }
        let (Some(save), Some(trans), Some(set_surf), Some(paint), Some(restore)) = (
            api.save,
            api.translate,
            api.set_source_surface,
            api.paint,
            api.restore,
        ) else {
            return;
        };
        let dev_scale = effective_device_scale(api, cr);
        let (sx, sy) = if let Some(get_mat) = api.get_matrix {
            let mut m = CairoMatrix::default();
            get_mat(cr, &mut m);
            if m.xx.abs() > 0.01 && m.yy.abs() > 0.01 && m.xy.abs() < 1e-4 && m.yx.abs() < 1e-4 {
                let dev_x = m.xx * x + m.x0;
                let dev_y = m.yy * y + m.y0;
                ((dev_x.round() - m.x0) / m.xx, (dev_y.round() - m.y0) / m.yy)
            } else {
                ((x * dev_scale).round() / dev_scale, (y * dev_scale).round() / dev_scale)
            }
        } else {
            ((x * dev_scale).round() / dev_scale, (y * dev_scale).round() / dev_scale)
        };

        save(cr);
        trans(cr, sx, sy);
        let cpx = cached_px.max(1) as f64;
        let desired_phys = target_sz * dev_scale;
        let scale_val = if (desired_phys - cpx).abs() <= 0.5 {
            1.0 / dev_scale
        } else {
            target_sz / cpx
        };
        if (scale_val - 1.0).abs() > 1e-4 {
            if let Some(scale) = api.scale {
                scale(cr, scale_val, scale_val);
            }
        }
        set_surf(cr, surf, 0.0, 0.0);
        if let (Some(get_src), Some(set_flt)) = (api.get_source, api.pattern_set_filter) {
            let pat = get_src(cr);
            if !pat.is_null() {
                set_flt(pat, CAIRO_FILTER_BEST);
            }
        }
        paint(cr);
        restore(cr);
    }
}

impl Default for IconSurfaceCache {
    fn default() -> Self {
        Self::new()
    }
}

unsafe fn rasterize_png_to_surface(api: &CairoApi, path: &str, target_px: i32) -> Option<*mut c_void> {
    let c_path = CString::new(path).ok()?;
    let (
        Some(from_png),
        Some(status_fn),
        Some(gw),
        Some(gh),
        Some(create_surf),
        Some(create_cr),
        Some(destroy_cr),
        Some(destroy_surf),
        Some(set_op),
        Some(scale),
        Some(set_surf),
        Some(paint),
    ) = (
        api.image_surface_create_from_png,
        api.surface_status,
        api.image_surface_get_width,
        api.image_surface_get_height,
        api.image_surface_create,
        api.create,
        api.destroy,
        api.surface_destroy,
        api.set_operator,
        api.scale,
        api.set_source_surface,
        api.paint,
    )
    else {
        return None;
    };

    let src = from_png(c_path.as_ptr());
    if src.is_null() {
        return None;
    }
    if status_fn(src) != CAIRO_STATUS_SUCCESS {
        destroy_surf(src);
        return None;
    }
    let iw = gw(src);
    let ih = gh(src);
    if iw <= 0 || ih <= 0 {
        destroy_surf(src);
        return None;
    }
    if iw == target_px && ih == target_px {
        return Some(src);
    }

    let dst = create_surf(CAIRO_FORMAT_ARGB32, target_px, target_px);
    if dst.is_null() || status_fn(dst) != CAIRO_STATUS_SUCCESS {
        if !dst.is_null() {
            destroy_surf(dst);
        }
        destroy_surf(src);
        return None;
    }
    let cr = create_cr(dst);
    if !cr.is_null() {
        set_op(cr, CAIRO_OPERATOR_OVER);
        let sc = (target_px as f64 / iw as f64).min(target_px as f64 / ih as f64);
        let ox = (target_px as f64 - iw as f64 * sc) * 0.5;
        let oy = (target_px as f64 - ih as f64 * sc) * 0.5;
        if let Some(trans) = api.translate {
            trans(cr, ox, oy);
        }
        scale(cr, sc, sc);
        set_surf(cr, src, 0.0, 0.0);
        if let (Some(get_src), Some(set_flt)) = (api.get_source, api.pattern_set_filter) {
            let pat = get_src(cr);
            if !pat.is_null() {
                set_flt(pat, CAIRO_FILTER_BEST);
            }
        }
        paint(cr);
        destroy_cr(cr);
    }
    destroy_surf(src);
    Some(dst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_icon_cache_keys_distinguish_color_stem_and_size() {
        let a = IconCacheKey::svg("icon-aronnax", AronnaxIconColor::Default, "teal", false, 24);
        let b = IconCacheKey::svg("Aronnax.svg", AronnaxIconColor::Default, "teal", false, 24);
        let c = IconCacheKey::svg("icon-aronnax", AronnaxIconColor::Purple, "teal", false, 24);
        let d = IconCacheKey::svg("icon-aronnax", AronnaxIconColor::Default, "teal", false, 32);
        let d2 = IconCacheKey::svg("icon-aronnax", AronnaxIconColor::Default, "red", true, 24);
        let e = IconCacheKey::svg_file("/usr/share/icons/besos/icon-terminal.svg", "teal", false, 48);
        let f = IconCacheKey::svg_file("/usr/share/icons/besos/icon-terminal.svg", "teal", false, 96);
        let g = IconCacheKey::svg_file("/usr/share/icons/besos/icon-terminal.svg", "red", true, 48);
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, d);
        assert_ne!(a, d2);
        assert_ne!(e, f);
        assert_ne!(e, g);
        assert_eq!(normalize_icon_px(2), 8);
        assert_eq!(normalize_icon_px(512), 512);
        assert_eq!(normalize_icon_px(1024), 512);
    }

    #[test]
    fn test_icon_cache_negative_hits_and_bounded_eviction() {
        let api = CairoApi::empty();
        let mut cache = IconSurfaceCache::new();
        assert!(!cache.path_exists_cached("/nonexistent/besos-icon-probe-12345.png"));
        assert!(!cache.path_exists_cached("/nonexistent/besos-icon-probe-12345.png"));
        unsafe {
            for i in 0..(MAX_ICON_SURFACES + 10) {
                let k = IconCacheKey::png(&format!("/fake/icon-{}.png", i), 24);
                cache.insert(&api, k, None);
            }
        }
        assert!(cache.surfaces.len() <= MAX_ICON_SURFACES);
    }
}
