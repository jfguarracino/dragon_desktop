//! Verified `libweston-13.so.0` / `desktop-shell.so` C-ABI layouts, struct offsets,
//! evdev keycode/modifier constants, and dynamically resolved Weston API table.

use dragon_common::sys::{resolve_next, resolve_sym};
use std::cell::UnsafeCell;
use std::ffi::{c_char, c_int, c_uint, c_void};

#[repr(transparent)]
pub(crate) struct SyncCell<T>(pub(crate) UnsafeCell<T>);
unsafe impl<T> Sync for SyncCell<T> {}

// Verified modifier bitflags from libweston-13 (`notify_modifiers` & `weston_config_get_binding_modifier`).
pub(crate) const MODIFIER_CTRL: u32 = 1;
pub(crate) const MODIFIER_ALT: u32 = 2;
pub(crate) const MODIFIER_SUPER: u32 = 4;
pub(crate) const MODIFIER_SHIFT: u32 = 8;

// Standard evdev keycodes (input-event-codes).
pub(crate) const KEY_ESC: u32 = 1;
pub(crate) const KEY_1: u32 = 2;
pub(crate) const KEY_2: u32 = 3;
pub(crate) const KEY_3: u32 = 4;
pub(crate) const KEY_4: u32 = 5;
pub(crate) const KEY_0: u32 = 11;
pub(crate) const KEY_BACKSPACE: u32 = 14;
pub(crate) const KEY_TAB: u32 = 15;
pub(crate) const KEY_Q: u32 = 16;
pub(crate) const KEY_E: u32 = 18;
pub(crate) const KEY_T: u32 = 20;
pub(crate) const KEY_P: u32 = 25;
pub(crate) const KEY_ENTER: u32 = 28;
pub(crate) const KEY_S: u32 = 31;
pub(crate) const KEY_D: u32 = 32;
pub(crate) const KEY_G: u32 = 34;
pub(crate) const KEY_L: u32 = 38;
pub(crate) const KEY_M: u32 = 50;
pub(crate) const KEY_LEFTALT: u32 = 56;
pub(crate) const KEY_SPACE: u32 = 57;
pub(crate) const KEY_F1: u32 = 59;
pub(crate) const KEY_F2: u32 = 60;
pub(crate) const KEY_F3: u32 = 61;
pub(crate) const KEY_F4: u32 = 62;
pub(crate) const KEY_F5: u32 = 63;
pub(crate) const KEY_F6: u32 = 64;
pub(crate) const KEY_F9: u32 = 67;
pub(crate) const KEY_F10: u32 = 68;
pub(crate) const KEY_KPDOT: u32 = 83;
pub(crate) const KEY_KPENTER: u32 = 96;
pub(crate) const KEY_SYSRQ: u32 = 99;
pub(crate) const KEY_RIGHTALT: u32 = 100;
pub(crate) const KEY_HOME: u32 = 102;
pub(crate) const KEY_UP: u32 = 103;
pub(crate) const KEY_LEFT: u32 = 105;
pub(crate) const KEY_RIGHT: u32 = 106;
pub(crate) const KEY_END: u32 = 107;
pub(crate) const KEY_DOWN: u32 = 108;
pub(crate) const KEY_DELETE: u32 = 111;
pub(crate) const KEY_LEFTMETA: u32 = 125;
pub(crate) const KEY_RIGHTMETA: u32 = 126;
// Standard evdev hardware laptop media, lock, file, screenshot & backlight keycodes (2011-present PCs)
pub(crate) const KEY_MUTE: u32 = 113;
pub(crate) const KEY_VOLUMEDOWN: u32 = 114;
pub(crate) const KEY_VOLUMEUP: u32 = 115;
pub(crate) const KEY_FILE: u32 = 144;
pub(crate) const KEY_COFFEE: u32 = 152;
pub(crate) const KEY_PRINT: u32 = 210;
pub(crate) const KEY_BRIGHTNESSDOWN: u32 = 224;
pub(crate) const KEY_BRIGHTNESSUP: u32 = 225;
pub(crate) const KEY_SWITCHVIDEOMODE: u32 = 227;
pub(crate) const KEY_MICMUTE: u32 = 248;

pub(crate) const NUM_WORKSPACES: usize = 4;
pub(crate) const WS_SLIDE_DURATION_MS: u64 = 240;
pub(crate) const WS_SLIDE_FRAME_MS: c_int = 16;
pub(crate) const LAYER_POS_SNAP_PREVIEW: u32 = 0x6000_0000;
pub(crate) const WL_EVENT_READABLE: u32 = 1;
pub(crate) const WESTON_ACTIVATE_FLAG_CLICKED: u32 = 2;

pub(crate) const ACT_STEP_LEFT: usize = 1;
pub(crate) const ACT_STEP_RIGHT: usize = 2;
pub(crate) const ACT_STEP_UP: usize = 3;
pub(crate) const ACT_STEP_DOWN: usize = 4;
pub(crate) const ACT_ANCHOR_LEFT: usize = 5;
pub(crate) const ACT_ANCHOR_RIGHT: usize = 6;
pub(crate) const ACT_ANCHOR_TOP: usize = 7;
pub(crate) const ACT_ANCHOR_BOTTOM: usize = 8;
pub(crate) const ACT_ANCHOR_TL: usize = 9;
pub(crate) const ACT_ANCHOR_TR: usize = 10;
pub(crate) const ACT_ANCHOR_BL: usize = 11;
pub(crate) const ACT_ANCHOR_BR: usize = 12;
pub(crate) const ACT_FLOAT: usize = 13;
pub(crate) const ACT_TILE_ALL: usize = 14;
pub(crate) const ACT_AUTO_TOGGLE: usize = 15;
pub(crate) const ACT_BRIGHTNESS_DOWN: usize = 16;
pub(crate) const ACT_BRIGHTNESS_UP: usize = 17;
pub(crate) const ACT_VOLUME_MUTE: usize = 18;
pub(crate) const ACT_VOLUME_DOWN: usize = 19;
pub(crate) const ACT_VOLUME_UP: usize = 20;
pub(crate) const ACT_VOLUME_MIC_MUTE: usize = 21;
pub(crate) const ACT_LAUNCH_FILES: usize = 22;
pub(crate) const ACT_LAUNCH_TERMINAL: usize = 23;
pub(crate) const ACT_LOCK_SCREEN: usize = 24;
pub(crate) const ACT_SHOW_DESKTOP: usize = 25;
pub(crate) const ACT_CYCLE_NEXT: usize = 26;
pub(crate) const ACT_CYCLE_PREV: usize = 27;
pub(crate) const ACT_CLOSE_WINDOW: usize = 28;
pub(crate) const ACT_SYSTEM_MONITOR: usize = 29;
pub(crate) const ACT_POWER_MENU: usize = 30;
pub(crate) const ACT_SCREENSHOT: usize = 31;
pub(crate) const ACT_WS_PREV: usize = 32;
pub(crate) const ACT_WS_NEXT: usize = 33;
pub(crate) const ACT_WS_OVERVIEW_TOGGLE: usize = 34;
pub(crate) const ACT_WS_OVERVIEW_CLOSE: usize = 35;
pub(crate) const ACT_WS_1: usize = 36;
pub(crate) const ACT_WS_2: usize = 37;
pub(crate) const ACT_WS_3: usize = 38;
pub(crate) const ACT_WS_4: usize = 39;
pub(crate) const ACT_MOVE_WS_PREV: usize = 40;
pub(crate) const ACT_MOVE_WS_NEXT: usize = 41;
pub(crate) const ACT_TOGGLE_MAXIMIZE: usize = 42;
pub(crate) const ACT_TOGGLE_START_MENU: usize = 43;
pub(crate) const ACT_MINIMIZE_WINDOW: usize = 44;
pub(crate) const ACT_CYCLE_IMMEDIATE_NEXT: usize = 45;
pub(crate) const ACT_CYCLE_IMMEDIATE_PREV: usize = 46;
pub(crate) const ACT_TOGGLE_SPOTLIGHT: usize = 47;
pub(crate) const ACT_DISPLAY_SETTINGS: usize = 48;

pub(crate) type KeyBindingHandler =
    unsafe extern "C" fn(*mut c_void, *const c_void, u32, *mut c_void);
pub(crate) type ModifierBindingHandler = unsafe extern "C" fn(*mut c_void, u32, *mut c_void);

// Binary-verified x86_64 struct byte offsets inside `libweston-13.so.0`,
// `libweston-13/drm-backend.so`, and `desktop-shell.so` (Debian 13 Weston 13.0).
pub(crate) const OFF_COMPOSITOR_DISPLAY: usize = 0x18;
pub(crate) const OFF_COMPOSITOR_OUTPUT_RESIZED_SIGNAL: usize = 0x100; // struct wl_signal (wl_list at +0x100)
pub(crate) const OFF_COMPOSITOR_OUTPUT_LIST: usize = 0x1d8;
pub(crate) const OFF_COMPOSITOR_SEAT_LIST: usize = 0x1f8;
pub(crate) const OFF_COMPOSITOR_RENDERER: usize = 0x2e0;
pub(crate) const OFF_RENDERER_TYPE: usize = 0x50;
pub(crate) const WESTON_RENDERER_PIXMAN: u32 = 2;

pub(crate) const OFF_OUTPUT_NAME: usize = 0x08;
pub(crate) const OFF_OUTPUT_RENDERER_STATE: usize = 0x28;
pub(crate) const OFF_OUTPUT_LINK: usize = 0x50;
pub(crate) const OFF_OUTPUT_POS_X: usize = 0x110; // f64 (weston_coord_global.c.x)
pub(crate) const OFF_OUTPUT_POS_Y: usize = 0x118; // f64 (weston_coord_global.c.y)
pub(crate) const OFF_OUTPUT_WIDTH: usize = 0x120; // i32 (logical width)
pub(crate) const OFF_OUTPUT_HEIGHT: usize = 0x124; // i32 (logical height)
pub(crate) const OFF_OUTPUT_TRANSFORM: usize = 0x1d8; // u32 (wl_output_transform)
pub(crate) const OFF_OUTPUT_CURRENT_SCALE: usize = 0x1e0; // i32
pub(crate) const OFF_OUTPUT_CURRENT_MODE: usize = 0x1f0; // *mut WestonMode
pub(crate) const OFF_OUTPUT_MODE_LIST: usize = 0x200; // wl_list of WestonMode (link at +0x18)
pub(crate) const OFF_OUTPUT_GAMMA_SIZE: usize = 0x2c0;
pub(crate) const OFF_OUTPUT_SET_GAMMA: usize = 0x2c8;
pub(crate) const OFF_OUTPUT_ENABLED: usize = 0x2d0; // u8 (bool)
pub(crate) const OFF_OUTPUT_SCALE: usize = 0x2d4; // i32

pub(crate) const OFF_MODE_WIDTH: usize = 0x08; // i32
pub(crate) const OFF_MODE_HEIGHT: usize = 0x0c; // i32
pub(crate) const OFF_MODE_REFRESH: usize = 0x10; // u32 (millihertz)
pub(crate) const OFF_MODE_LINK: usize = 0x18; // wl_list

pub(crate) const OFF_HEAD_MAKE: usize = 0x80; // *const c_char
pub(crate) const OFF_HEAD_MODEL: usize = 0x88; // *const c_char

pub(crate) const OFF_PIXMAN_OUT_SHADOW: usize = 0x00;
pub(crate) const OFF_PIXMAN_OUT_HWBUF: usize = 0x10;

pub(crate) const OFF_SEAT_LINK: usize = 0x70;
pub(crate) const OFF_SEAT_MODIFIER_STATE: usize = 0x80;
pub(crate) const OFF_KBD_SEAT: usize = 0x0;
pub(crate) const OFF_KBD_FOCUS: usize = 0x28;
pub(crate) const OFF_PTR_POS_X: usize = 0x108;
pub(crate) const OFF_PTR_POS_Y: usize = 0x110;
pub(crate) const OFF_PTR_BUTTON_COUNT: usize = 0x120;
pub(crate) const OFF_SURF_OUTPUT: usize = 0xb0;
pub(crate) const OFF_SHSURF_VIEW: usize = 0x18;
pub(crate) const OFF_VIEW_LAYER_PTR: usize = 0x78;
pub(crate) const OFF_VIEW_POS_X: usize = 0xb0;
pub(crate) const OFF_VIEW_POS_Y: usize = 0xb8;
pub(crate) const OFF_VIEW_PARENT: usize = 0xd0;
pub(crate) const OFF_MOVE_GRAB_DX: usize = 0x30;
pub(crate) const OFF_LAYER_VIEW_LIST: usize = 0x30;

#[repr(C)]
pub(crate) struct WlList {
    pub(crate) prev: *mut WlList,
    pub(crate) next: *mut WlList,
}

#[repr(C)]
pub(crate) struct WlListener {
    pub(crate) link: WlList,
    pub(crate) notify: Option<unsafe extern "C" fn(*mut WlListener, *mut c_void)>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WestonSize {
    pub width: i32,
    pub height: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WestonGeometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WestonCoordGlobal {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WestonCoordSurface {
    pub x: f64,
    pub y: f64,
    pub extra: u64,
}

#[repr(C)]
pub struct WestonCurtainParams {
    pub get_label: Option<unsafe extern "C" fn(*mut c_void, *mut c_char, usize) -> c_int>,
    pub surface_committed: Option<unsafe extern "C" fn(*mut c_void, WestonCoordSurface)>,
    pub surface_private: *mut c_void,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
    pub x: f64,
    pub y: f64,
    pub width: i32,
    pub height: i32,
    pub capture_input: u8,
    pub _pad: [u8; 7],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct WestonDesktopApi {
    pub struct_size: usize,
    pub ping_timeout: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub pong: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub surface_added: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub surface_removed: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub committed: Option<unsafe extern "C" fn(*mut c_void, WestonCoordSurface, *mut c_void)>,
    pub show_window_menu:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, i32, i32, *mut c_void)>,
    pub set_parent: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void)>,
    pub move_cb: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void)>,
    pub resize: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32, *mut c_void)>,
    pub fullscreen_requested:
        Option<unsafe extern "C" fn(*mut c_void, u8, *mut c_void, *mut c_void)>,
    pub maximized_requested: Option<unsafe extern "C" fn(*mut c_void, u8, *mut c_void)>,
    pub minimized_requested: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub set_xwayland_position: Option<unsafe extern "C" fn(*mut c_void, i32, i32, *mut c_void)>,
    pub get_position: Option<unsafe extern "C" fn(*mut c_void, *mut i32, *mut i32, *mut c_void)>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WestonPointerGrabInterface {
    pub focus: Option<unsafe extern "C" fn(*mut WestonPointerGrab)>,
    pub motion: Option<unsafe extern "C" fn(*mut WestonPointerGrab, *const c_void, *const c_void)>,
    pub button: Option<unsafe extern "C" fn(*mut WestonPointerGrab, *const c_void, c_uint, c_uint)>,
    pub axis: Option<unsafe extern "C" fn(*mut WestonPointerGrab, *const c_void, *const c_void)>,
    pub axis_source: Option<unsafe extern "C" fn(*mut WestonPointerGrab, c_uint)>,
    pub frame: Option<unsafe extern "C" fn(*mut WestonPointerGrab)>,
    pub cancel: Option<unsafe extern "C" fn(*mut WestonPointerGrab)>,
}

#[repr(C)]
pub struct WestonPointerGrab {
    pub interface: *const WestonPointerGrabInterface,
    pub pointer: *mut c_void,
    pub shsurf: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WestonKeyboardGrabInterface {
    pub key: Option<unsafe extern "C" fn(*mut WestonKeyboardGrab, *const c_void, u32, u32)>,
    pub modifiers: Option<unsafe extern "C" fn(*mut WestonKeyboardGrab, u32, u32, u32, u32, u32)>,
    pub cancel: Option<unsafe extern "C" fn(*mut WestonKeyboardGrab)>,
}

#[repr(C)]
pub struct WestonKeyboardGrab {
    pub interface: *const WestonKeyboardGrabInterface,
    pub keyboard: *mut c_void,
}

#[derive(Default)]
pub(crate) struct WestonApi {
    pub(crate) desktop_create: Option<
        unsafe extern "C" fn(*mut c_void, *const WestonDesktopApi, *mut c_void) -> *mut c_void,
    >,
    pub(crate) pointer_start_grab: Option<unsafe extern "C" fn(*mut c_void, *mut WestonPointerGrab)>,
    pub(crate) add_key_binding: Option<
        unsafe extern "C" fn(*mut c_void, u32, u32, KeyBindingHandler, *mut c_void) -> *mut c_void,
    >,
    pub(crate) add_modifier_binding: Option<
        unsafe extern "C" fn(*mut c_void, u32, ModifierBindingHandler, *mut c_void) -> *mut c_void,
    >,
    pub(crate) damage_all: Option<unsafe extern "C" fn(*mut c_void)>,
    pub(crate) dsurf_get_user_data: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub(crate) dsurf_get_surface: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub(crate) dsurf_get_parent: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub(crate) dsurf_get_title: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub(crate) dsurf_get_app_id: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub(crate) dsurf_get_geometry: Option<unsafe extern "C" fn(*mut c_void) -> WestonGeometry>,
    pub(crate) dsurf_get_min_size: Option<unsafe extern "C" fn(*mut c_void) -> WestonSize>,
    pub(crate) dsurf_get_maximized: Option<unsafe extern "C" fn(*mut c_void) -> u8>,
    pub(crate) dsurf_set_maximized: Option<unsafe extern "C" fn(*mut c_void, u8)>,
    pub(crate) dsurf_get_fullscreen: Option<unsafe extern "C" fn(*mut c_void) -> u8>,
    pub(crate) dsurf_set_fullscreen: Option<unsafe extern "C" fn(*mut c_void, u8)>,
    pub(crate) dsurf_get_resizing: Option<unsafe extern "C" fn(*mut c_void) -> u8>,
    pub(crate) dsurf_set_size: Option<unsafe extern "C" fn(*mut c_void, i32, i32)>,
    pub(crate) dsurf_set_activated: Option<unsafe extern "C" fn(*mut c_void, u8)>,
    pub(crate) dsurf_close: Option<unsafe extern "C" fn(*mut c_void)>,
    pub(crate) surf_is_mapped: Option<unsafe extern "C" fn(*mut c_void) -> u8>,
    pub(crate) surf_has_content: Option<unsafe extern "C" fn(*mut c_void) -> u8>,
    pub(crate) surf_get_main: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub(crate) surf_is_desktop: Option<unsafe extern "C" fn(*mut c_void) -> u8>,
    pub(crate) surf_get_dsurf: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub(crate) view_set_pos: Option<unsafe extern "C" fn(*mut c_void, f64, f64)>,
    pub(crate) view_geometry_dirty: Option<unsafe extern "C" fn(*mut c_void)>,
    pub(crate) view_update_transform: Option<unsafe extern "C" fn(*mut c_void)>,
    pub(crate) view_move_to_layer: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub(crate) view_set_alpha: Option<unsafe extern "C" fn(*mut c_void, f32)>,
    pub(crate) view_activate_input: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, u32)>,
    pub(crate) layer_init: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub(crate) layer_set_position: Option<unsafe extern "C" fn(*mut c_void, u32)>,
    pub(crate) curtain_create:
        Option<unsafe extern "C" fn(*mut c_void, *const WestonCurtainParams) -> *mut c_void>,
    pub(crate) curtain_destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    pub(crate) get_default_output: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub(crate) get_focused_output: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub(crate) seat_get_keyboard: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub(crate) seat_set_kbd_focus: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub(crate) kbd_start_grab: Option<unsafe extern "C" fn(*mut c_void, *mut WestonKeyboardGrab)>,
    pub(crate) kbd_end_grab: Option<unsafe extern "C" fn(*mut c_void)>,
    pub(crate) kbd_set_focus: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub(crate) wl_display_get_loop: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
    pub(crate) wl_loop_add_fd: Option<
        unsafe extern "C" fn(
            *mut c_void,
            c_int,
            u32,
            unsafe extern "C" fn(c_int, u32, *mut c_void) -> c_int,
            *mut c_void,
        ) -> *mut c_void,
    >,
    pub(crate) wl_loop_add_idle: Option<
        unsafe extern "C" fn(*mut c_void, unsafe extern "C" fn(*mut c_void), *mut c_void) -> *mut c_void,
    >,
    pub(crate) wl_loop_add_timer: Option<
        unsafe extern "C" fn(
            *mut c_void,
            unsafe extern "C" fn(*mut c_void) -> c_int,
            *mut c_void,
        ) -> *mut c_void,
    >,
    pub(crate) wl_timer_update: Option<unsafe extern "C" fn(*mut c_void, c_int) -> c_int>,
    pub(crate) wl_source_remove: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub(crate) weston_log: Option<unsafe extern "C" fn(*const c_char, ...) -> c_int>,
}

impl WestonApi {
    pub(crate) unsafe fn resolve_all(&mut self) {
        macro_rules! res_next {
            ($field:ident, $sym:literal) => {
                if self.$field.is_none() {
                    let p = resolve_next($sym);
                    if !p.is_null() {
                        self.$field = Some(std::mem::transmute_copy(&p));
                    }
                }
            };
        }
        macro_rules! res_sym {
            ($field:ident, $sym:literal) => {
                if self.$field.is_none() {
                    let p = resolve_sym($sym);
                    if !p.is_null() {
                        self.$field = Some(std::mem::transmute_copy(&p));
                    }
                }
            };
        }
        res_next!(desktop_create, b"weston_desktop_create\0");
        res_next!(pointer_start_grab, b"weston_pointer_start_grab\0");
        res_next!(add_key_binding, b"weston_compositor_add_key_binding\0");
        res_sym!(add_modifier_binding, b"weston_compositor_add_modifier_binding\0");
        res_sym!(damage_all, b"weston_compositor_damage_all\0");
        res_sym!(dsurf_get_user_data, b"weston_desktop_surface_get_user_data\0");
        res_sym!(dsurf_get_surface, b"weston_desktop_surface_get_surface\0");
        res_sym!(dsurf_get_parent, b"weston_desktop_surface_get_parent\0");
        res_sym!(dsurf_get_title, b"weston_desktop_surface_get_title\0");
        res_sym!(dsurf_get_app_id, b"weston_desktop_surface_get_app_id\0");
        res_sym!(dsurf_get_geometry, b"weston_desktop_surface_get_geometry\0");
        res_sym!(dsurf_get_min_size, b"weston_desktop_surface_get_min_size\0");
        res_sym!(dsurf_get_maximized, b"weston_desktop_surface_get_maximized\0");
        res_sym!(dsurf_set_maximized, b"weston_desktop_surface_set_maximized\0");
        res_sym!(dsurf_get_fullscreen, b"weston_desktop_surface_get_fullscreen\0");
        res_sym!(dsurf_set_fullscreen, b"weston_desktop_surface_set_fullscreen\0");
        res_sym!(dsurf_get_resizing, b"weston_desktop_surface_get_resizing\0");
        res_sym!(dsurf_set_size, b"weston_desktop_surface_set_size\0");
        res_sym!(dsurf_set_activated, b"weston_desktop_surface_set_activated\0");
        res_sym!(dsurf_close, b"weston_desktop_surface_close\0");
        res_sym!(surf_is_mapped, b"weston_surface_is_mapped\0");
        res_sym!(surf_has_content, b"weston_surface_has_content\0");
        res_sym!(surf_get_main, b"weston_surface_get_main_surface\0");
        res_sym!(surf_is_desktop, b"weston_surface_is_desktop_surface\0");
        res_sym!(surf_get_dsurf, b"weston_surface_get_desktop_surface\0");
        res_next!(view_set_pos, b"weston_view_set_position\0");
        res_sym!(view_geometry_dirty, b"weston_view_geometry_dirty\0");
        res_sym!(view_update_transform, b"weston_view_update_transform\0");
        res_sym!(view_move_to_layer, b"weston_view_move_to_layer\0");
        res_sym!(view_set_alpha, b"weston_view_set_alpha\0");
        res_sym!(view_activate_input, b"weston_view_activate_input\0");
        res_sym!(layer_init, b"weston_layer_init\0");
        res_sym!(layer_set_position, b"weston_layer_set_position\0");
        res_sym!(curtain_create, b"weston_shell_utils_curtain_create\0");
        res_sym!(curtain_destroy, b"weston_shell_utils_curtain_destroy\0");
        res_sym!(get_default_output, b"weston_shell_utils_get_default_output\0");
        res_sym!(get_focused_output, b"weston_shell_utils_get_focused_output\0");
        res_sym!(seat_get_keyboard, b"weston_seat_get_keyboard\0");
        res_sym!(seat_set_kbd_focus, b"weston_seat_set_keyboard_focus\0");
        res_sym!(kbd_start_grab, b"weston_keyboard_start_grab\0");
        res_sym!(kbd_end_grab, b"weston_keyboard_end_grab\0");
        res_sym!(kbd_set_focus, b"weston_keyboard_set_focus\0");
        res_sym!(wl_display_get_loop, b"wl_display_get_event_loop\0");
        res_sym!(wl_loop_add_fd, b"wl_event_loop_add_fd\0");
        res_sym!(wl_loop_add_idle, b"wl_event_loop_add_idle\0");
        res_sym!(wl_loop_add_timer, b"wl_event_loop_add_timer\0");
        res_sym!(wl_timer_update, b"wl_event_source_timer_update\0");
        res_sym!(wl_source_remove, b"wl_event_source_remove\0");
        res_sym!(weston_log, b"weston_log\0");
    }
}
