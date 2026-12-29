//! `libweston-13` display control API table, state singleton, and low-level head/mode helpers.

use crate::abi::{
    SyncCell, WlList, WlListener, OFF_COMPOSITOR_OUTPUT_RESIZED_SIGNAL, OFF_MODE_HEIGHT,
    OFF_MODE_LINK, OFF_MODE_REFRESH, OFF_MODE_WIDTH, OFF_OUTPUT_MODE_LIST,
};
use crate::display_control::snapshot::on_heads_changed;
use dragon_common::display_ipc::LiveDisplayMode;
use dragon_common::sys::resolve_sym;
use std::cell::UnsafeCell;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr};
use std::ptr;

pub(super) const WESTON_DRM_BACKEND_OUTPUT_PREFERRED: c_int = 2;
pub(super) const WESTON_DRM_OUTPUT_API_SIZE: usize = 40;

#[repr(C)]
pub(super) struct WestonDrmOutputApiV1 {
    pub(super) set_mode: unsafe extern "C" fn(*mut c_void, c_int, *const c_char) -> c_int,
    _set_gbm_format: *const c_void,
    _set_seat: *const c_void,
    _set_max_bpc: *const c_void,
    _set_content_type: *const c_void,
}

type IterateHeadsFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
type HeadGetNameFn = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type HeadBoolFn = unsafe extern "C" fn(*mut c_void) -> u8;
type HeadGetOutputFn = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type OutputModeSetNativeFn = unsafe extern "C" fn(*mut c_void, *mut c_void, c_int) -> c_int;
type OutputSetScaleFn = unsafe extern "C" fn(*mut c_void, c_int);
type OutputSetTransformFn = unsafe extern "C" fn(*mut c_void, c_uint);
type OutputMoveFn = unsafe extern "C" fn(*mut c_void, f64, f64);
type OutputEnableFn = unsafe extern "C" fn(*mut c_void) -> c_int;
type OutputDisableFn = unsafe extern "C" fn(*mut c_void);
type OutputDestroyFn = unsafe extern "C" fn(*mut c_void);
type OutputAttachHeadFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int;
type HeadDetachFn = unsafe extern "C" fn(*mut c_void);
type CreateOutputFn = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
type DamageAllFn = unsafe extern "C" fn(*mut c_void);
type AddHeadsChangedFn = unsafe extern "C" fn(*mut c_void, *mut WlListener);
type PluginApiGetFn = unsafe extern "C" fn(*mut c_void, *const c_char, usize) -> *const c_void;

pub(super) struct DisplayCtrlApi {
    resolved: bool,
    pub(super) iterate_heads: Option<IterateHeadsFn>,
    pub(super) head_get_name: Option<HeadGetNameFn>,
    pub(super) head_is_connected: Option<HeadBoolFn>,
    pub(super) head_is_enabled: Option<HeadBoolFn>,
    pub(super) head_get_output: Option<HeadGetOutputFn>,
    pub(super) output_mode_set_native: Option<OutputModeSetNativeFn>,
    pub(super) output_set_scale: Option<OutputSetScaleFn>,
    pub(super) output_set_transform: Option<OutputSetTransformFn>,
    pub(super) output_move: Option<OutputMoveFn>,
    pub(super) output_enable: Option<OutputEnableFn>,
    pub(super) output_disable: Option<OutputDisableFn>,
    pub(super) output_destroy: Option<OutputDestroyFn>,
    pub(super) output_attach_head: Option<OutputAttachHeadFn>,
    pub(super) head_detach: Option<HeadDetachFn>,
    pub(super) create_output: Option<CreateOutputFn>,
    pub(super) damage_all: Option<DamageAllFn>,
    pub(super) add_heads_changed: Option<AddHeadsChangedFn>,
    pub(super) plugin_api_get: Option<PluginApiGetFn>,
}

impl DisplayCtrlApi {
    const fn new() -> Self {
        Self {
            resolved: false,
            iterate_heads: None,
            head_get_name: None,
            head_is_connected: None,
            head_is_enabled: None,
            head_get_output: None,
            output_mode_set_native: None,
            output_set_scale: None,
            output_set_transform: None,
            output_move: None,
            output_enable: None,
            output_disable: None,
            output_destroy: None,
            output_attach_head: None,
            head_detach: None,
            create_output: None,
            damage_all: None,
            add_heads_changed: None,
            plugin_api_get: None,
        }
    }
}

pub(super) struct DisplayCtrlState {
    pub(super) compositor: usize,
    pub(super) heads_listener_registered: bool,
    pub(super) applying_plan: bool,
    pub(super) in_heads_changed: bool,
    pub(super) seen_connected_heads: Vec<String>,
    pub(super) heads_listener: WlListener,
    pub(super) api: DisplayCtrlApi,
}

impl DisplayCtrlState {
    const fn new() -> Self {
        Self {
            compositor: 0,
            heads_listener_registered: false,
            applying_plan: false,
            in_heads_changed: false,
            seen_connected_heads: Vec::new(),
            heads_listener: WlListener {
                link: WlList {
                    prev: ptr::null_mut(),
                    next: ptr::null_mut(),
                },
                notify: Some(on_heads_changed),
            },
            api: DisplayCtrlApi::new(),
        }
    }
}

static DISPLAY_CTRL: SyncCell<DisplayCtrlState> =
    SyncCell(UnsafeCell::new(DisplayCtrlState::new()));

#[inline]
pub(super) unsafe fn ctrl_mut() -> &'static mut DisplayCtrlState {
    &mut *DISPLAY_CTRL.0.get()
}

pub(super) unsafe fn resolve_api(api: &mut DisplayCtrlApi) {
    if api.resolved {
        return;
    }
    api.resolved = true;
    macro_rules! load {
        ($field:ident, $sym:literal) => {{
            let p = resolve_sym($sym);
            if !p.is_null() {
                api.$field = Some(std::mem::transmute_copy(&p));
            }
        }};
    }
    load!(iterate_heads, b"weston_compositor_iterate_heads\0");
    load!(head_get_name, b"weston_head_get_name\0");
    load!(head_is_connected, b"weston_head_is_connected\0");
    load!(head_is_enabled, b"weston_head_is_enabled\0");
    load!(head_get_output, b"weston_head_get_output\0");
    load!(output_mode_set_native, b"weston_output_mode_set_native\0");
    load!(output_set_scale, b"weston_output_set_scale\0");
    load!(output_set_transform, b"weston_output_set_transform\0");
    load!(output_move, b"weston_output_move\0");
    load!(output_enable, b"weston_output_enable\0");
    load!(output_disable, b"weston_output_disable\0");
    load!(output_destroy, b"weston_output_destroy\0");
    load!(output_attach_head, b"weston_output_attach_head\0");
    load!(head_detach, b"weston_head_detach\0");
    load!(create_output, b"weston_compositor_create_output\0");
    load!(damage_all, b"weston_compositor_damage_all\0");
    load!(add_heads_changed, b"weston_compositor_add_heads_changed_listener\0");
    load!(plugin_api_get, b"weston_plugin_api_get\0");
}

pub(super) unsafe fn read_cstr_opt(ptr: *const c_char) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        CStr::from_ptr(ptr).to_string_lossy().trim().to_string()
    }
}

pub(super) unsafe fn read_output_modes(output: *mut c_void) -> Vec<(*mut c_void, LiveDisplayMode)> {
    let mut modes = Vec::new();
    if output.is_null() {
        return modes;
    }
    let list_head = (output as usize + OFF_OUTPUT_MODE_LIST) as *const WlList;
    let mut link = (*list_head).next;
    let mut guard = 0usize;
    while !link.is_null() && !ptr::eq(link, list_head) && guard < 256 {
        let mode_ptr = (link as usize - OFF_MODE_LINK) as *mut c_void;
        let base = mode_ptr as *const u8;
        let w = ptr::read_unaligned(base.add(OFF_MODE_WIDTH) as *const i32);
        let h = ptr::read_unaligned(base.add(OFF_MODE_HEIGHT) as *const i32);
        let r = ptr::read_unaligned(base.add(OFF_MODE_REFRESH) as *const u32);
        if w > 0 && h > 0 {
            modes.push((
                mode_ptr,
                LiveDisplayMode {
                    width: w as u32,
                    height: h as u32,
                    refresh_mhz: r,
                },
            ));
        }
        link = (*link).next;
        guard += 1;
    }
    modes
}

pub(super) unsafe fn find_head_by_name(comp: *mut c_void, target_name: &str) -> *mut c_void {
    let st = ctrl_mut();
    let (Some(iter_heads), Some(get_name)) = (st.api.iterate_heads, st.api.head_get_name) else {
        return ptr::null_mut();
    };
    let mut head = iter_heads(comp, ptr::null_mut());
    let mut guard = 0usize;
    while !head.is_null() && guard < 32 {
        if read_cstr_opt(get_name(head)) == target_name {
            return head;
        }
        head = iter_heads(comp, head);
        guard += 1;
    }
    ptr::null_mut()
}

/// Emits `compositor->output_resized_signal` (`compositor + 0x100`) safely using
/// the same safe-next traversal used by `weston_output_set_scale` in `libweston-13.so.0`.
pub(super) unsafe fn emit_output_resized_signal(comp: *mut c_void, output: *mut c_void) {
    if comp.is_null() || output.is_null() {
        return;
    }
    let head = (comp as usize + OFF_COMPOSITOR_OUTPUT_RESIZED_SIGNAL) as *const WlList;
    let mut node = (*head).next;
    let mut guard = 0usize;
    while !node.is_null() && !ptr::eq(node, head) && guard < 64 {
        let next = (*node).next;
        let listener = node as *mut WlListener;
        if let Some(notify) = (*listener).notify {
            notify(listener, output);
        }
        node = next;
        guard += 1;
    }
}
