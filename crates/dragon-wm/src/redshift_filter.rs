//! Universal 3-Tier Compositor Blue-Light & Brightness Filter (`libbesos-wm.so`).
//!
//! 1. **Tier 1 — Native Hardware DRM CRTC Gamma LUT** (`weston_output->set_gamma` /
//!    `drmModeCrtcSetGamma`): zero CPU/GPU overhead on real hardware GPUs.
//! 2. **Tier 2 — OpenGL ES Multiplicative Post-Pass** (`gl.rs`): fullscreen multiply quad
//!    before `eglSwapBuffers` / `eglSwapBuffersWithDamageKHR/EXT`.
//! 3. **Tier 3 — Pixman Scanout RGB LUT** (`pixman.rs`): 256-entry per-channel LUT on
//!    `po->hw_buffer` clip rects right after `shadow_image -> hw_buffer` copy.

#![cfg_attr(test, allow(dead_code, unused_imports))]

mod gl;
mod gl_api;
mod pixman;
mod state;

use crate::abi::{OFF_OUTPUT_GAMMA_SIZE, OFF_OUTPUT_SET_GAMMA};
use crate::views::collect_outputs;
use dragon_common::brightness::{find_best_backlight_in_dir, load_saved_brightness_pct};
use dragon_common::color_temp::{
    build_gamma_lut_u16_with_brightness, combined_rgb_multipliers, load_startup_color_temp_kelvin,
    RgbLut8, BRIGHTNESS_MAX_PCT, BRIGHTNESS_MIN_PCT, KELVIN_MIN, KELVIN_NEUTRAL,
};
use dragon_common::sys::{resolve_next, resolve_next_or_lib};
use state::{
    damage_all, state_mut, SetGammaFn, COLOR_TEMP_KELVIN, IN_OUR_SET_GAMMA, LAST_GAMMA_RC,
    SCREEN_BRIGHTNESS_PCT, SW_COLOR_FILTER_ACTIVE,
};
use std::ffi::{c_int, c_void};
use std::ptr;
use std::sync::atomic::Ordering;

unsafe fn try_set_output_gamma(output: *mut c_void, kelvin: u32, brightness_pct: u32) -> bool {
    if output.is_null() {
        return false;
    }
    let base = output as *const u8;
    let gamma_size = ptr::read_unaligned(base.add(OFF_OUTPUT_GAMMA_SIZE) as *const u16);
    if gamma_size < 2 {
        return false;
    }
    let set_gamma_raw = ptr::read_unaligned(base.add(OFF_OUTPUT_SET_GAMMA) as *const usize);
    if set_gamma_raw == 0 {
        return false;
    }
    let set_gamma: SetGammaFn = std::mem::transmute(set_gamma_raw);
    let (r, g, b) = build_gamma_lut_u16_with_brightness(gamma_size as usize, kelvin, brightness_pct);
    if r.len() != gamma_size as usize {
        return false;
    }

    LAST_GAMMA_RC.store(-1, Ordering::Release);
    IN_OUR_SET_GAMMA.store(true, Ordering::Release);
    set_gamma(output, gamma_size, r.as_ptr(), g.as_ptr(), b.as_ptr());
    IN_OUR_SET_GAMMA.store(false, Ordering::Release);

    LAST_GAMMA_RC.load(Ordering::Acquire) == 0
}

/// Returns the currently active compositor brightness percentage (`10..=100`).
pub fn current_brightness_pct() -> u32 {
    SCREEN_BRIGHTNESS_PCT.load(Ordering::Acquire)
}

/// Registers the Weston compositor pointer and restores saved `redshift.toml` color temperature
/// and saved compositor brightness (when no writable hardware backlight is present).
pub unsafe fn register_compositor(compositor: *mut c_void) {
    let st = state_mut();
    st.compositor = compositor as usize;
    if !st.startup_loaded {
        st.startup_loaded = true;
        let startup_k = load_startup_color_temp_kelvin();
        let has_hw_bl = find_best_backlight_in_dir(std::path::Path::new("/sys/class/backlight"))
            .is_some_and(|d| d.writable);
        let startup_b = if has_hw_bl {
            BRIGHTNESS_MAX_PCT
        } else {
            load_saved_brightness_pct()
        };
        if startup_k < KELVIN_NEUTRAL || startup_b < BRIGHTNESS_MAX_PCT {
            let _ = apply_display_filter(startup_k, startup_b);
        }
    }
}

/// Applies the requested color temperature (`1900..=6500` Kelvin) while preserving current
/// compositor brightness.
pub unsafe fn apply_color_temp(kelvin: u32) -> &'static str {
    let cur_b = SCREEN_BRIGHTNESS_PCT.load(Ordering::Acquire);
    apply_display_filter(kelvin, cur_b)
}

/// Applies compositor-level screen brightness (`10..=100%`) while preserving active Redshift
/// color temperature.
pub unsafe fn apply_brightness_pct(brightness_pct: u32) -> &'static str {
    let cur_k = COLOR_TEMP_KELVIN.load(Ordering::Acquire);
    apply_display_filter(cur_k, brightness_pct)
}

/// Applies combined `(kelvin, brightness_pct)` across all Weston outputs via the 3-tier pipeline.
///
/// Returns a short mode summary (`"off"`, `"hw-gamma"`, or `"sw-compositor"`) for logging.
pub unsafe fn apply_display_filter(kelvin: u32, brightness_pct: u32) -> &'static str {
    let clamped_k = kelvin.clamp(KELVIN_MIN, KELVIN_NEUTRAL);
    let clamped_b = brightness_pct.clamp(BRIGHTNESS_MIN_PCT, BRIGHTNESS_MAX_PCT);
    let st = state_mut();

    COLOR_TEMP_KELVIN.store(clamped_k, Ordering::Release);
    SCREEN_BRIGHTNESS_PCT.store(clamped_b, Ordering::Release);
    st.rgb_mult = combined_rgb_multipliers(clamped_k, clamped_b);
    st.lut8 = RgbLut8::from_kelvin_and_brightness(clamped_k, clamped_b);

    let outputs = collect_outputs(st.compositor);

    if clamped_k >= KELVIN_NEUTRAL && clamped_b >= BRIGHTNESS_MAX_PCT {
        for &out in &outputs {
            let _ = try_set_output_gamma(out, KELVIN_NEUTRAL, BRIGHTNESS_MAX_PCT);
        }
        let was_sw = SW_COLOR_FILTER_ACTIVE.swap(false, Ordering::AcqRel);
        st.hwbuf_clips.clear();
        if was_sw || !outputs.is_empty() {
            damage_all(st);
        }
        return "off";
    }

    // Tier 1: Attempt native hardware CRTC gamma LUT on every enabled output.
    let mut hw_ok_count = 0usize;
    for &out in &outputs {
        if try_set_output_gamma(out, clamped_k, clamped_b) {
            hw_ok_count += 1;
        }
    }

    if !outputs.is_empty() && hw_ok_count == outputs.len() {
        let was_sw = SW_COLOR_FILTER_ACTIVE.swap(false, Ordering::AcqRel);
        st.hwbuf_clips.clear();
        if was_sw {
            damage_all(st);
        }
        return "hw-gamma";
    }

    // Tier 2 / Tier 3: At least one output lacks hardware CRTC gamma (`gamma_size == 0`,
    // QEMU `bochs-drm`, `simpledrm`, `virtio_gpu`, `fbdev`, etc.). Reset any partially
    // applied hardware gamma back to linear so no output is ever double-filtered, then
    // activate the compositor multiplicative RGB pass (GL or Pixman) and force repaint.
    if hw_ok_count > 0 {
        for &out in &outputs {
            let _ = try_set_output_gamma(out, KELVIN_NEUTRAL, BRIGHTNESS_MAX_PCT);
        }
    }
    SW_COLOR_FILTER_ACTIVE.store(true, Ordering::Release);
    damage_all(st);
    "sw-compositor"
}

#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn drmModeCrtcSetGamma(
    fd: c_int,
    crtc_id: u32,
    size: c_int,
    red: *mut u16,
    green: *mut u16,
    blue: *mut u16,
) -> c_int {
    let st = state_mut();
    if st.real_drm_set_gamma.is_none() {
        let p = resolve_next_or_lib(b"libdrm.so.2\0", b"drmModeCrtcSetGamma\0");
        if !p.is_null() {
            st.real_drm_set_gamma = Some(std::mem::transmute_copy(&p));
        }
    }
    let rc = if let Some(real_fn) = st.real_drm_set_gamma {
        real_fn(fd, crtc_id, size, red, green, blue)
    } else {
        -1
    };
    if IN_OUR_SET_GAMMA.load(Ordering::Acquire) {
        LAST_GAMMA_RC.store(rc, Ordering::Release);
    }
    rc
}

#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn weston_output_enable(output: *mut c_void) -> c_int {
    let st = state_mut();
    if st.real_output_enable.is_none() {
        let p = resolve_next(b"weston_output_enable\0");
        if !p.is_null() {
            st.real_output_enable = Some(std::mem::transmute_copy(&p));
        }
    }
    let Some(real_fn) = st.real_output_enable else {
        return -1;
    };
    let rc = real_fn(output);
    if rc == 0 {
        let cur_k = COLOR_TEMP_KELVIN.load(Ordering::Acquire);
        let cur_b = SCREEN_BRIGHTNESS_PCT.load(Ordering::Acquire);
        if cur_k < KELVIN_NEUTRAL || cur_b < BRIGHTNESS_MAX_PCT {
            let _ = apply_display_filter(cur_k, cur_b);
        }
        crate::display_control::publish_live_displays();
    }
    rc
}

#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn weston_output_disable(output: *mut c_void) {
    let st = state_mut();
    if st.real_output_disable.is_none() {
        let p = resolve_next(b"weston_output_disable\0");
        if !p.is_null() {
            st.real_output_disable = Some(std::mem::transmute_copy(&p));
        }
    }
    if let Some(real_fn) = st.real_output_disable {
        real_fn(output);
    }
    crate::display_control::publish_live_displays();
}
