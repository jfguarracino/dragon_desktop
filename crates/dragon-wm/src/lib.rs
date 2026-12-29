//! Pure-Rust Weston Compositor Window Manager & Universal Keyboard Shortcut Hook
//! (`libbesos-wm.so`, loaded via `LD_PRELOAD` for `/usr/bin/weston`).
//!
//! Features:
//! - Drag-to-anchor mouse snapping on all 4 screen/work-area sides, all 4 corners,
//!   and top-edge maximize, with a real-time translucent BesOS teal preview curtain.
//! - Automatic floating-size restoration when dragging an anchored/tiled window away.
//! - Complete BesOS keyboard shortcuts across every x86_64 PC/laptop (`Super`, `Super+Arrows`,
//!   `Alt+Tab`, `Ctrl+Alt+Arrows/1..4`, media & hardware/compositor brightness keys).
//! - Suppresses conflicting duplicate bindings in Weston's `desktop-shell.so` (`Super+Arrows`,
//!   `Super+Tab`, `Super+M`, `Brightness`) so BesOS shortcuts work deterministically.
//! - Non-blocking Unix DGRAM IPC on `$XDG_RUNTIME_DIR/besos-wm.sock` for `bes-tile` / GUI.

#![allow(non_camel_case_types)]

mod abi;
mod abi_guard;
mod commands;
mod desktop_hooks;
mod display_control;
mod drag;
mod keybindings;
mod redshift_filter;
mod state;
mod switcher;
mod tiling;
mod transform_guard;
mod views;
mod windows;
mod workspaces;

#[cfg(test)]
mod tests;

pub use abi::{
    WestonCoordGlobal, WestonCoordSurface, WestonCurtainParams, WestonDesktopApi, WestonGeometry,
    WestonKeyboardGrab, WestonKeyboardGrabInterface, WestonPointerGrab, WestonPointerGrabInterface,
    WestonSize,
};
pub use abi_guard::{
    evaluate_weston_abi, is_abi_override_enabled, parse_libweston_major_from_maps, WestonAbiStatus,
    ENV_ALLOW_UNVERIFIED_ABI, VERIFIED_ARCH, VERIFIED_LIBWESTON_MAJOR,
};
pub use commands::{adjust_backlight_in_dir, volume_shell_command};
pub use drag::{classify_move_grab, should_inspect_grab_shsurf, MoveGrabDecision};
pub use transform_guard::coords_are_finite;
pub use keybindings::is_besos_overridden_binding;
pub use switcher::{cycle_window_id, order_switcher_windows_mru, step_switcher_index};
pub use windows::{fnv1a_hash_str, should_publish_on_commit};
pub use workspaces::{compute_target_workspace, compute_workspace_slide_offsets, WorkspaceTarget};

use abi::{KeyBindingHandler, KEY_S, LAYER_POS_SNAP_PREVIEW, MODIFIER_SUPER};
use dragon_common::window_layout::load_wm_config;
use desktop_hooks::install_desktop_api_hooks;
use drag::maybe_wrap_move_grab;
use keybindings::install_keybindings_and_ipc;
use state::{log_wm, wm_mut, WmState, INSTALLING_OWN_BINDINGS};
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::Ordering;

#[cfg(not(test))]
use dragon_common::sys::unsetenv;

/// Evaluates host `libweston` ABI compatibility once per compositor process.
///
/// Returns `true` when struct-offset hooks are verified safe (or explicitly
/// overridden via `DRAGON_WM_ALLOW_UNVERIFIED_ABI=1`), and `false` when the
/// interposer must pass straight through to stock Weston without reading any
/// private `libweston` struct offsets.
unsafe fn ensure_abi_safe(st: &mut WmState) -> bool {
    if !st.abi_checked {
        let status = abi_guard::probe_host_weston_abi();
        st.abi_safe = status.is_safe();
        st.abi_checked = true;
        let msg = status.summary();
        log_wm(st, &msg);
        if !matches!(status, WestonAbiStatus::Verified { .. }) {
            eprintln!("[dragon-wm] {}", msg);
        }
    }
    st.abi_safe
}

/// `LD_PRELOAD` interposer for `weston_compositor_add_key_binding`.
///
/// Captures Weston's native `screenshooter_binding` (`Super+S`) so `Print` invokes it directly,
/// and suppresses conflicting `desktop-shell.so` duplicate bindings (`Super+Arrows`, `Super+Tab`,
/// `Super+M`, `KEY_BRIGHTNESSDOWN/UP`) so BesOS shortcuts never fight Weston defaults.
///
/// # Safety
/// Must only be invoked by `libweston-13` / Weston plugins with valid pointers.
#[no_mangle]
pub unsafe extern "C" fn weston_compositor_add_key_binding(
    compositor: *mut c_void,
    key: u32,
    modifier: u32,
    binding: KeyBindingHandler,
    data: *mut c_void,
) -> *mut c_void {
    let real_add = {
        let st = wm_mut();
        st.api.resolve_all();

        if ensure_abi_safe(st) && !INSTALLING_OWN_BINDINGS.load(Ordering::Acquire) {
            if key == KEY_S && modifier == MODIFIER_SUPER && st.screenshooter_cb.is_none() {
                st.screenshooter_cb = Some(binding);
                st.screenshooter_data = data;
            }
            if is_besos_overridden_binding(key, modifier) {
                return ptr::null_mut();
            }
        }
        st.api.add_key_binding
    };

    let Some(real_add) = real_add else {
        return ptr::null_mut();
    };
    real_add(compositor, key, modifier, binding, data)
}

/// `LD_PRELOAD` interposer for `weston_desktop_create`.
///
/// # Safety
/// `compositor` and `api` must be valid pointers provided by Weston's desktop-shell plugin.
#[no_mangle]
pub unsafe extern "C" fn weston_desktop_create(
    compositor: *mut c_void,
    api: *const WestonDesktopApi,
    user_data: *mut c_void,
) -> *mut c_void {
    let (real_fn, api_ptr) = {
        let st = wm_mut();
        st.api.resolve_all();
        let Some(real_fn) = st.api.desktop_create else {
            return ptr::null_mut();
        };
        if !ensure_abi_safe(st) {
            (real_fn, api)
        } else {
            st.compositor = compositor as usize;
            st.shell_user_data = user_data as usize;
            st.cfg = load_wm_config();
            redshift_filter::register_compositor(compositor);
            display_control::register_compositor(compositor);

            if !st.snap_layer_ready && !compositor.is_null() {
                if let (Some(l_init), Some(l_pos)) = (st.api.layer_init, st.api.layer_set_position)
                {
                    l_init(st.snap_layer.as_mut_ptr() as *mut c_void, compositor);
                    l_pos(
                        st.snap_layer.as_mut_ptr() as *mut c_void,
                        LAYER_POS_SNAP_PREVIEW,
                    );
                    st.snap_layer_ready = true;
                }
            }
            if !st.hidden_layer_ready && !compositor.is_null() {
                if let Some(l_init) = st.api.layer_init {
                    // Initialize off-compositor hidden layer (never positioned into layer_list)
                    // for Show Desktop (Super+D) and 4 Virtual Desktop Workspaces.
                    l_init(st.hidden_layer.as_mut_ptr() as *mut c_void, compositor);
                    st.hidden_layer_ready = true;
                }
            }

            install_keybindings_and_ipc(st, compositor);

            if api.is_null() {
                (real_fn, api)
            } else {
                install_desktop_api_hooks(st, *api);
                (real_fn, &st.hooked_desktop_api as *const WestonDesktopApi)
            }
        }
    };
    real_fn(compositor, api_ptr, user_data)
}

/// `LD_PRELOAD` interposer for `weston_pointer_start_grab`.
///
/// # Safety
/// `pointer` and `grab` must be valid `weston_pointer*` / `weston_pointer_grab*` pointers
/// provided by libweston-13.
#[no_mangle]
pub unsafe extern "C" fn weston_pointer_start_grab(
    pointer: *mut c_void,
    grab: *mut WestonPointerGrab,
) {
    let real_grab = {
        let st = wm_mut();
        st.api.resolve_all();
        if ensure_abi_safe(st) {
            maybe_wrap_move_grab(st, pointer, grab);
        }
        st.api.pointer_start_grab
    };

    if let Some(real_grab) = real_grab {
        real_grab(pointer, grab);
    }
}

#[cfg(not(test))]
extern "C" fn init_besos_wm() {
    unsafe {
        // Strip LD_PRELOAD immediately so weston children (shell, apps) never inherit libbesos-wm.so.
        unsetenv(c"LD_PRELOAD".as_ptr());
        let st = wm_mut();
        st.api.resolve_all();
    }
}

#[cfg(not(test))]
#[used]
#[link_section = ".init_array"]
static INIT_ARRAY_BESOS_WM: extern "C" fn() = init_besos_wm;
