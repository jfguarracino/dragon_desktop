//! Minimal static XDG-shell ABI interfaces + `libxkbcommon` keyboard decoding
//! for the Wayland Rollout Menu search box (`besos-desktop-icons-hook`).

use dragon_common::sys::{dlopen, dlsym, mmap, munmap, MAP_FAILED, MAP_SHARED, PROT_READ, RTLD_LAZY};
use std::ffi::{c_char, c_int, c_void, CString};

#[repr(C)]
pub struct WlMessage {
    pub name: *const c_char,
    pub signature: *const c_char,
    pub types: *const SyncIfacePtr,
}

#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct SyncIfacePtr(pub *const WlInterface);
unsafe impl Sync for SyncIfacePtr {}

#[repr(C)]
pub struct WlInterface {
    pub name: *const c_char,
    pub version: c_int,
    pub method_count: c_int,
    pub methods: *const WlMessage,
    pub event_count: c_int,
    pub events: *const WlMessage,
}

unsafe impl Sync for WlMessage {}
unsafe impl Sync for WlInterface {}

static NULL_TYPES_0: [SyncIfacePtr; 0] = [];
static NULL_TYPES_1: [SyncIfacePtr; 1] = [SyncIfacePtr(std::ptr::null())];
static NULL_TYPES_4: [SyncIfacePtr; 4] = [
    SyncIfacePtr(std::ptr::null()),
    SyncIfacePtr(std::ptr::null()),
    SyncIfacePtr(std::ptr::null()),
    SyncIfacePtr(std::ptr::null()),
];

static WM_BASE_GET_XDG_SURFACE_TYPES: [SyncIfacePtr; 2] = [
    SyncIfacePtr(&XDG_SURFACE_INTERFACE as *const WlInterface),
    SyncIfacePtr(std::ptr::null()),
];

static XDG_SURFACE_GET_TOPLEVEL_TYPES: [SyncIfacePtr; 1] =
    [SyncIfacePtr(&XDG_TOPLEVEL_INTERFACE as *const WlInterface)];

const fn wl_msg(
    name: &'static std::ffi::CStr,
    signature: &'static std::ffi::CStr,
    types: *const SyncIfacePtr,
) -> WlMessage {
    WlMessage {
        name: name.as_ptr(),
        signature: signature.as_ptr(),
        types,
    }
}

static WM_BASE_METHODS: [WlMessage; 4] = [
    wl_msg(c"destroy", c"", NULL_TYPES_0.as_ptr()),
    wl_msg(c"create_positioner", c"n", NULL_TYPES_1.as_ptr()),
    wl_msg(c"get_xdg_surface", c"no", WM_BASE_GET_XDG_SURFACE_TYPES.as_ptr()),
    wl_msg(c"pong", c"u", NULL_TYPES_1.as_ptr()),
];

static WM_BASE_EVENTS: [WlMessage; 1] = [wl_msg(c"ping", c"u", NULL_TYPES_1.as_ptr())];

pub static XDG_WM_BASE_INTERFACE: WlInterface = WlInterface {
    name: c"xdg_wm_base".as_ptr(),
    version: 1,
    method_count: 4,
    methods: WM_BASE_METHODS.as_ptr(),
    event_count: 1,
    events: WM_BASE_EVENTS.as_ptr(),
};

static XDG_SURFACE_METHODS: [WlMessage; 5] = [
    wl_msg(c"destroy", c"", NULL_TYPES_0.as_ptr()),
    wl_msg(c"get_toplevel", c"n", XDG_SURFACE_GET_TOPLEVEL_TYPES.as_ptr()),
    wl_msg(c"get_popup", c"n?oo", NULL_TYPES_4.as_ptr()),
    wl_msg(c"set_window_geometry", c"iiii", NULL_TYPES_4.as_ptr()),
    wl_msg(c"ack_configure", c"u", NULL_TYPES_1.as_ptr()),
];

static XDG_SURFACE_EVENTS: [WlMessage; 1] = [wl_msg(c"configure", c"u", NULL_TYPES_1.as_ptr())];

pub static XDG_SURFACE_INTERFACE: WlInterface = WlInterface {
    name: c"xdg_surface".as_ptr(),
    version: 1,
    method_count: 5,
    methods: XDG_SURFACE_METHODS.as_ptr(),
    event_count: 1,
    events: XDG_SURFACE_EVENTS.as_ptr(),
};

static XDG_TOPLEVEL_METHODS: [WlMessage; 14] = [
    wl_msg(c"destroy", c"", NULL_TYPES_0.as_ptr()),
    wl_msg(c"set_parent", c"?o", NULL_TYPES_1.as_ptr()),
    wl_msg(c"set_title", c"s", NULL_TYPES_1.as_ptr()),
    wl_msg(c"set_app_id", c"s", NULL_TYPES_1.as_ptr()),
    wl_msg(c"show_window_menu", c"ouii", NULL_TYPES_4.as_ptr()),
    wl_msg(c"move", c"ou", NULL_TYPES_4.as_ptr()),
    wl_msg(c"resize", c"ouu", NULL_TYPES_4.as_ptr()),
    wl_msg(c"set_max_size", c"ii", NULL_TYPES_4.as_ptr()),
    wl_msg(c"set_min_size", c"ii", NULL_TYPES_4.as_ptr()),
    wl_msg(c"set_maximized", c"", NULL_TYPES_0.as_ptr()),
    wl_msg(c"unset_maximized", c"", NULL_TYPES_0.as_ptr()),
    wl_msg(c"set_fullscreen", c"?o", NULL_TYPES_1.as_ptr()),
    wl_msg(c"unset_fullscreen", c"", NULL_TYPES_0.as_ptr()),
    wl_msg(c"set_minimized", c"", NULL_TYPES_0.as_ptr()),
];

static XDG_TOPLEVEL_EVENTS: [WlMessage; 2] = [
    wl_msg(c"configure", c"iia", NULL_TYPES_4.as_ptr()),
    wl_msg(c"close", c"", NULL_TYPES_0.as_ptr()),
];

pub static XDG_TOPLEVEL_INTERFACE: WlInterface = WlInterface {
    name: c"xdg_toplevel".as_ptr(),
    version: 1,
    method_count: 14,
    methods: XDG_TOPLEVEL_METHODS.as_ptr(),
    event_count: 2,
    events: XDG_TOPLEVEL_EVENTS.as_ptr(),
};

/// Action produced from a decoded Wayland keyboard press inside the Rollout Menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKeyAction {
    CloseMenu,
    Backspace,
    Delete,
    ClearSearch,
    Confirm,
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    TabSwitch,
    PageUp,
    PageDown,
    Home,
    End,
    InputChar(char),
    Ignore,
}

type XkbContextNewFn = unsafe extern "C" fn(u32) -> *mut c_void;
type XkbKeymapNewFromStringFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, u32, u32) -> *mut c_void;
type XkbStateNewFn = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type XkbUnrefFn = unsafe extern "C" fn(*mut c_void);
type XkbStateUpdateMaskFn =
    unsafe extern "C" fn(*mut c_void, u32, u32, u32, u32, u32, u32) -> u32;
type XkbStateKeyGetOneSymFn = unsafe extern "C" fn(*mut c_void, u32) -> u32;
type XkbStateKeyGetUtf8Fn =
    unsafe extern "C" fn(*mut c_void, u32, *mut c_char, usize) -> c_int;

pub struct XkbDecoder {
    resolved: bool,
    ctx_new: Option<XkbContextNewFn>,
    keymap_from_str: Option<XkbKeymapNewFromStringFn>,
    state_new: Option<XkbStateNewFn>,
    keymap_unref: Option<XkbUnrefFn>,
    state_unref: Option<XkbUnrefFn>,
    state_update_mask: Option<XkbStateUpdateMaskFn>,
    state_get_sym: Option<XkbStateKeyGetOneSymFn>,
    state_get_utf8: Option<XkbStateKeyGetUtf8Fn>,
    ctx: *mut c_void,
    keymap: *mut c_void,
    state: *mut c_void,
    shift_down: bool,
    ctrl_down: bool,
}

impl XkbDecoder {
    pub const fn new() -> Self {
        Self {
            resolved: false,
            ctx_new: None,
            keymap_from_str: None,
            state_new: None,
            keymap_unref: None,
            state_unref: None,
            state_update_mask: None,
            state_get_sym: None,
            state_get_utf8: None,
            ctx: std::ptr::null_mut(),
            keymap: std::ptr::null_mut(),
            state: std::ptr::null_mut(),
            shift_down: false,
            ctrl_down: false,
        }
    }

    unsafe fn ensure_loaded(&mut self) {
        if self.resolved {
            return;
        }
        self.resolved = true;
        let handle = dlopen(c"libxkbcommon.so.0".as_ptr(), RTLD_LAZY);
        if handle.is_null() {
            return;
        }
        macro_rules! load {
            ($name:literal, $t:ty) => {{
                let p = dlsym(handle, $name.as_ptr() as *const c_char);
                if p.is_null() {
                    None
                } else {
                    Some(*(&p as *const *mut c_void as *const $t))
                }
            }};
        }
        self.ctx_new = load!(b"xkb_context_new\0", XkbContextNewFn);
        self.keymap_from_str = load!(b"xkb_keymap_new_from_string\0", XkbKeymapNewFromStringFn);
        self.state_new = load!(b"xkb_state_new\0", XkbStateNewFn);
        self.keymap_unref = load!(b"xkb_keymap_unref\0", XkbUnrefFn);
        self.state_unref = load!(b"xkb_state_unref\0", XkbUnrefFn);
        self.state_update_mask = load!(b"xkb_state_update_mask\0", XkbStateUpdateMaskFn);
        self.state_get_sym = load!(b"xkb_state_key_get_one_sym\0", XkbStateKeyGetOneSymFn);
        self.state_get_utf8 = load!(b"xkb_state_key_get_utf8\0", XkbStateKeyGetUtf8Fn);

        if let Some(cn) = self.ctx_new {
            self.ctx = cn(0);
        }
    }

    /// Maps a Wayland `wl_keyboard::keymap` file descriptor via `mmap` and loads the XKB keymap.
    ///
    /// # Safety
    /// `fd` must be a valid readable file descriptor of at least `size` bytes.
    pub unsafe fn load_keymap_fd(&mut self, format: u32, fd: c_int, size: u32) {
        if format != 1 || fd < 0 || size == 0 || size > 4 * 1024 * 1024 {
            return;
        }
        self.ensure_loaded();
        if self.ctx.is_null() {
            return;
        }
        let map_ptr = mmap(
            std::ptr::null_mut(),
            size as usize,
            PROT_READ,
            MAP_SHARED,
            fd,
            0,
        );
        if map_ptr == MAP_FAILED || map_ptr.is_null() {
            return;
        }
        let slice = std::slice::from_raw_parts(map_ptr as *const u8, size as usize);
        let nul_pos = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        if let Ok(c_str) = CString::new(&slice[..nul_pos]) {
            if let (Some(k_new), Some(s_new)) = (self.keymap_from_str, self.state_new) {
                let km = k_new(self.ctx, c_str.as_ptr(), 1, 0);
                if !km.is_null() {
                    let st = s_new(km);
                    if !st.is_null() {
                        if !self.state.is_null() {
                            if let Some(su) = self.state_unref {
                                su(self.state);
                            }
                        }
                        if !self.keymap.is_null() {
                            if let Some(ku) = self.keymap_unref {
                                ku(self.keymap);
                            }
                        }
                        self.keymap = km;
                        self.state = st;
                    } else if let Some(ku) = self.keymap_unref {
                        ku(km);
                    }
                }
            }
        }
        munmap(map_ptr, size as usize);
    }

    /// Updates XKB modifier state from Wayland `wl_keyboard::modifiers` events.
    ///
    /// # Safety
    /// Caller must invoke on the single compositor UI thread owning this `XkbDecoder`.
    pub unsafe fn update_modifiers(
        &mut self,
        depressed: u32,
        latched: u32,
        locked: u32,
        group: u32,
    ) {
        self.shift_down = (depressed & 1) != 0;
        self.ctrl_down = (depressed & 4) != 0;
        if !self.state.is_null() {
            if let Some(upd) = self.state_update_mask {
                upd(self.state, depressed, latched, locked, 0, 0, group);
            }
        }
    }

    /// Translates an evdev keycode into a semantic rollout-menu action.
    ///
    /// # Safety
    /// Caller must invoke on the single compositor UI thread owning this `XkbDecoder`.
    pub unsafe fn decode_key(&mut self, evdev_key: u32, pressed: bool) -> MenuKeyAction {
        if evdev_key == 42 || evdev_key == 54 {
            self.shift_down = pressed;
            return MenuKeyAction::Ignore;
        }
        if evdev_key == 29 || evdev_key == 97 {
            self.ctrl_down = pressed;
            return MenuKeyAction::Ignore;
        }
        if !pressed {
            return MenuKeyAction::Ignore;
        }

        if !self.state.is_null() {
            if let (Some(get_sym), Some(get_utf8)) = (self.state_get_sym, self.state_get_utf8) {
                let xkb_code = evdev_key + 8;
                let sym = get_sym(self.state, xkb_code);
                match sym {
                    0xff1b => return MenuKeyAction::CloseMenu,
                    0xff08 => {
                        return if self.ctrl_down {
                            MenuKeyAction::ClearSearch
                        } else {
                            MenuKeyAction::Backspace
                        };
                    }
                    0xffff | 0xff9f => return MenuKeyAction::Delete,
                    0xff0d | 0xff8d => return MenuKeyAction::Confirm,
                    0xff09 | 0xfe20 => return MenuKeyAction::TabSwitch,
                    0xff50 | 0xff95 => return MenuKeyAction::Home,
                    0xff51 | 0xff96 => return MenuKeyAction::MoveLeft,
                    0xff52 | 0xff97 => return MenuKeyAction::MoveUp,
                    0xff53 | 0xff98 => return MenuKeyAction::MoveRight,
                    0xff54 | 0xff99 => return MenuKeyAction::MoveDown,
                    0xff55 | 0xff9a => return MenuKeyAction::PageUp,
                    0xff56 | 0xff9b => return MenuKeyAction::PageDown,
                    0xff57 | 0xff9c => return MenuKeyAction::End,
                    _ => {}
                }
                if !self.ctrl_down {
                    let mut buf = [0i8; 32];
                    let n = get_utf8(self.state, xkb_code, buf.as_mut_ptr(), buf.len());
                    if n > 0 {
                        let bytes = std::slice::from_raw_parts(buf.as_ptr() as *const u8, n as usize);
                        if let Ok(s) = std::str::from_utf8(bytes) {
                            if let Some(ch) = s.chars().next() {
                                if !ch.is_control() {
                                    return MenuKeyAction::InputChar(ch);
                                }
                            }
                        }
                    }
                } else if sym == b'l' as u32 || sym == b'u' as u32 {
                    return MenuKeyAction::ClearSearch;
                }
                return MenuKeyAction::Ignore;
            }
        }

        evdev_key_fallback(evdev_key, self.shift_down)
    }
}

impl Default for XkbDecoder {
    fn default() -> Self {
        Self::new()
    }
}

/// Pure-Rust evdev US-QWERTY fallback decoder used before/without `libxkbcommon`.
pub fn evdev_key_fallback(key: u32, shift: bool) -> MenuKeyAction {
    match key {
        1 => MenuKeyAction::CloseMenu,
        14 => MenuKeyAction::Backspace,
        15 => MenuKeyAction::TabSwitch,
        28 | 96 => MenuKeyAction::Confirm,
        102 => MenuKeyAction::Home,
        103 => MenuKeyAction::MoveUp,
        104 => MenuKeyAction::PageUp,
        105 => MenuKeyAction::MoveLeft,
        106 => MenuKeyAction::MoveRight,
        107 => MenuKeyAction::End,
        108 => MenuKeyAction::MoveDown,
        109 => MenuKeyAction::PageDown,
        111 => MenuKeyAction::Delete,
        57 => MenuKeyAction::InputChar(' '),
        12 => MenuKeyAction::InputChar(if shift { '_' } else { '-' }),
        52 => MenuKeyAction::InputChar(if shift { '>' } else { '.' }),
        53 => MenuKeyAction::InputChar(if shift { '?' } else { '/' }),
        2..=11 => {
            let digits = if shift {
                ['!', '@', '#', '$', '%', '^', '&', '*', '(', ')']
            } else {
                ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0']
            };
            MenuKeyAction::InputChar(digits[(key - 2) as usize])
        }
        16..=25 => {
            let row = ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'];
            let ch = row[(key - 16) as usize];
            MenuKeyAction::InputChar(if shift { ch.to_ascii_uppercase() } else { ch })
        }
        30..=38 => {
            let row = ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l'];
            let ch = row[(key - 30) as usize];
            MenuKeyAction::InputChar(if shift { ch.to_ascii_uppercase() } else { ch })
        }
        44..=50 => {
            let row = ['z', 'x', 'c', 'v', 'b', 'n', 'm'];
            let ch = row[(key - 44) as usize];
            MenuKeyAction::InputChar(if shift { ch.to_ascii_uppercase() } else { ch })
        }
        _ => MenuKeyAction::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_evdev_key_fallback_decodes_delete_and_nav() {
        assert_eq!(evdev_key_fallback(111, false), MenuKeyAction::Delete);
        assert_eq!(evdev_key_fallback(14, false), MenuKeyAction::Backspace);
        assert_eq!(evdev_key_fallback(28, false), MenuKeyAction::Confirm);
        assert_eq!(evdev_key_fallback(1, false), MenuKeyAction::CloseMenu);
    }
}
