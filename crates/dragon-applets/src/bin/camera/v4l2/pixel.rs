//! Stride- and colorspace-accurate V4L2 pixel format decoders (RGB/BGR/YUV422/NV12/YUV420p)
//! and horizontal selfie-mirror transform.

use super::abi::*;
use super::mjpeg::decode_mjpeg_to_rgb24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YuvColorSpec {
    pub full_range: bool,
    pub bt709: bool,
}

impl YuvColorSpec {
    /// Derives exact YCbCr->RGB range and matrix from V4L2 format metadata.
    pub fn from_v4l2(colorspace: u32, quantization: u32, encoding: u32) -> Self {
        let full_range = match quantization {
            V4L2_QUANTIZATION_FULL_RANGE => true,
            V4L2_QUANTIZATION_LIM_RANGE => false,
            _ => matches!(
                colorspace,
                V4L2_COLORSPACE_DEFAULT | V4L2_COLORSPACE_JPEG | V4L2_COLORSPACE_SRGB
            ),
        };
        let bt709 = encoding == V4L2_YCBCR_ENC_709
            || (encoding == V4L2_YCBCR_ENC_DEFAULT && colorspace == V4L2_COLORSPACE_REC709);
        Self { full_range, bt709 }
    }
}

#[inline(always)]
fn yuv_pixel_to_rgb(y_raw: u8, u_raw: u8, v_raw: u8, spec: YuvColorSpec) -> [u8; 3] {
    let u = u_raw as i32 - 128;
    let v = v_raw as i32 - 128;
    let (c, r_add, g_add, b_add) = match (spec.full_range, spec.bt709) {
        (true, false) => (
            (y_raw as i32) << 8,
            359 * v + 128,
            -88 * u - 183 * v + 128,
            454 * u + 128,
        ),
        (false, false) => (
            298 * (y_raw as i32 - 16),
            409 * v + 128,
            -100 * u - 208 * v + 128,
            516 * u + 128,
        ),
        (true, true) => (
            (y_raw as i32) << 8,
            403 * v + 128,
            -48 * u - 120 * v + 128,
            475 * u + 128,
        ),
        (false, true) => (
            298 * (y_raw as i32 - 16),
            459 * v + 128,
            -55 * u - 136 * v + 128,
            541 * u + 128,
        ),
    };
    [
        ((c + r_add) >> 8).clamp(0, 255) as u8,
        ((c + g_add) >> 8).clamp(0, 255) as u8,
        ((c + b_add) >> 8).clamp(0, 255) as u8,
    ]
}

/// Validates a packed strided frame buffer, resizes `out` to `width * height * 3`,
/// and returns `(src_row_bytes, effective_stride)`.
fn prep_packed_strided(
    raw: &[u8],
    width: usize,
    height: usize,
    min_width: usize,
    src_bpp: usize,
    bytesperline: usize,
    out: &mut Vec<u8>,
) -> Option<(usize, usize)> {
    let src_row_bytes = width * src_bpp;
    let stride = bytesperline.max(src_row_bytes);
    if height == 0 || width < min_width || raw.len() < (height - 1) * stride + src_row_bytes {
        return None;
    }
    let needed = width * height * 3;
    if out.len() != needed {
        out.resize(needed, 0);
    }
    Some((src_row_bytes, stride))
}

/// Copies RGB24 frames cleanly into a tightly-packed `width * height * 3` buffer,
/// honoring arbitrary V4L2 `bytesperline` row padding.
pub fn rgb24_to_rgb24_strided(
    raw: &[u8],
    width: usize,
    height: usize,
    bytesperline: usize,
    out: &mut Vec<u8>,
) -> bool {
    let Some((row_bytes, stride)) = prep_packed_strided(raw, width, height, 1, 3, bytesperline, out)
    else {
        return false;
    };
    if stride == row_bytes {
        out.copy_from_slice(&raw[..row_bytes * height]);
    } else {
        for y in 0..height {
            let src = &raw[y * stride..y * stride + row_bytes];
            let dst = &mut out[y * row_bytes..(y + 1) * row_bytes];
            dst.copy_from_slice(src);
        }
    }
    true
}

/// Converts BGR24 frames to tightly-packed RGB24, honoring `bytesperline`.
pub fn bgr24_to_rgb24_strided(
    raw: &[u8],
    width: usize,
    height: usize,
    bytesperline: usize,
    out: &mut Vec<u8>,
) -> bool {
    let Some((row_bytes, stride)) = prep_packed_strided(raw, width, height, 1, 3, bytesperline, out)
    else {
        return false;
    };
    for y in 0..height {
        let src_row = &raw[y * stride..y * stride + row_bytes];
        let dst_row = &mut out[y * row_bytes..(y + 1) * row_bytes];
        for (src_px, dst_px) in src_row.as_chunks::<3>().0.iter().zip(dst_row.as_chunks_mut::<3>().0) {
            *dst_px = [src_px[2], src_px[1], src_px[0]];
        }
    }
    true
}

/// Converts 32-bit V4L2 RGB formats (`XRGB32`/`BGR32`, `XBGR32`, `RGB32`) to tightly-packed RGB24.
pub fn rgb32_to_rgb24_strided(
    raw: &[u8],
    width: usize,
    height: usize,
    bytesperline: usize,
    pixfmt: u32,
    out: &mut Vec<u8>,
) -> bool {
    let Some((src_row_bytes, stride)) =
        prep_packed_strided(raw, width, height, 1, 4, bytesperline, out)
    else {
        return false;
    };
    let dst_row_bytes = width * 3;
    for y in 0..height {
        let src_row = &raw[y * stride..y * stride + src_row_bytes];
        let dst_row = &mut out[y * dst_row_bytes..(y + 1) * dst_row_bytes];
        for (src_px, dst_px) in src_row.as_chunks::<4>().0.iter().zip(dst_row.as_chunks_mut::<3>().0) {
            *dst_px = match pixfmt {
                V4L2_PIX_FMT_XRGB32 | V4L2_PIX_FMT_BGR32 => [src_px[2], src_px[1], src_px[0]],
                V4L2_PIX_FMT_XBGR32 => [src_px[0], src_px[1], src_px[2]],
                _ => [src_px[1], src_px[2], src_px[3]], // V4L2_PIX_FMT_RGB32: X, R, G, B
            };
        }
    }
    true
}

/// Converts little-endian RGB565 frames to tightly-packed RGB24, honoring `bytesperline`.
pub fn rgb565_to_rgb24_strided(
    raw: &[u8],
    width: usize,
    height: usize,
    bytesperline: usize,
    out: &mut Vec<u8>,
) -> bool {
    let Some((src_row_bytes, stride)) =
        prep_packed_strided(raw, width, height, 1, 2, bytesperline, out)
    else {
        return false;
    };
    let dst_row_bytes = width * 3;
    for y in 0..height {
        let src_row = &raw[y * stride..y * stride + src_row_bytes];
        let dst_row = &mut out[y * dst_row_bytes..(y + 1) * dst_row_bytes];
        for (pair, dst_px) in src_row.as_chunks::<2>().0.iter().zip(dst_row.as_chunks_mut::<3>().0) {
            let v = u16::from_le_bytes(*pair);
            let r5 = ((v >> 11) & 0x1f) as u8;
            let g6 = ((v >> 5) & 0x3f) as u8;
            let b5 = (v & 0x1f) as u8;
            *dst_px = [
                (r5 << 3) | (r5 >> 2),
                (g6 << 2) | (g6 >> 4),
                (b5 << 3) | (b5 >> 2),
            ];
        }
    }
    true
}

/// Stride- and colorspace-aware 4:2:2 packed YUV (`YUYV`, `UYVY`, `YVYU`, `VYUY`) -> RGB24 decoder.
pub fn yuv422_to_rgb24_strided(
    raw: &[u8],
    width: usize,
    height: usize,
    bytesperline: usize,
    pixfmt: u32,
    spec: YuvColorSpec,
    out: &mut Vec<u8>,
) -> bool {
    let Some((src_row_bytes, stride)) =
        prep_packed_strided(raw, width, height, 2, 2, bytesperline, out)
    else {
        return false;
    };
    let dst_row_bytes = width * 3;
    let pairs = width / 2;
    for y in 0..height {
        let src_row = &raw[y * stride..y * stride + src_row_bytes];
        let dst_row = &mut out[y * dst_row_bytes..(y + 1) * dst_row_bytes];
        for p in 0..pairs {
            let s = p * 4;
            let (y0, u, y1, v) = match pixfmt {
                V4L2_PIX_FMT_UYVY => (src_row[s + 1], src_row[s], src_row[s + 3], src_row[s + 2]),
                V4L2_PIX_FMT_YVYU => (src_row[s], src_row[s + 3], src_row[s + 2], src_row[s + 1]),
                V4L2_PIX_FMT_VYUY => (src_row[s + 1], src_row[s + 2], src_row[s + 3], src_row[s]),
                _ => (src_row[s], src_row[s + 1], src_row[s + 2], src_row[s + 3]),
            };
            let d = p * 6;
            dst_row[d..d + 3].copy_from_slice(&yuv_pixel_to_rgb(y0, u, v, spec));
            dst_row[d + 3..d + 6].copy_from_slice(&yuv_pixel_to_rgb(y1, u, v, spec));
        }
    }
    true
}

/// Fast pure-Rust BT.601 YUYV (4:2:2) to RGB24 frame converter (tightly packed, studio swing).
#[allow(dead_code)]
pub fn yuyv_to_rgb24(yuyv: &[u8], width: usize, height: usize, out: &mut Vec<u8>) {
    let _ = yuv422_to_rgb24_strided(
        yuyv,
        width,
        height,
        width * 2,
        V4L2_PIX_FMT_YUYV,
        YuvColorSpec {
            full_range: false,
            bt709: false,
        },
        out,
    );
}

/// Stride- and colorspace-aware `NV12` / `NV21` (4:2:0 semi-planar) -> RGB24 decoder.
pub fn nv12_nv21_to_rgb24_strided(
    raw: &[u8],
    width: usize,
    height: usize,
    bytesperline: usize,
    is_nv21: bool,
    spec: YuvColorSpec,
    out: &mut Vec<u8>,
) -> bool {
    let stride = bytesperline.max(width);
    let y_plane_size = stride * height;
    let uv_rows = height / 2;
    if height < 2 || width < 2 || raw.len() < y_plane_size + uv_rows * stride {
        return false;
    }
    let y_plane = &raw[..y_plane_size];
    let uv_plane = &raw[y_plane_size..];
    let dst_row_bytes = width * 3;
    let needed = dst_row_bytes * height;
    if out.len() != needed {
        out.resize(needed, 0);
    }
    for y in 0..height {
        let y_row = &y_plane[y * stride..y * stride + width];
        let uv_row = &uv_plane[(y / 2) * stride..(y / 2) * stride + width];
        let dst_row = &mut out[y * dst_row_bytes..(y + 1) * dst_row_bytes];
        for (x, (&yv, dst_px)) in y_row.iter().zip(dst_row.as_chunks_mut::<3>().0).enumerate() {
            let uv_idx = (x & !1).min(width - 2);
            let (u, v) = if is_nv21 {
                (uv_row[uv_idx + 1], uv_row[uv_idx])
            } else {
                (uv_row[uv_idx], uv_row[uv_idx + 1])
            };
            *dst_px = yuv_pixel_to_rgb(yv, u, v, spec);
        }
    }
    true
}

/// Stride- and colorspace-aware `YU12` (`I420`) / `YV12` (4:2:0 planar) -> RGB24 decoder.
pub fn yuv420p_to_rgb24_strided(
    raw: &[u8],
    width: usize,
    height: usize,
    bytesperline: usize,
    is_yv12: bool,
    spec: YuvColorSpec,
    out: &mut Vec<u8>,
) -> bool {
    let y_stride = bytesperline.max(width);
    let c_w = width / 2;
    let c_h = height / 2;
    let c_stride = (y_stride / 2).max(c_w);
    let y_size = y_stride * height;
    let c_size = c_stride * c_h;
    if height < 2 || width < 2 || raw.len() < y_size + 2 * c_size {
        return false;
    }
    let y_plane = &raw[..y_size];
    let (p1, p2) = (
        &raw[y_size..y_size + c_size],
        &raw[y_size + c_size..y_size + 2 * c_size],
    );
    let (u_plane, v_plane) = if is_yv12 { (p2, p1) } else { (p1, p2) };
    let dst_row_bytes = width * 3;
    let needed = dst_row_bytes * height;
    if out.len() != needed {
        out.resize(needed, 0);
    }
    for y in 0..height {
        let y_row = &y_plane[y * y_stride..y * y_stride + width];
        let u_row = &u_plane[(y / 2) * c_stride..(y / 2) * c_stride + c_w];
        let v_row = &v_plane[(y / 2) * c_stride..(y / 2) * c_stride + c_w];
        let dst_row = &mut out[y * dst_row_bytes..(y + 1) * dst_row_bytes];
        for (x, (&yv, dst_px)) in y_row.iter().zip(dst_row.as_chunks_mut::<3>().0).enumerate() {
            let cx = (x / 2).min(c_w - 1);
            *dst_px = yuv_pixel_to_rgb(yv, u_row[cx], v_row[cx], spec);
        }
    }
    true
}

/// Flips an RGB24 frame horizontally in place for natural selfie mirror preview & capture.
pub fn mirror_rgb24_horizontal(rgb: &mut [u8], width: usize, height: usize) {
    let row_bytes = width * 3;
    if rgb.len() < row_bytes * height {
        return;
    }
    for y in 0..height {
        let row = &mut rgb[y * row_bytes..(y + 1) * row_bytes];
        for x in 0..(width / 2) {
            let l = x * 3;
            let r = (width - 1 - x) * 3;
            row.swap(l, r);
            row.swap(l + 1, r + 1);
            row.swap(l + 2, r + 2);
        }
    }
}

/// Decodes a single raw V4L2 capture buffer into tightly-packed RGB24, returning `(w, h)` on success.
pub fn decode_v4l2_frame_to_rgb24(
    raw: &[u8],
    width: usize,
    height: usize,
    bytesperline: usize,
    pixfmt: u32,
    spec: YuvColorSpec,
    out: &mut Vec<u8>,
) -> Option<(usize, usize)> {
    let ok = match pixfmt {
        V4L2_PIX_FMT_RGB24 => rgb24_to_rgb24_strided(raw, width, height, bytesperline, out),
        V4L2_PIX_FMT_BGR24 => bgr24_to_rgb24_strided(raw, width, height, bytesperline, out),
        V4L2_PIX_FMT_XRGB32 | V4L2_PIX_FMT_BGR32 | V4L2_PIX_FMT_XBGR32 | V4L2_PIX_FMT_RGB32 => {
            rgb32_to_rgb24_strided(raw, width, height, bytesperline, pixfmt, out)
        }
        V4L2_PIX_FMT_RGB565 => rgb565_to_rgb24_strided(raw, width, height, bytesperline, out),
        V4L2_PIX_FMT_YUYV | V4L2_PIX_FMT_UYVY | V4L2_PIX_FMT_YVYU | V4L2_PIX_FMT_VYUY => {
            yuv422_to_rgb24_strided(raw, width, height, bytesperline, pixfmt, spec, out)
        }
        V4L2_PIX_FMT_NV12 | V4L2_PIX_FMT_NV21 => nv12_nv21_to_rgb24_strided(
            raw,
            width,
            height,
            bytesperline,
            pixfmt == V4L2_PIX_FMT_NV21,
            spec,
            out,
        ),
        V4L2_PIX_FMT_YUV420 | V4L2_PIX_FMT_YVU420 => yuv420p_to_rgb24_strided(
            raw,
            width,
            height,
            bytesperline,
            pixfmt == V4L2_PIX_FMT_YVU420,
            spec,
            out,
        ),
        V4L2_PIX_FMT_MJPEG | V4L2_PIX_FMT_JPEG => return decode_mjpeg_to_rgb24(raw, out),
        _ => false,
    };
    ok.then_some((width, height))
}
