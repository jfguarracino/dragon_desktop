//! Pure-Rust Real-Time Software ISP (`SoftIsp`):
//! Gray-World Auto-White-Balance (EMA damped), center-weighted AE luminance metering,
//! and branch-free bilinear Bayer demosaicing with sRGB gamma LUT.

use super::formats::BayerSpec;
use super::isp_unpack::{bayer_rb_phases, srgb_gamma_lut, unpack_bayer_to_linear10};

/// Stateful Software ISP maintaining smoothed Auto-White-Balance gains & luminance stats
/// for closed-loop Auto-Exposure / Auto-Gain on raw Bayer MIPI sensors.
pub struct SoftIsp {
    pub gain_r: f32,
    pub gain_g: f32,
    pub gain_b: f32,
    pub frame_count: u64,
    linear_plane: Vec<u16>,
}

impl Default for SoftIsp {
    fn default() -> Self {
        Self::new()
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn write_site_rgb(
    plane: &[u16],
    row_m: usize,
    row_c: usize,
    row_p: usize,
    xm1: usize,
    x: usize,
    xp1: usize,
    is_r_row: bool,
    is_r_col: bool,
    is_b_col: bool,
    gains_fp: [u32; 3],
    lut: &[u8; 4096],
    dst: &mut [u8],
) {
    let c = plane[row_c + x] as u32;
    let (r_lin, g_lin, b_lin) = if is_r_row && is_r_col {
        let g = (plane[row_m + x] as u32
            + plane[row_p + x] as u32
            + plane[row_c + xm1] as u32
            + plane[row_c + xp1] as u32)
            >> 2;
        let b = (plane[row_m + xm1] as u32
            + plane[row_m + xp1] as u32
            + plane[row_p + xm1] as u32
            + plane[row_p + xp1] as u32)
            >> 2;
        (c, g, b)
    } else if !is_r_row && is_b_col {
        let g = (plane[row_m + x] as u32
            + plane[row_p + x] as u32
            + plane[row_c + xm1] as u32
            + plane[row_c + xp1] as u32)
            >> 2;
        let r = (plane[row_m + xm1] as u32
            + plane[row_m + xp1] as u32
            + plane[row_p + xm1] as u32
            + plane[row_p + xp1] as u32)
            >> 2;
        (r, g, c)
    } else if is_r_row {
        let r = (plane[row_c + xm1] as u32 + plane[row_c + xp1] as u32) >> 1;
        let b = (plane[row_m + x] as u32 + plane[row_p + x] as u32) >> 1;
        (r, c, b)
    } else {
        let b = (plane[row_c + xm1] as u32 + plane[row_c + xp1] as u32) >> 1;
        let r = (plane[row_m + x] as u32 + plane[row_p + x] as u32) >> 1;
        (r, c, b)
    };
    dst[0] = lut[((r_lin * gains_fp[0]) >> 8).min(4095) as usize];
    dst[1] = lut[((g_lin * gains_fp[1]) >> 8).min(4095) as usize];
    dst[2] = lut[((b_lin * gains_fp[2]) >> 8).min(4095) as usize];
}

#[inline(always)]
fn store_pair_rgb(
    dst_row: &mut [u8],
    x: usize,
    rgb0: [u32; 3],
    rgb1: [u32; 3],
    gains_fp: [u32; 3],
    lut: &[u8; 4096],
) {
    let d = x * 3;
    dst_row[d] = lut[((rgb0[0] * gains_fp[0]) >> 8).min(4095) as usize];
    dst_row[d + 1] = lut[((rgb0[1] * gains_fp[1]) >> 8).min(4095) as usize];
    dst_row[d + 2] = lut[((rgb0[2] * gains_fp[2]) >> 8).min(4095) as usize];
    dst_row[d + 3] = lut[((rgb1[0] * gains_fp[0]) >> 8).min(4095) as usize];
    dst_row[d + 4] = lut[((rgb1[1] * gains_fp[1]) >> 8).min(4095) as usize];
    dst_row[d + 5] = lut[((rgb1[2] * gains_fp[2]) >> 8).min(4095) as usize];
}

impl SoftIsp {
    pub fn new() -> Self {
        Self {
            gain_r: 1.35,
            gain_g: 1.0,
            gain_b: 1.45,
            frame_count: 0,
            linear_plane: Vec::new(),
        }
    }

    /// Processes one raw Bayer buffer into tightly-packed RGB24 (`width * height * 3`),
    /// returning the center-weighted linear luminance (`0.0..1.0`) for AE/AGC feedback.
    pub fn process_bayer_frame(
        &mut self,
        raw: &[u8],
        width: usize,
        height: usize,
        bytesperline: usize,
        spec: BayerSpec,
        out_rgb24: &mut Vec<u8>,
    ) -> Option<f32> {
        if width < 4 || height < 4 {
            return None;
        }

        // 1. Unpack raw Bayer buffer into linear 10-bit [0..1023] with black-level subtraction
        self.linear_plane.resize(width * height, 0);
        if !unpack_bayer_to_linear10(raw, width, height, bytesperline, spec.layout, &mut self.linear_plane)
        {
            return None;
        }

        // 2. Subsampled Gray-World AWB channel means & center-weighted luminance
        let (r_x, r_y, b_x, b_y) = bayer_rb_phases(spec.order);
        let mean_luma = self.update_awb_and_meter_luma(width, height, r_x, r_y, b_x, b_y);

        // 3. Bilinear Bayer demosaicing + fixed-point AWB gain + sRGB gamma LUT
        let gains_fp = [
            (self.gain_r * 256.0).round().clamp(128.0, 1024.0) as u32,
            (self.gain_g * 256.0).round().clamp(128.0, 1024.0) as u32,
            (self.gain_b * 256.0).round().clamp(128.0, 1024.0) as u32,
        ];
        let lut = srgb_gamma_lut();

        let needed = width * height * 3;
        if out_rgb24.len() != needed {
            out_rgb24.resize(needed, 0);
        }

        let plane = &self.linear_plane;
        let w = width;
        let h = height;
        let even_is_red_on_r_row = r_x == 0;

        for y in 0..h {
            let ym1 = if y == 0 { 1 } else { y - 1 };
            let yp1 = if y + 1 >= h { h - 2 } else { y + 1 };
            let (row_m, row_c, row_p) = (ym1 * w, y * w, yp1 * w);
            let is_r_row = (y & 1) == r_y;
            let dst_row = &mut out_rgb24[y * w * 3..(y + 1) * w * 3];

            // Left border column (x = 0)
            write_site_rgb(
                plane,
                row_m,
                row_c,
                row_p,
                1,
                0,
                1,
                is_r_row,
                r_x == 0,
                b_x == 0,
                gains_fp,
                lut,
                &mut dst_row[0..3],
            );

            // Interior columns (1..w-1): process 2-pixel pairs with zero phase/bounds branches
            let mut x = 1usize;
            if is_r_row {
                while x + 1 < w - 1 {
                    let c0 = plane[row_c + x] as u32;
                    let c1 = plane[row_c + x + 1] as u32;
                    let (rgb0, rgb1) = if even_is_red_on_r_row {
                        let r0 = (c1 + plane[row_c + x - 1] as u32) >> 1;
                        let b0 = (plane[row_m + x] as u32 + plane[row_p + x] as u32) >> 1;
                        let g1 = (plane[row_m + x + 1] as u32
                            + plane[row_p + x + 1] as u32
                            + c0
                            + plane[row_c + x + 2] as u32)
                            >> 2;
                        let b1 = (plane[row_m + x] as u32
                            + plane[row_m + x + 2] as u32
                            + plane[row_p + x] as u32
                            + plane[row_p + x + 2] as u32)
                            >> 2;
                        ([r0, c0, b0], [c1, g1, b1])
                    } else {
                        let g0 = (plane[row_m + x] as u32
                            + plane[row_p + x] as u32
                            + plane[row_c + x - 1] as u32
                            + c1)
                            >> 2;
                        let b0 = (plane[row_m + x - 1] as u32
                            + plane[row_m + x + 1] as u32
                            + plane[row_p + x - 1] as u32
                            + plane[row_p + x + 1] as u32)
                            >> 2;
                        let r1 = (c0 + plane[row_c + x + 2] as u32) >> 1;
                        let b1 = (plane[row_m + x + 1] as u32 + plane[row_p + x + 1] as u32) >> 1;
                        ([c0, g0, b0], [r1, c1, b1])
                    };
                    store_pair_rgb(dst_row, x, rgb0, rgb1, gains_fp, lut);
                    x += 2;
                }
            } else {
                while x + 1 < w - 1 {
                    let c0 = plane[row_c + x] as u32;
                    let c1 = plane[row_c + x + 1] as u32;
                    let (rgb0, rgb1) = if !even_is_red_on_r_row {
                        let b0 = (c1 + plane[row_c + x - 1] as u32) >> 1;
                        let r0 = (plane[row_m + x] as u32 + plane[row_p + x] as u32) >> 1;
                        let g1 = (plane[row_m + x + 1] as u32
                            + plane[row_p + x + 1] as u32
                            + c0
                            + plane[row_c + x + 2] as u32)
                            >> 2;
                        let r1 = (plane[row_m + x] as u32
                            + plane[row_m + x + 2] as u32
                            + plane[row_p + x] as u32
                            + plane[row_p + x + 2] as u32)
                            >> 2;
                        ([r0, c0, b0], [r1, g1, c1])
                    } else {
                        let g0 = (plane[row_m + x] as u32
                            + plane[row_p + x] as u32
                            + plane[row_c + x - 1] as u32
                            + c1)
                            >> 2;
                        let r0 = (plane[row_m + x - 1] as u32
                            + plane[row_m + x + 1] as u32
                            + plane[row_p + x - 1] as u32
                            + plane[row_p + x + 1] as u32)
                            >> 2;
                        let b1 = (c0 + plane[row_c + x + 2] as u32) >> 1;
                        let r1 = (plane[row_m + x + 1] as u32 + plane[row_p + x + 1] as u32) >> 1;
                        ([r0, g0, c0], [r1, c1, b1])
                    };
                    store_pair_rgb(dst_row, x, rgb0, rgb1, gains_fp, lut);
                    x += 2;
                }
            }

            // Remaining interior column (if odd width) + right border column (w - 1)
            while x < w {
                let xp1 = if x + 1 >= w { w - 2 } else { x + 1 };
                let px = x & 1;
                let d = x * 3;
                write_site_rgb(
                    plane,
                    row_m,
                    row_c,
                    row_p,
                    x - 1,
                    x,
                    xp1,
                    is_r_row,
                    px == r_x,
                    px == b_x,
                    gains_fp,
                    lut,
                    &mut dst_row[d..d + 3],
                );
                x += 1;
            }
        }

        Some(mean_luma)
    }

    fn update_awb_and_meter_luma(
        &mut self,
        width: usize,
        height: usize,
        r_x: usize,
        r_y: usize,
        b_x: usize,
        b_y: usize,
    ) -> f32 {
        let (mut sum_r, mut cnt_r) = (0u64, 0u64);
        let (mut sum_g, mut cnt_g) = (0u64, 0u64);
        let (mut sum_b, mut cnt_b) = (0u64, 0u64);
        let (mut ae_sum, mut ae_cnt) = (0u64, 0u64);
        let (y_lo, y_hi) = (height / 6, height - height / 6);
        let (x_lo, x_hi) = (width / 6, width - width / 6);

        // Sample full 2×2 Bayer quads so R, G1, G2, and B sites are always sampled equally
        let quad_step = if width >= 640 { 8 } else { 2 };
        let mut y = 0usize;
        while y + 1 < height {
            let row0 = &self.linear_plane[y * width..(y + 1) * width];
            let row1 = &self.linear_plane[(y + 1) * width..(y + 2) * width];
            let in_center_y = y >= y_lo && y < y_hi;
            let mut x = 0usize;
            while x + 1 < width {
                let quad = [
                    (0usize, 0usize, row0[x] as u64),
                    (1usize, 0usize, row0[x + 1] as u64),
                    (0usize, 1usize, row1[x] as u64),
                    (1usize, 1usize, row1[x + 1] as u64),
                ];
                let in_center = in_center_y && x >= x_lo && x < x_hi;
                for (qx, qy, v) in quad {
                    if in_center {
                        ae_sum += v;
                        ae_cnt += 1;
                    }
                    // Exclude clipped highlights and pitch-black noise from Gray-World AWB
                    if (24..=960).contains(&v) {
                        if qx == r_x && qy == r_y {
                            sum_r += v;
                            cnt_r += 1;
                        } else if qx == b_x && qy == b_y {
                            sum_b += v;
                            cnt_b += 1;
                        } else {
                            sum_g += v;
                            cnt_g += 1;
                        }
                    }
                }
                x += quad_step;
            }
            y += quad_step;
        }

        if cnt_r > 32 && cnt_g > 64 && cnt_b > 32 {
            let avg_r = (sum_r as f32 / cnt_r as f32).max(1.0);
            let avg_g = (sum_g as f32 / cnt_g as f32).max(1.0);
            let avg_b = (sum_b as f32 / cnt_b as f32).max(1.0);
            let target_r = (avg_g / avg_r).clamp(0.75, 2.35);
            let target_b = (avg_g / avg_b).clamp(0.75, 2.35);
            let alpha = if self.frame_count < 4 { 0.45 } else { 0.14 };
            self.gain_r += (target_r - self.gain_r) * alpha;
            self.gain_b += (target_b - self.gain_b) * alpha;
        }
        self.frame_count += 1;

        if ae_cnt > 0 {
            (ae_sum as f32) / (ae_cnt as f32 * 1023.0)
        } else {
            0.0
        }
    }
}
