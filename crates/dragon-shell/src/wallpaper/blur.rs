//! Zero-GPU pre-blurred wallpaper backdrop cache (`3-pass` separable box blur on `2x`-downscaled
//! ARGB32 pixels) and Cairo frosted-glass surface compositing helper.

use super::WallpaperImageApi;
use dragon_common::cairo::{CairoApi, CAIRO_FORMAT_ARGB32, CAIRO_STATUS_SUCCESS};
use dragon_common::config::Rgb;
use std::ffi::c_void;

/// Default blur radius applied to the `2x`-downscaled wallpaper (equivalent to ~24px Gaussian bokeh).
pub const FROSTED_BLUR_RADIUS: usize = 12;

/// Downscales an ARGB32 pixel buffer by `2x` via `2x2` box averaging, handling odd dimensions
/// and arbitrary row strides cleanly.
pub fn downscale_2x_argb32(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    src_stride: usize,
) -> (Vec<u8>, usize, usize) {
    if src_w == 0 || src_h == 0 || src_stride < src_w * 4 {
        return (Vec::new(), 0, 0);
    }
    let dst_w = src_w.div_ceil(2);
    let dst_h = src_h.div_ceil(2);
    let mut dst = vec![0u8; dst_w * dst_h * 4];

    for dy in 0..dst_h {
        let y0 = dy * 2;
        let y1 = (y0 + 1).min(src_h - 1);
        let row0 = y0 * src_stride;
        let row1 = y1 * src_stride;
        for dx in 0..dst_w {
            let x0 = dx * 2;
            let x1 = (x0 + 1).min(src_w - 1);
            let p00 = row0 + x0 * 4;
            let p01 = row0 + x1 * 4;
            let p10 = row1 + x0 * 4;
            let p11 = row1 + x1 * 4;
            let out = (dy * dst_w + dx) * 4;
            for c in 0..4 {
                let sum = src[p00 + c] as u32
                    + src[p01 + c] as u32
                    + src[p10 + c] as u32
                    + src[p11 + c] as u32;
                dst[out + c] = ((sum + 2) >> 2) as u8;
            }
        }
    }
    (dst, dst_w, dst_h)
}

fn box_blur_horizontal(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let div = (2 * r + 1) as u32;
    let half = div / 2;
    let last_x = w - 1;

    for y in 0..h {
        let row = y * w * 4;
        let mut s = [0u32; 4];
        for k in -(r as isize)..=(r as isize) {
            let x = k.clamp(0, last_x as isize) as usize;
            let p = row + x * 4;
            for c in 0..4 {
                s[c] += src[p + c] as u32;
            }
        }
        for x in 0..w {
            let out = row + x * 4;
            for c in 0..4 {
                dst[out + c] = ((s[c] + half) / div) as u8;
            }
            let x_rem = x.saturating_sub(r);
            let x_add = (x + r + 1).min(last_x);
            let p_rem = row + x_rem * 4;
            let p_add = row + x_add * 4;
            for c in 0..4 {
                s[c] = s[c] + src[p_add + c] as u32 - src[p_rem + c] as u32;
            }
        }
    }
}

fn box_blur_vertical(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let div = (2 * r + 1) as u32;
    let half = div / 2;
    let stride = w * 4;
    let last_y = h - 1;

    for x in 0..w {
        let col = x * 4;
        let mut s = [0u32; 4];
        for k in -(r as isize)..=(r as isize) {
            let y = k.clamp(0, last_y as isize) as usize;
            let p = y * stride + col;
            for c in 0..4 {
                s[c] += src[p + c] as u32;
            }
        }
        for y in 0..h {
            let out = y * stride + col;
            for c in 0..4 {
                dst[out + c] = ((s[c] + half) / div) as u8;
            }
            let y_rem = y.saturating_sub(r);
            let y_add = (y + r + 1).min(last_y);
            let p_rem = y_rem * stride + col;
            let p_add = y_add * stride + col;
            for c in 0..4 {
                s[c] = s[c] + src[p_add + c] as u32 - src[p_rem + c] as u32;
            }
        }
    }
}

/// Runs an O(1)-per-pixel separable multi-pass box blur (Gaussian approximation) in place
/// on a tightly packed `w * h * 4` ARGB32 byte slice.
pub fn box_blur_argb32(buf: &mut [u8], w: usize, h: usize, radius: usize, passes: usize) {
    if w == 0 || h == 0 || radius == 0 || passes == 0 || buf.len() < w * h * 4 {
        return;
    }
    let mut tmp = vec![0u8; w * h * 4];
    for _ in 0..passes {
        box_blur_horizontal(buf, &mut tmp, w, h, radius);
        box_blur_vertical(&tmp, buf, w, h, radius);
    }
}

/// Generates a new Cairo `ARGB32` image surface containing a `2x`-downscaled, 3-pass blurred
/// copy of `clean_bg`. Returns `Some((surface, bw, bh))` on success.
///
/// # Safety
/// `clean_bg` must be a valid Cairo image surface pointer.
pub unsafe fn build_blurred_cairo_surface(
    api: &CairoApi,
    clean_bg: *mut c_void,
    radius: usize,
) -> Option<(*mut c_void, i32, i32)> {
    if clean_bg.is_null() {
        return None;
    }
    let (
        Some(flush),
        Some(mark_dirty),
        Some(status_fn),
        Some(get_w),
        Some(get_h),
        Some(get_stride),
        Some(get_data),
        Some(create_surf),
        Some(destroy_surf),
    ) = (
        api.surface_flush,
        api.surface_mark_dirty,
        api.surface_status,
        api.image_surface_get_width,
        api.image_surface_get_height,
        api.image_surface_get_stride,
        api.image_surface_get_data,
        api.image_surface_create,
        api.surface_destroy,
    )
    else {
        return None;
    };

    flush(clean_bg);
    let src_w = get_w(clean_bg);
    let src_h = get_h(clean_bg);
    let src_stride = get_stride(clean_bg);
    let src_ptr = get_data(clean_bg);
    if src_ptr.is_null() || src_w <= 0 || src_h <= 0 || src_stride < src_w * 4 {
        return None;
    }
    let src_slice = std::slice::from_raw_parts(src_ptr, (src_stride as usize) * (src_h as usize));
    let (mut blurred, bw, bh) =
        downscale_2x_argb32(src_slice, src_w as usize, src_h as usize, src_stride as usize);
    if bw == 0 || bh == 0 {
        return None;
    }
    box_blur_argb32(&mut blurred, bw, bh, radius, 3);

    let dst_surf = create_surf(CAIRO_FORMAT_ARGB32, bw as i32, bh as i32);
    if dst_surf.is_null() || status_fn(dst_surf) != CAIRO_STATUS_SUCCESS {
        if !dst_surf.is_null() {
            destroy_surf(dst_surf);
        }
        return None;
    }
    flush(dst_surf);
    let dst_stride = get_stride(dst_surf) as usize;
    let dst_ptr = get_data(dst_surf) as *mut u8;
    if dst_ptr.is_null() || dst_stride < bw * 4 {
        destroy_surf(dst_surf);
        return None;
    }
    for y in 0..bh {
        std::ptr::copy_nonoverlapping(
            blurred.as_ptr().add(y * bw * 4),
            dst_ptr.add(y * dst_stride),
            bw * 4,
        );
    }
    mark_dirty(dst_surf);
    Some((dst_surf, bw as i32, bh as i32))
}

/// Composites a pre-blurred frosted-glass backdrop inside a rounded rectangle at
/// `(local_x, local_y, w, h, radius)` by crop-blitting desktop coordinates `(screen_x, screen_y)`
/// from `wp_api`'s cached blurred wallpaper, overlaying a translucent tonal tint, stroking a `1px`
/// top specular highlight, and finishing with a `1px` outer rim.
///
/// Returns `true` when a cached blurred wallpaper was composited (falls back gracefully to a
/// translucent tinted fill if no wallpaper has been loaded yet).
///
/// # Safety
/// `cr` must be a valid, non-null `cairo_t*` pointer.
#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_frosted_backdrop(
    api: &CairoApi,
    wp_api: &WallpaperImageApi,
    cr: *mut c_void,
    local_x: f64,
    local_y: f64,
    w: f64,
    h: f64,
    radius: f64,
    screen_x: f64,
    screen_y: f64,
    tint: Rgb,
    tint_alpha: f64,
    border_rgba: (f64, f64, f64, f64),
    specular_alpha: f64,
) -> bool {
    let (
        Some(save),
        Some(restore),
        Some(clip),
        Some(rgba),
        Some(paint),
        Some(lw),
        Some(stroke),
    ) = (
        api.save,
        api.restore,
        api.clip,
        api.set_source_rgba,
        api.paint,
        api.set_line_width,
        api.stroke,
    )
    else {
        return false;
    };

    let mut used_blur = false;
    save(cr);
    api.rounded_rect_path(cr, local_x, local_y, w, h, radius);
    clip(cr);

    if let Some((surf, bw, bh, log_w, log_h)) = wp_api.blurred_backdrop() {
        if let (Some(trans), Some(scale), Some(set_surf)) =
            (api.translate, api.scale, api.set_source_surface)
        {
            if bw > 0 && bh > 0 && log_w > 0 && log_h > 0 {
                let sx = log_w as f64 / bw as f64;
                let sy = log_h as f64 / bh as f64;
                save(cr);
                trans(cr, local_x - screen_x, local_y - screen_y);
                scale(cr, sx, sy);
                set_surf(cr, surf, 0.0, 0.0);
                paint(cr);
                restore(cr);
                used_blur = true;
            }
        }
    }

    // Translucent tonal veil above the blurred wallpaper.
    let eff_alpha = if used_blur {
        tint_alpha.clamp(0.45, 0.88)
    } else {
        tint_alpha.clamp(0.60, 0.92)
    };
    rgba(cr, tint.r, tint.g, tint.b, eff_alpha);
    paint(cr);

    // Subtle 1px top specular inner rim clipped inside the rounded silhouette.
    if specular_alpha > 0.005 {
        if let (Some(mto), Some(lto)) = (api.move_to, api.line_to) {
            rgba(cr, 1.0, 1.0, 1.0, specular_alpha);
            lw(cr, 1.0);
            mto(cr, local_x + 1.0, local_y + 1.0);
            lto(cr, local_x + w - 1.0, local_y + 1.0);
            stroke(cr);
        }
    }
    restore(cr);

    if border_rgba.3 > 0.005 {
        rgba(cr, border_rgba.0, border_rgba.1, border_rgba.2, border_rgba.3);
        lw(cr, 1.0);
        api.rounded_rect_path(cr, local_x, local_y, w, h, radius);
        stroke(cr);
    }
    used_blur
}
