//! Raw Bayer unpacking (8-bit, 10-bit unpacked 16LE LSB/MSB, 10-bit MIPI CSI-2 packed,
//! 12-bit unpacked 16LE) with compile-time black-level pedestal LUTs and sRGB 2.2 gamma LUT.

use std::sync::OnceLock;

use super::formats::{BayerLayout, BayerOrder};

/// Returns `(r_x, r_y, b_x, b_y)` 2×2 tile coordinates for each Bayer CFA order.
#[inline(always)]
pub(crate) fn bayer_rb_phases(order: BayerOrder) -> (usize, usize, usize, usize) {
    match order {
        BayerOrder::Bggr => (1, 1, 0, 0), // [B, G; G, R]
        BayerOrder::Gbrg => (0, 1, 1, 0), // [G, B; R, G]
        BayerOrder::Grbg => (1, 0, 0, 1), // [G, R; B, G]
        BayerOrder::Rggb => (0, 0, 1, 1), // [R, G; G, B]
    }
}

pub(crate) fn srgb_gamma_lut() -> &'static [u8; 4096] {
    static LUT: OnceLock<[u8; 4096]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0u8; 4096];
        for (i, slot) in t.iter_mut().enumerate() {
            // Map linear [0..1023] (with 4x headroom for AWB gains up to 4095) into sRGB [0..255]
            let lin = (i as f64 / 1023.0).clamp(0.0, 1.0);
            let srgb = if lin <= 0.003_130_8 {
                lin * 12.92
            } else {
                1.055 * lin.powf(1.0 / 2.2) - 0.055
            };
            *slot = (srgb * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
        }
        t
    })
}

const fn build_pedestal_lut<const N: usize>(black_level: u32, max_range: u32) -> [u16; N] {
    let mut t = [0u16; N];
    let mut i = 0usize;
    while i < N {
        let v = (i as u32).saturating_sub(black_level);
        let scaled = (v * 1023) / max_range;
        t[i] = if scaled > 1023 { 1023 } else { scaled as u16 };
        i += 1;
    }
    t
}

const RAW8_PEDESTAL_LUT: [u16; 256] = build_pedestal_lut::<256>(8, 247);
const RAW10_PEDESTAL_LUT: [u16; 1024] = build_pedestal_lut::<1024>(64, 959);
const RAW12_PEDESTAL_LUT: [u16; 4096] = build_pedestal_lut::<4096>(256, 3839);

/// Unpacks raw Bayer pixels into linear 10-bit `[0..1023]` with black-level pedestal removal.
/// Uses compile-time L1-cached LUTs to eliminate per-pixel integer division on live streams.
pub fn unpack_bayer_to_linear10(
    raw: &[u8],
    width: usize,
    height: usize,
    bytesperline: usize,
    layout: BayerLayout,
    out: &mut [u16],
) -> bool {
    if out.len() < width * height {
        return false;
    }
    match layout {
        BayerLayout::Raw8 => {
            let stride = bytesperline.max(width);
            if raw.len() < (height - 1) * stride + width {
                return false;
            }
            for y in 0..height {
                let srow = &raw[y * stride..y * stride + width];
                let drow = &mut out[y * width..(y + 1) * width];
                for (dst, &px) in drow.iter_mut().zip(srow.iter()) {
                    *dst = RAW8_PEDESTAL_LUT[px as usize];
                }
            }
            true
        }
        BayerLayout::Raw10Unpacked16Le => {
            let row_bytes = width * 2;
            let stride = bytesperline.max(row_bytes);
            if raw.len() < (height - 1) * stride + row_bytes {
                return false;
            }
            // Auto-detect standard LSB-aligned V4L2 BG10 ([9:0]) vs MSB-aligned ([15:6])
            let mut max_raw = 0u16;
            let sy_step = (height / 8).max(1);
            let sx_step = (width / 8).max(1);
            let mut sy = 0;
            while sy < height {
                let srow = &raw[sy * stride..sy * stride + row_bytes];
                let mut sx = 0;
                while sx < width {
                    let v = u16::from_le_bytes([srow[sx * 2], srow[sx * 2 + 1]]);
                    if v > max_raw {
                        max_raw = v;
                    }
                    sx += sx_step;
                }
                sy += sy_step;
            }
            let msb_aligned = max_raw > 1023;
            // OV01A10 / Intel IPU6 10-bit unpacked little-endian (black level ~ 64/1023)
            for y in 0..height {
                let srow = &raw[y * stride..y * stride + row_bytes];
                let drow = &mut out[y * width..(y + 1) * width];
                if msb_aligned {
                    for (dst, pair) in drow.iter_mut().zip(srow.as_chunks::<2>().0) {
                        *dst = RAW10_PEDESTAL_LUT[(u16::from_le_bytes(*pair) >> 6) as usize];
                    }
                } else {
                    for (dst, pair) in drow.iter_mut().zip(srow.as_chunks::<2>().0) {
                        *dst = RAW10_PEDESTAL_LUT[(u16::from_le_bytes(*pair) & 0x03ff) as usize];
                    }
                }
            }
            true
        }
        BayerLayout::Raw10MipiPacked => {
            let row_bytes = (width * 5).div_ceil(4);
            let stride = bytesperline.max(row_bytes);
            if raw.len() < (height - 1) * stride + row_bytes {
                return false;
            }
            for y in 0..height {
                let srow = &raw[y * stride..y * stride + row_bytes];
                let drow = &mut out[y * width..(y + 1) * width];
                let mut x = 0usize;
                let mut bi = 0usize;
                while x + 3 < width && bi + 4 < srow.len() {
                    let lsb = srow[bi + 4];
                    let p0 = ((srow[bi] as usize) << 2) | ((lsb & 0x03) as usize);
                    let p1 = ((srow[bi + 1] as usize) << 2) | (((lsb >> 2) & 0x03) as usize);
                    let p2 = ((srow[bi + 2] as usize) << 2) | (((lsb >> 4) & 0x03) as usize);
                    let p3 = ((srow[bi + 3] as usize) << 2) | (((lsb >> 6) & 0x03) as usize);
                    drow[x] = RAW10_PEDESTAL_LUT[p0];
                    drow[x + 1] = RAW10_PEDESTAL_LUT[p1];
                    drow[x + 2] = RAW10_PEDESTAL_LUT[p2];
                    drow[x + 3] = RAW10_PEDESTAL_LUT[p3];
                    x += 4;
                    bi += 5;
                }
                while x < width && bi < srow.len() {
                    drow[x] = RAW10_PEDESTAL_LUT[(srow[bi] as usize) << 2];
                    x += 1;
                    bi += 1;
                }
            }
            true
        }
        BayerLayout::Raw12Unpacked16Le => {
            let row_bytes = width * 2;
            let stride = bytesperline.max(row_bytes);
            if raw.len() < (height - 1) * stride + row_bytes {
                return false;
            }
            for y in 0..height {
                let srow = &raw[y * stride..y * stride + row_bytes];
                let drow = &mut out[y * width..(y + 1) * width];
                for (dst, pair) in drow.iter_mut().zip(srow.as_chunks::<2>().0) {
                    *dst = RAW12_PEDESTAL_LUT[(u16::from_le_bytes(*pair) & 0x0fff) as usize];
                }
            }
            true
        }
    }
}
