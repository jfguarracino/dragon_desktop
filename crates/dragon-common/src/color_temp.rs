//! Pure-Rust Color Temperature Science, Hardware Gamma LUT & Pixman Scanout Filter
//! (`color_temp.rs`), shared across BesOS compositor (`libbesos-wm.so`) and `bes-redshift`.

use crate::config::{find_besos_config_file, parse_toml_kv};
use crate::sys::{localtime_r, time, Tm};
use std::fs;

/// Lowest supported warm color temperature (deep amber / zero blue).
pub const KELVIN_MIN: u32 = 1900;
/// Neutral daylight reference temperature (exact 1.0, 1.0, 1.0 identity — filter OFF).
pub const KELVIN_NEUTRAL: u32 = 6500;
/// Lowest safe software/hardware screen brightness percentage (prevents unreadable black screen).
pub const BRIGHTNESS_MIN_PCT: u32 = 10;
/// Full unattenuated screen brightness percentage (exact 1.0 multiplier).
pub const BRIGHTNESS_MAX_PCT: u32 = 100;

// Standard `<pixman.h>` 32-bit format codes for scanout dumb buffers.
pub const PIXMAN_A8R8G8B8: u32 = 0x2002_8888;
pub const PIXMAN_X8R8G8B8: u32 = 0x2002_0888;
pub const PIXMAN_A8B8G8R8: u32 = 0x2003_8888;
pub const PIXMAN_X8B8G8R8: u32 = 0x2003_0888;
pub const PIXMAN_B8G8R8A8: u32 = 0x2004_8888;
pub const PIXMAN_B8G8R8X8: u32 = 0x2004_0888;
pub const PIXMAN_R8G8B8A8: u32 = 0x2005_8888;
pub const PIXMAN_R8G8B8X8: u32 = 0x2005_0888;
pub const PIXMAN_R5G6B5: u32 = 0x1002_0565;
pub const PIXMAN_A2R10G10B10: u32 = 0x2002_2aaa;
pub const PIXMAN_X2R10G10B10: u32 = 0x2002_0aaa;
pub const PIXMAN_A2B10G10R10: u32 = 0x2003_2aaa;
pub const PIXMAN_X2B10G10R10: u32 = 0x2003_0aaa;

/// Converts a color temperature in Kelvin (`1900..=6500`) into linear per-channel RGB
/// multipliers `(r, g, b)` normalized so that `6500K` is identically `(1.0, 1.0, 1.0)`.
///
/// Uses the Planckian / Tanner Helland blackbody approximation normalized at 6500K so:
/// - Pure black `(0, 0, 0)` always remains `(0, 0, 0)`.
/// - Red stays at `1.0` to retain crisp brightness and contrast.
/// - Green and especially Blue attenuate smoothly and monotonically as Kelvin decreases:
///   - `6500K` (0%):   `(1.000, 1.000, 1.000)` — Neutral
///   - `4500K` (50%):  `(1.000, 0.856, 0.750)` — Balanced warm amber
///   - `3500K` (75%):  `(1.000, 0.758, 0.563)` — Warm evening night light
///   - `2500K` (100%): `(1.000, 0.626, 0.280)` — Deep candlelit blue-light cut
pub fn kelvin_to_rgb_multipliers(kelvin: u32) -> (f32, f32, f32) {
    if kelvin >= KELVIN_NEUTRAL {
        return (1.0, 1.0, 1.0);
    }
    let t = (kelvin.clamp(KELVIN_MIN, KELVIN_NEUTRAL) as f64) / 100.0;
    let t_ref = (KELVIN_NEUTRAL as f64) / 100.0; // 65.0

    let g_raw = |x: f64| -> f64 { (99.470_802_586_1 * x.ln() - 161.119_568_166_1).max(0.0) };
    let b_raw = |x: f64| -> f64 {
        if x <= 19.0 {
            0.0
        } else {
            (138.517_731_223_1 * (x - 10.0).ln() - 305.044_792_730_7).max(0.0)
        }
    };

    let g = (g_raw(t) / g_raw(t_ref)).clamp(0.0, 1.0) as f32;
    let b = (b_raw(t) / b_raw(t_ref)).clamp(0.0, 1.0) as f32;
    (1.0, g, b)
}

/// Combines Redshift color temperature (`1900..=6500K`) with compositor display brightness
/// (`10..=100%`) multiplicatively so both work together without ever overwriting each other.
///
/// At `kelvin >= 6500` and `brightness_pct >= 100`, returns exact `(1.0, 1.0, 1.0)` identity.
pub fn combined_rgb_multipliers(kelvin: u32, brightness_pct: u32) -> (f32, f32, f32) {
    let pct = brightness_pct.clamp(BRIGHTNESS_MIN_PCT, BRIGHTNESS_MAX_PCT);
    let (kr, kg, kb) = kelvin_to_rgb_multipliers(kelvin);
    if pct >= BRIGHTNESS_MAX_PCT {
        return (kr, kg, kb);
    }
    let scale = (pct as f32) / 100.0;
    (kr * scale, kg * scale, kb * scale)
}

/// Builds 16-bit hardware DRM CRTC gamma LUT ramps `(r, g, b)` of length `size` (`0..=65535`)
/// combining both color temperature (`kelvin`) and display brightness (`brightness_pct`).
pub fn build_gamma_lut_u16_with_brightness(
    size: usize,
    kelvin: u32,
    brightness_pct: u32,
) -> (Vec<u16>, Vec<u16>, Vec<u16>) {
    if size < 2 {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let (rm, gm, bm) = combined_rgb_multipliers(kelvin, brightness_pct);
    let denom = (size - 1) as f64;
    let mut r = Vec::with_capacity(size);
    let mut g = Vec::with_capacity(size);
    let mut b = Vec::with_capacity(size);
    for i in 0..size {
        let base = (i as f64 / denom) * 65535.0;
        r.push((base * (rm as f64)).round().clamp(0.0, 65535.0) as u16);
        g.push((base * (gm as f64)).round().clamp(0.0, 65535.0) as u16);
        b.push((base * (bm as f64)).round().clamp(0.0, 65535.0) as u16);
    }
    (r, g, b)
}

/// Builds 16-bit hardware DRM CRTC gamma LUT ramps `(r, g, b)` of length `size` (`0..=65535`).
///
/// At `kelvin >= 6500`, produces an exact linear identity ramp.
pub fn build_gamma_lut_u16(size: usize, kelvin: u32) -> (Vec<u16>, Vec<u16>, Vec<u16>) {
    build_gamma_lut_u16_with_brightness(size, kelvin, BRIGHTNESS_MAX_PCT)
}

/// Precomputed 256-entry 8-bit per-channel RGB lookup table for fast scanout pixel filtering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RgbLut8 {
    pub r: [u8; 256],
    pub g: [u8; 256],
    pub b: [u8; 256],
}

impl RgbLut8 {
    pub const fn identity() -> Self {
        let mut t = [0u8; 256];
        let mut i = 0usize;
        while i < 256 {
            t[i] = i as u8;
            i += 1;
        }
        Self { r: t, g: t, b: t }
    }

    pub fn from_kelvin(kelvin: u32) -> Self {
        Self::from_kelvin_and_brightness(kelvin, BRIGHTNESS_MAX_PCT)
    }

    pub fn from_kelvin_and_brightness(kelvin: u32, brightness_pct: u32) -> Self {
        let pct = brightness_pct.clamp(BRIGHTNESS_MIN_PCT, BRIGHTNESS_MAX_PCT);
        if kelvin >= KELVIN_NEUTRAL && pct >= BRIGHTNESS_MAX_PCT {
            return Self::identity();
        }
        let (rm, gm, bm) = combined_rgb_multipliers(kelvin, pct);
        let mut r = [0u8; 256];
        let mut g = [0u8; 256];
        let mut b = [0u8; 256];
        for i in 0..256 {
            let v = i as f32;
            r[i] = (v * rm).round().clamp(0.0, 255.0) as u8;
            g[i] = (v * gm).round().clamp(0.0, 255.0) as u8;
            b[i] = (v * bm).round().clamp(0.0, 255.0) as u8;
        }
        Self { r, g, b }
    }

    pub fn is_identity(&self) -> bool {
        self.r[255] == 255 && self.g[255] == 255 && self.b[255] == 255
    }

    /// Applies this RGB LUT in-place to the clamped rectangle `[x1..x2, y1..y2)` inside
    /// a Pixman scanout buffer.
    ///
    /// # Safety
    /// `data` must point to a valid writable buffer of at least `(height as usize) * stride` bytes.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn apply_to_pixman_rect(
        &self,
        data: *mut u8,
        stride: usize,
        width: i32,
        height: i32,
        format: u32,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
    ) {
        if data.is_null() || stride == 0 || width <= 0 || height <= 0 || self.is_identity() {
            return;
        }
        let rx1 = x1.clamp(0, width) as usize;
        let ry1 = y1.clamp(0, height) as usize;
        let rx2 = x2.clamp(0, width) as usize;
        let ry2 = y2.clamp(0, height) as usize;
        if rx1 >= rx2 || ry1 >= ry2 {
            return;
        }

        match format {
            PIXMAN_X8R8G8B8 | PIXMAN_A8R8G8B8 | PIXMAN_X8B8G8R8 | PIXMAN_A8B8G8R8
            | PIXMAN_R8G8B8X8 | PIXMAN_R8G8B8A8 | PIXMAN_B8G8R8X8 | PIXMAN_B8G8R8A8 => {
                if rx2 * 4 > stride {
                    return;
                }
                // Little-endian 32-bit pixel byte offsets `(r_off, g_off, b_off)`.
                let (ro, go, bo) = match format {
                    PIXMAN_X8R8G8B8 | PIXMAN_A8R8G8B8 => (2, 1, 0),
                    PIXMAN_X8B8G8R8 | PIXMAN_A8B8G8R8 => (0, 1, 2),
                    PIXMAN_R8G8B8X8 | PIXMAN_R8G8B8A8 => (3, 2, 1),
                    _ => (1, 2, 3),
                };
                for y in ry1..ry2 {
                    let row = data.add(y * stride);
                    let mut p = row.add(rx1 * 4);
                    let end = row.add(rx2 * 4);
                    while p < end {
                        *p.add(ro) = self.r[*p.add(ro) as usize];
                        *p.add(go) = self.g[*p.add(go) as usize];
                        *p.add(bo) = self.b[*p.add(bo) as usize];
                        p = p.add(4);
                    }
                }
            }
            PIXMAN_R5G6B5 => {
                if rx2 * 2 > stride {
                    return;
                }
                for y in ry1..ry2 {
                    let row = data.add(y * stride) as *mut u16;
                    for x in rx1..rx2 {
                        let px = *row.add(x);
                        let r8 = ((px >> 11) & 0x1f) as usize;
                        let g8 = ((px >> 5) & 0x3f) as usize;
                        let b8 = (px & 0x1f) as usize;
                        let nr = (self.r[(r8 << 3) | (r8 >> 2)] >> 3) as u16;
                        let ng = (self.g[(g8 << 2) | (g8 >> 4)] >> 2) as u16;
                        let nb = (self.b[(b8 << 3) | (b8 >> 2)] >> 3) as u16;
                        *row.add(x) = (nr << 11) | (ng << 5) | nb;
                    }
                }
            }
            PIXMAN_X2R10G10B10 | PIXMAN_A2R10G10B10 | PIXMAN_X2B10G10R10 | PIXMAN_A2B10G10R10 => {
                if rx2 * 4 > stride {
                    return;
                }
                let is_bgr = format == PIXMAN_X2B10G10R10 || format == PIXMAN_A2B10G10R10;
                let rm = self.r[255] as u32;
                let gm = self.g[255] as u32;
                let bm = self.b[255] as u32;
                for y in ry1..ry2 {
                    let row = data.add(y * stride) as *mut u32;
                    for x in rx1..rx2 {
                        let px = *row.add(x);
                        let a = px & 0xC000_0000;
                        let c2 = (px >> 20) & 0x3ff;
                        let c1 = (px >> 10) & 0x3ff;
                        let c0 = px & 0x3ff;
                        let (nc2, nc1, nc0) = if is_bgr {
                            ((c2 * bm + 127) / 255, (c1 * gm + 127) / 255, (c0 * rm + 127) / 255)
                        } else {
                            ((c2 * rm + 127) / 255, (c1 * gm + 127) / 255, (c0 * bm + 127) / 255)
                        };
                        *row.add(x) = a | ((nc2.min(0x3ff)) << 20) | ((nc1.min(0x3ff)) << 10) | nc0.min(0x3ff);
                    }
                }
            }
            _ => {}
        }
    }
}

fn parse_hhmm(raw: &str) -> Option<u32> {
    let mut parts = raw.trim().split(':');
    let h: u32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    if h < 24 && m < 60 {
        Some(h * 60 + m)
    } else {
        None
    }
}

fn time_in_window(now_mins: u32, start_mins: u32, end_mins: u32) -> bool {
    if start_mins > end_mins {
        now_mins >= start_mins || now_mins < end_mins
    } else {
        now_mins >= start_mins && now_mins < end_mins
    }
}

/// Evaluates a `redshift.toml` string for a given local wall-clock minute of day (`0..1440`),
/// returning the effective display color temperature in Kelvin (`6500` when inactive/off).
pub fn evaluate_redshift_toml(toml_txt: &str, now_minutes: u32) -> u32 {
    let mut enabled = false;
    let mut mode = String::from("off");
    let mut intensity: Option<u32> = None;
    let mut temperature: Option<u32> = None;
    let mut start_time = String::from("20:00");
    let mut end_time = String::from("07:00");

    for (k, v) in parse_toml_kv(toml_txt) {
        let vl = v.to_ascii_lowercase();
        match k.as_str() {
            "enabled" => enabled = vl == "true" || vl == "1",
            "mode" => mode = vl,
            "intensity" => {
                if let Ok(n) = vl.parse::<u32>() {
                    intensity = Some(n.min(100));
                }
            }
            "temperature" => {
                if let Ok(t) = vl.parse::<u32>() {
                    temperature = Some(t.clamp(KELVIN_MIN, KELVIN_NEUTRAL));
                }
            }
            "start_time" => start_time = v,
            "end_time" => end_time = v,
            _ => {}
        }
    }

    if !enabled || mode == "off" {
        return KELVIN_NEUTRAL;
    }

    let active = match mode.as_str() {
        "always" => true,
        "fixed" => {
            let s = parse_hhmm(&start_time).unwrap_or(20 * 60);
            let e = parse_hhmm(&end_time).unwrap_or(7 * 60);
            time_in_window(now_minutes, s, e)
        }
        "system_time" => time_in_window(now_minutes, 19 * 60, 7 * 60),
        _ => false,
    };

    if !active {
        return KELVIN_NEUTRAL;
    }

    if let Some(i) = intensity {
        // Matches bes-redshift scale: 0% -> 6500K, 50% -> 4500K, 100% -> 2500K
        6500u32.saturating_sub(i.min(100) * 40).clamp(2500, KELVIN_NEUTRAL)
    } else {
        temperature.unwrap_or(4500).clamp(KELVIN_MIN, KELVIN_NEUTRAL)
    }
}

/// Loads `~/.config/besos/redshift.toml` (or `/etc/besos/redshift.toml`) and returns the
/// startup color temperature in Kelvin (`6500` when disabled or outside schedule).
pub fn load_startup_color_temp_kelvin() -> u32 {
    let Some((path, _)) = find_besos_config_file("redshift.toml") else {
        return KELVIN_NEUTRAL;
    };
    let Ok(txt) = fs::read_to_string(&path) else {
        return KELVIN_NEUTRAL;
    };
    let now_mins = unsafe {
        let now = time(std::ptr::null_mut());
        let mut tm = Tm::default();
        if !localtime_r(&now, &mut tm).is_null() {
            (tm.tm_hour.clamp(0, 23) as u32) * 60 + (tm.tm_min.clamp(0, 59) as u32)
        } else {
            12 * 60
        }
    };
    evaluate_redshift_toml(&txt, now_mins)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kelvin_to_rgb_neutral_and_monotonic_blue_reduction() {
        assert_eq!(kelvin_to_rgb_multipliers(6500), (1.0, 1.0, 1.0));
        assert_eq!(kelvin_to_rgb_multipliers(8000), (1.0, 1.0, 1.0));

        let (r55, g55, b55) = kelvin_to_rgb_multipliers(5500);
        let (r45, g45, b45) = kelvin_to_rgb_multipliers(4500);
        let (r35, g35, b35) = kelvin_to_rgb_multipliers(3500);
        let (r25, g25, b25) = kelvin_to_rgb_multipliers(2500);

        assert_eq!((r55, r45, r35, r25), (1.0, 1.0, 1.0, 1.0));
        assert!(1.0 > g55 && g55 > g45 && g45 > g35 && g35 > g25 && g25 > 0.5);
        assert!(1.0 > b55 && b55 > b45 && b45 > b35 && b35 > b25 && b25 > 0.15);
        // At 2500K (100% intensity), blue light must be cut by > 65%
        assert!(b25 < 0.35, "Expected strong blue cut at 2500K, got b={b25}");
    }

    #[test]
    fn test_gamma_lut_u16_preserves_black_and_identity() {
        let (r, g, b) = build_gamma_lut_u16(256, 6500);
        assert_eq!(r.len(), 256);
        assert_eq!((r[0], g[0], b[0]), (0, 0, 0));
        assert_eq!((r[255], g[255], b[255]), (65535, 65535, 65535));
        assert_eq!(r, g);
        assert_eq!(g, b);

        let (wr, wg, wb) = build_gamma_lut_u16(256, 2500);
        assert_eq!((wr[0], wg[0], wb[0]), (0, 0, 0));
        assert_eq!(wr[255], 65535);
        assert!(wg[255] < 45000 && wg[255] > 35000);
        assert!(wb[255] < 22000 && wb[255] > 14000);
    }

    #[test]
    fn test_pixman_lut_filters_rect_and_preserves_black_and_outside_pixels() {
        let lut = RgbLut8::from_kelvin(2500);
        assert!(!lut.is_identity());
        assert_eq!(RgbLut8::from_kelvin(6500), RgbLut8::identity());

        // 2x2 PIXMAN_X8R8G8B8 buffer ([B, G, R, X] per pixel)
        let mut buf: [u8; 16] = [
            255, 255, 255, 255, // (0,0) white -> inside rect
            0, 0, 0, 255,       // (1,0) black -> inside rect
            255, 255, 255, 255, // (0,1) white -> outside rect
            200, 150, 100, 255, // (1,1) color -> outside rect
        ];
        unsafe {
            lut.apply_to_pixman_rect(buf.as_mut_ptr(), 8, 2, 2, PIXMAN_X8R8G8B8, 0, 0, 2, 1);
        }
        // (0,0) white shifted warm: R=255, G~160, B~71
        assert_eq!(buf[2], 255);
        assert!(buf[1] < 175 && buf[1] > 145, "G={}", buf[1]);
        assert!(buf[0] < 85 && buf[0] > 55, "B={}", buf[0]);
        // (1,0) pure black stays pure black
        assert_eq!(&buf[4..7], &[0, 0, 0]);
        // Row 1 outside clip rect untouched
        assert_eq!(&buf[8..16], &[255, 255, 255, 255, 200, 150, 100, 255]);
    }

    #[test]
    fn test_evaluate_redshift_toml_modes() {
        let off = "[redshift]\nenabled = false\nmode = \"off\"\nintensity = 50\n";
        assert_eq!(evaluate_redshift_toml(off, 22 * 60), 6500);

        let always = "[redshift]\nenabled = true\nmode = \"always\"\nintensity = 100\n";
        assert_eq!(evaluate_redshift_toml(always, 12 * 60), 2500);

        let fixed = "[redshift]\nenabled = true\nmode = \"fixed\"\nintensity = 50\nstart_time = \"20:00\"\nend_time = \"07:00\"\n";
        assert_eq!(evaluate_redshift_toml(fixed, 14 * 60), 6500);
        assert_eq!(evaluate_redshift_toml(fixed, 21 * 60), 4500);
        assert_eq!(evaluate_redshift_toml(fixed, 3 * 60), 4500);
    }

    #[test]
    fn test_combined_color_temp_and_brightness_scaling() {
        assert_eq!(combined_rgb_multipliers(6500, 100), (1.0, 1.0, 1.0));
        let (r50, g50, b50) = combined_rgb_multipliers(6500, 50);
        assert!((r50 - 0.5).abs() < 1e-5 && (g50 - 0.5).abs() < 1e-5 && (b50 - 0.5).abs() < 1e-5);

        let lut50 = RgbLut8::from_kelvin_and_brightness(6500, 50);
        assert!(!lut50.is_identity());
        assert_eq!((lut50.r[0], lut50.g[0], lut50.b[0]), (0, 0, 0));
        assert_eq!((lut50.r[255], lut50.g[255], lut50.b[255]), (128, 128, 128));

        // Combined Redshift + Dimming preserves black and scales all channels cleanly
        let (r, g, b) = build_gamma_lut_u16_with_brightness(256, 4500, 50);
        assert_eq!((r[0], g[0], b[0]), (0, 0, 0));
        assert!(r[255] > 32000 && r[255] < 33500);
        assert!(g[255] < r[255] && b[255] < g[255]);
    }
}
