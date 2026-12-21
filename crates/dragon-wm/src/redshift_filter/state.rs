//! Shared runtime state, atomic flags, and downstream symbol cache for the 3-tier filter.

#![cfg_attr(test, allow(dead_code))]

use crate::abi::SyncCell;
use crate::redshift_filter::gl_api::GlApi;
use dragon_common::color_temp::{RgbLut8, BRIGHTNESS_MAX_PCT, KELVIN_NEUTRAL};
use dragon_common::sys::resolve_sym;
use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize};

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct PixmanBox32 {
    pub(super) x1: i32,
    pub(super) y1: i32,
    pub(super) x2: i32,
    pub(super) y2: i32,
}

pub(super) type SetGammaFn =
    unsafe extern "C" fn(*mut c_void, u16, *const u16, *const u16, *const u16);
pub(super) type DamageAllFn = unsafe extern "C" fn(*mut c_void);
pub(super) type OutputEnableFn = unsafe extern "C" fn(*mut c_void) -> c_int;
pub(super) type OutputDisableFn = unsafe extern "C" fn(*mut c_void);
pub(super) type DrmCrtcSetGammaFn =
    unsafe extern "C" fn(c_int, u32, c_int, *mut u16, *mut u16, *mut u16) -> c_int;

pub(super) type PixmanSetClipFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int;
pub(super) type PixmanComposite32Fn = unsafe extern "C" fn(
    c_int,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
);
pub(super) type PixmanRegionRectsFn =
    unsafe extern "C" fn(*mut c_void, *mut c_int) -> *const PixmanBox32;
pub(super) type PixmanGetDataFn = unsafe extern "C" fn(*mut c_void) -> *mut u32;
pub(super) type PixmanGetStrideFn = unsafe extern "C" fn(*mut c_void) -> c_int;
pub(super) type PixmanGetWidthFn = unsafe extern "C" fn(*mut c_void) -> c_int;
pub(super) type PixmanGetHeightFn = unsafe extern "C" fn(*mut c_void) -> c_int;
pub(super) type PixmanGetFormatFn = unsafe extern "C" fn(*mut c_void) -> u32;

pub(super) type EglQuerySurfaceFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, c_int, *mut c_int) -> c_uint;
pub(super) type EglSwapBuffersFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_uint;
pub(super) type EglSwapWithDamageFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_int, c_int) -> c_uint;
pub(super) type EglGetProcAddressFn = unsafe extern "C" fn(*const c_char) -> *mut c_void;
pub(super) type EglGetCurrentContextFn = unsafe extern "C" fn() -> *mut c_void;

pub(super) struct GlProgramEntry {
    pub(super) program: c_uint,
    pub(super) color_loc: c_int,
}

pub(super) struct FilterState {
    pub(super) compositor: usize,
    pub(super) startup_loaded: bool,
    pub(super) rgb_mult: (f32, f32, f32),
    pub(super) lut8: RgbLut8,
    pub(super) hwbuf_clips: HashMap<usize, Vec<PixmanBox32>>,
    pub(super) real_damage_all: Option<DamageAllFn>,
    pub(super) real_output_enable: Option<OutputEnableFn>,
    pub(super) real_output_disable: Option<OutputDisableFn>,
    pub(super) real_drm_set_gamma: Option<DrmCrtcSetGammaFn>,
    pub(super) real_pixman_set_clip: Option<PixmanSetClipFn>,
    pub(super) real_pixman_composite32: Option<PixmanComposite32Fn>,
    pub(super) pixman_region_rects: Option<PixmanRegionRectsFn>,
    pub(super) pixman_get_data: Option<PixmanGetDataFn>,
    pub(super) pixman_get_stride: Option<PixmanGetStrideFn>,
    pub(super) pixman_get_width: Option<PixmanGetWidthFn>,
    pub(super) pixman_get_height: Option<PixmanGetHeightFn>,
    pub(super) pixman_get_format: Option<PixmanGetFormatFn>,
    pub(super) real_egl_query_surface: Option<EglQuerySurfaceFn>,
    pub(super) real_egl_swap_buffers: Option<EglSwapBuffersFn>,
    pub(super) real_egl_get_proc_address: Option<EglGetProcAddressFn>,
    pub(super) gl: GlApi,
    pub(super) gl_programs: HashMap<usize, GlProgramEntry>,
}

impl FilterState {
    fn new() -> Self {
        Self {
            compositor: 0,
            startup_loaded: false,
            rgb_mult: (1.0, 1.0, 1.0),
            lut8: RgbLut8::identity(),
            hwbuf_clips: HashMap::new(),
            real_damage_all: None,
            real_output_enable: None,
            real_output_disable: None,
            real_drm_set_gamma: None,
            real_pixman_set_clip: None,
            real_pixman_composite32: None,
            pixman_region_rects: None,
            pixman_get_data: None,
            pixman_get_stride: None,
            pixman_get_width: None,
            pixman_get_height: None,
            pixman_get_format: None,
            real_egl_query_surface: None,
            real_egl_swap_buffers: None,
            real_egl_get_proc_address: None,
            gl: GlApi::empty(),
            gl_programs: HashMap::new(),
        }
    }
}

static FILTER: SyncCell<Option<FilterState>> = SyncCell(UnsafeCell::new(None));
pub(super) static COLOR_TEMP_KELVIN: AtomicU32 = AtomicU32::new(KELVIN_NEUTRAL);
pub(super) static SCREEN_BRIGHTNESS_PCT: AtomicU32 = AtomicU32::new(BRIGHTNESS_MAX_PCT);
pub(super) static SW_COLOR_FILTER_ACTIVE: AtomicBool = AtomicBool::new(false);
pub(super) static IN_OUR_SET_GAMMA: AtomicBool = AtomicBool::new(false);
pub(super) static LAST_GAMMA_RC: AtomicI32 = AtomicI32::new(-1);
pub(super) static REAL_SWAP_DAMAGE_KHR: AtomicUsize = AtomicUsize::new(0);
pub(super) static REAL_SWAP_DAMAGE_EXT: AtomicUsize = AtomicUsize::new(0);

pub(super) unsafe fn state_mut() -> &'static mut FilterState {
    let slot = &mut *FILTER.0.get();
    if slot.is_none() {
        *slot = Some(FilterState::new());
    }
    slot.as_mut().unwrap()
}

pub(super) unsafe fn damage_all(st: &mut FilterState) {
    if st.compositor == 0 {
        return;
    }
    if st.real_damage_all.is_none() {
        let p = resolve_sym(b"weston_compositor_damage_all\0");
        if !p.is_null() {
            st.real_damage_all = Some(std::mem::transmute_copy(&p));
        }
    }
    if let Some(dmg) = st.real_damage_all {
        dmg(st.compositor as *mut c_void);
    }
}
