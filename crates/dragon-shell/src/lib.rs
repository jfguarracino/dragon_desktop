//! Pure-Rust BesOS Desktop Icons, Taskbar/Dock, Rollout Start Menu & Live Status Hook
//! (`libbesos-desktop-icons.so`, `LD_PRELOAD` for `weston-desktop-shell`).

pub mod config;
pub mod desktop_drag;
pub mod desktop_items;
pub mod icon_cache;
pub mod menu;
pub mod menu_cache;
pub mod quick_settings;
pub mod render;
pub mod spotlight;
pub mod status;
pub mod wallpaper;
pub mod workspaces;
pub mod xdg_kbd;

mod ctx_actions;
mod ctx_menu_hook;
mod desktop_bg;
mod dnd_source;
mod dnd_target;
mod kbd_hook;
mod multi_output;
mod panel_autohide;
mod panel_sync;
mod pointer_button;
mod pointer_motion;
mod spotlight_hook;
mod start_menu_hook;
mod state;
mod wl_call;
mod wl_listeners;
mod ws_overview_hook;
mod ws_switcher_hook;

#[cfg(test)]
pub(crate) mod test_cairo;

pub use desktop_bg::resolve_bg_logical_and_scale;
pub use panel_sync::hit_test_window_slot_rects;
pub use state::{BES_HOOK_RET, BES_REAL_MARSHAL_FLAGS};

#[cfg(not(test))]
use crate::config::{shell_config_stamps_changed, BesBackgroundState, BesTaskbarState, BesThemeState};
use crate::dnd_target::{my_dd_drop, my_dd_enter, my_dd_leave, my_dd_motion};
use crate::kbd_hook::{my_kbd_enter, my_kbd_key, my_kbd_keymap, my_kbd_leave, my_kbd_modifiers};
use crate::multi_output::{
    attach_blank_extra_panel, handle_surface_destroyed, register_background_surface,
    register_panel_surface,
};
#[cfg(not(test))]
use crate::panel_autohide::{autohide_next_timeout_ms, tick_panel_autohide};
use crate::panel_sync::{
    attach_rendered_panel_to_surface, mark_wl_buffer_wants_release, schedule_panel_buf_release_sync,
    track_wl_buffer_listener, untrack_wl_buffer,
};
use crate::pointer_button::my_pointer_button;
use crate::pointer_motion::{my_pointer_axis, my_pointer_enter, my_pointer_leave, my_pointer_motion};
use crate::state::{
    state_ptr, InternalCairoGuard, INTERNAL_CAIRO_DEPTH, REAL_CAIRO_DESTROY_PTR,
};
#[cfg(not(test))]
use crate::state::{FORCE_RELOAD, PENDING_MENU_TOGGLE, PENDING_PANEL_REFRESH};
use crate::wl_call::proxy_cls;
use crate::wl_listeners::{
    my_desktop_shell_configure, my_registry_global, on_cairo_destroy_target,
};
#[cfg(not(test))]
use crate::wl_listeners::process_pending_shell_signals;
#[cfg(not(test))]
use crate::ws_overview_hook::{has_active_workspace_animation, tick_workspace_animations};
use dragon_common::sys::resolve_next;
#[cfg(not(test))]
use dragon_common::sys::{
    __errno_location, sigaction, sigemptyset, unsetenv, SigAction, EINTR, SIGUSR1, SIGUSR2,
};
use std::ffi::{c_int, c_void};
use std::sync::atomic::Ordering;

/// Naked `LD_PRELOAD` trampoline intercepting `wl_proxy_marshal_flags`.
///
/// # Safety
/// Must only be invoked by `libwayland-client` ABI callers with SysV x86_64 register layout.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
#[no_mangle]
pub unsafe extern "C" fn wl_proxy_marshal_flags() {
    std::arch::naked_asm!(
        "endbr64",
        "push rax",
        "push rdi",
        "push rsi",
        "push rdx",
        "push rcx",
        "push r8",
        "push r9",
        "mov rdx, r9",
        "lea rcx, [rsp + 64]",
        "call {hook}",
        "test eax, eax",
        "pop r9",
        "pop r8",
        "pop rcx",
        "pop rdx",
        "pop rsi",
        "pop rdi",
        "pop rax",
        "jnz 2f",
        "mov r10, qword ptr [rip + {real_fn}@GOTPCREL]",
        "jmp qword ptr [r10]",
        "2:",
        "mov r10, qword ptr [rip + {hook_ret}@GOTPCREL]",
        "mov rax, qword ptr [r10]",
        "ret",
        hook = sym bes_marshal_hook,
        real_fn = sym BES_REAL_MARSHAL_FLAGS,
        hook_ret = sym BES_HOOK_RET,
    );
}

/// Internal C callback invoked by `wl_proxy_marshal_flags` naked trampoline.
///
/// # Safety
/// `proxy` must be a valid `wl_proxy*` and `stack_args` must point to the caller's stack frame.
#[no_mangle]
pub unsafe extern "C" fn bes_marshal_hook(
    proxy: *mut c_void,
    opcode: u32,
    arg6: usize,
    stack_args: *const usize,
) -> c_int {
    let st = &mut *state_ptr();
    st.wl.resolve_missing();
    if proxy.is_null() {
        return 0;
    }

    let cls = proxy_cls(st, proxy);
    if st.g_display_proxy.is_null() && cls == Some("wl_display") {
        st.g_display_proxy = proxy;
    }

    if cls == Some("wl_buffer") && opcode == 0 {
        untrack_wl_buffer(st, proxy);
        return 0;
    }

    if cls == Some("wl_surface") && opcode == 0 {
        handle_surface_destroyed(st, proxy);
        return 0;
    }

    if proxy == st.g_desktop_shell || cls == Some("weston_desktop_shell") {
        st.g_desktop_shell = proxy;
        if opcode == 0 && !stack_args.is_null() {
            let s = *stack_args.add(0) as *mut c_void;
            register_background_surface(st, s);
        } else if opcode == 1 && !stack_args.is_null() {
            let s = *stack_args.add(0) as *mut c_void;
            register_panel_surface(st, s);
        }
        return 0;
    }

    if proxy == st.g_pointer_proxy && opcode == 0 && !stack_args.is_null() {
        st.g_cursor_surface = *stack_args.add(0) as *mut c_void;
        st.g_cursor_hx = *stack_args.add(1) as i32;
        st.g_cursor_hy = *stack_args.add(2) as i32;
        return 0;
    }

    if !st.panel_surface.is_null() && proxy == st.panel_surface {
        if opcode == 1 {
            mark_wl_buffer_wants_release(st, arg6 as *mut c_void);
            attach_rendered_panel_to_surface(st);
            BES_HOOK_RET = std::ptr::null_mut();
            return 1;
        }
        if opcode == 6 {
            schedule_panel_buf_release_sync(st);
            return 0;
        }
        if opcode == 2 || opcode == 4 || opcode == 5 || opcode == 8 || opcode == 9 {
            BES_HOOK_RET = std::ptr::null_mut();
            return 1;
        }
    } else if st.multi_out.is_extra_panel(proxy) {
        if opcode == 1 {
            mark_wl_buffer_wants_release(st, arg6 as *mut c_void);
            attach_blank_extra_panel(st, proxy);
            BES_HOOK_RET = std::ptr::null_mut();
            return 1;
        }
        if opcode == 6 {
            schedule_panel_buf_release_sync(st);
            return 0;
        }
        if opcode == 2 || opcode == 4 || opcode == 5 || opcode == 8 || opcode == 9 {
            BES_HOOK_RET = std::ptr::null_mut();
            return 1;
        }
    }

    0
}

/// `LD_PRELOAD` interposer for `wl_proxy_add_listener`.
///
/// # Safety
/// `proxy` and `implementation` must be valid `libwayland-client` pointers.
#[no_mangle]
pub unsafe extern "C" fn wl_proxy_add_listener(
    proxy: *mut c_void,
    implementation: *mut *mut c_void,
    data: *mut c_void,
) -> c_int {
    let st = &mut *state_ptr();
    st.wl.resolve_missing();
    let Some(real_add) = st.wl.add_listener else {
        return -1;
    };

    if !proxy.is_null() && !implementation.is_null() {
        match proxy_cls(st, proxy) {
            Some("wl_buffer") => {
                track_wl_buffer_listener(st, proxy, *implementation.add(0), data);
                return real_add(proxy, implementation, data);
            }
            Some("wl_registry") => {
                std::ptr::copy_nonoverlapping(implementation, st.orig_reg_listener.as_mut_ptr(), 2);
                std::ptr::copy_nonoverlapping(implementation, st.wrapped_reg_listener.as_mut_ptr(), 2);
                st.wrapped_reg_listener[0] = my_registry_global as *mut c_void;
                return real_add(proxy, st.wrapped_reg_listener.as_mut_ptr(), data);
            }
            Some("weston_desktop_shell") => {
                st.g_desktop_shell = proxy;
                std::ptr::copy_nonoverlapping(implementation, st.orig_shell_listener.as_mut_ptr(), 3);
                std::ptr::copy_nonoverlapping(implementation, st.wrapped_shell_listener.as_mut_ptr(), 3);
                st.wrapped_shell_listener[0] = my_desktop_shell_configure as *mut c_void;
                return real_add(proxy, st.wrapped_shell_listener.as_mut_ptr(), data);
            }
            Some("wl_pointer") => {
                st.g_pointer_proxy = proxy;
                std::ptr::copy_nonoverlapping(implementation, st.orig_listener.as_mut_ptr(), 9);
                std::ptr::copy_nonoverlapping(implementation, st.wrapped_listener.as_mut_ptr(), 9);
                st.wrapped_listener[0] = my_pointer_enter as *mut c_void;
                st.wrapped_listener[1] = my_pointer_leave as *mut c_void;
                st.wrapped_listener[2] = my_pointer_motion as *mut c_void;
                st.wrapped_listener[3] = my_pointer_button as *mut c_void;
                st.wrapped_listener[4] = my_pointer_axis as *mut c_void;
                return real_add(proxy, st.wrapped_listener.as_mut_ptr(), data);
            }
            Some("wl_keyboard") => {
                std::ptr::copy_nonoverlapping(implementation, st.orig_kbd_listener.as_mut_ptr(), 6);
                std::ptr::copy_nonoverlapping(implementation, st.wrapped_kbd_listener.as_mut_ptr(), 6);
                st.wrapped_kbd_listener[0] = my_kbd_keymap as *mut c_void;
                st.wrapped_kbd_listener[1] = my_kbd_enter as *mut c_void;
                st.wrapped_kbd_listener[2] = my_kbd_leave as *mut c_void;
                st.wrapped_kbd_listener[3] = my_kbd_key as *mut c_void;
                st.wrapped_kbd_listener[4] = my_kbd_modifiers as *mut c_void;
                return real_add(proxy, st.wrapped_kbd_listener.as_mut_ptr(), data);
            }
            Some("wl_data_device") => {
                st.g_data_device = proxy;
                std::ptr::copy_nonoverlapping(implementation, st.orig_dd_listener.as_mut_ptr(), 6);
                std::ptr::copy_nonoverlapping(implementation, st.wrapped_dd_listener.as_mut_ptr(), 6);
                st.wrapped_dd_listener[1] = my_dd_enter as *mut c_void;
                st.wrapped_dd_listener[2] = my_dd_leave as *mut c_void;
                st.wrapped_dd_listener[3] = my_dd_motion as *mut c_void;
                st.wrapped_dd_listener[4] = my_dd_drop as *mut c_void;
                return real_add(proxy, st.wrapped_dd_listener.as_mut_ptr(), data);
            }
            _ => {}
        }
    }

    real_add(proxy, implementation, data)
}

/// `LD_PRELOAD` interposer for `cairo_destroy`.
///
/// # Safety
/// `cr` must be a valid `cairo_t*` pointer obtained from `cairo_create`.
#[no_mangle]
pub unsafe extern "C" fn cairo_destroy(cr: *mut c_void) {
    if INTERNAL_CAIRO_DEPTH.load(Ordering::Acquire) > 0 {
        let mut p = REAL_CAIRO_DESTROY_PTR.load(Ordering::Acquire);
        if p.is_null() {
            p = resolve_next(b"cairo_destroy\0");
            if !p.is_null() {
                REAL_CAIRO_DESTROY_PTR.store(p, Ordering::Release);
            }
        }
        if !p.is_null() {
            let real_destroy: unsafe extern "C" fn(*mut c_void) =
                *(&p as *const *mut c_void as *const _);
            real_destroy(cr);
        }
        return;
    }
    let _cairo_guard = InternalCairoGuard::enter();

    let st = &mut *state_ptr();
    st.api.resolve_missing();
    if REAL_CAIRO_DESTROY_PTR.load(Ordering::Acquire).is_null() {
        if let Some(f) = st.api.destroy {
            REAL_CAIRO_DESTROY_PTR.store(f as *mut c_void, Ordering::Release);
        }
    }
    if !cr.is_null() {
        on_cairo_destroy_target(st, cr);
    }
    if let Some(real_destroy) = st.api.destroy {
        real_destroy(cr);
    }
}

/// `LD_PRELOAD` interposer for `epoll_wait` waking `weston-desktop-shell` on `SIGUSR1`/`SIGUSR2`
/// and ticking smooth 60 FPS workspace OSD/Overview animations while active.
///
/// # Safety
/// Must match standard glibc `epoll_wait` ABI (`int epoll_wait(int, struct epoll_event*, int, int)`).
#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "C" fn epoll_wait(
    epfd: c_int,
    events: *mut c_void,
    maxevents: c_int,
    timeout: c_int,
) -> c_int {
    let st = &mut *state_ptr();
    st.wl.resolve_missing();
    let _ = process_pending_shell_signals(st);

    let Some(real_epoll) = st.wl.real_epoll_wait else {
        return -1;
    };

    loop {
        let st_cur = &mut *state_ptr();
        let _ = process_pending_shell_signals(st_cur);
        let ws_anim = has_active_workspace_animation(st_cur);
        let ah_ms = autohide_next_timeout_ms(st_cur);
        let anim_timeout = match (ws_anim, ah_ms) {
            (true, Some(ms)) => Some(ms.min(16)),
            (true, None) => Some(16),
            (false, Some(ms)) => Some(ms),
            (false, None) => None,
        };
        // Cap infinite epoll sleeps at 200ms so a POSIX SIGUSR1 arriving right before `real_epoll`
        // or a direct config file update on disk can never stall waiting for the next Wayland event.
        let poll_cap_ms = anim_timeout.unwrap_or(200);
        let eff_timeout = if timeout < 0 || poll_cap_ms < timeout {
            poll_cap_ms
        } else {
            timeout
        };

        let ret = real_epoll(epfd, events, maxevents, eff_timeout);
        if ret < 0 {
            if *__errno_location() == EINTR {
                let st2 = &mut *state_ptr();
                if process_pending_shell_signals(st2) {
                    if timeout == 0 {
                        return 0;
                    }
                    continue;
                }
            }
            return ret;
        }
        let st2 = &mut *state_ptr();
        if ret == 0 {
            if !st2.panel_surface.is_null()
                && shell_config_stamps_changed(
                    st2.last_theme_stamp,
                    st2.last_bg_stamp,
                    st2.last_taskbar_stamp,
                )
            {
                PENDING_PANEL_REFRESH.store(true, Ordering::Release);
            }
            let _ = process_pending_shell_signals(st2);
            if anim_timeout.is_some() {
                let did_ws = tick_workspace_animations(st2);
                let did_ah = tick_panel_autohide(st2);
                if (did_ws || did_ah) && !st2.g_display_proxy.is_null() {
                    if let Some(flush) = st2.wl.display_flush {
                        flush(st2.g_display_proxy);
                    }
                }
            }
            if timeout < 0 {
                continue;
            }
            return 0;
        }
        let _ = process_pending_shell_signals(st2);
        if anim_timeout.is_some() {
            let did_ws = tick_workspace_animations(st2);
            let did_ah = tick_panel_autohide(st2);
            if (did_ws || did_ah) && !st2.g_display_proxy.is_null() {
                if let Some(flush) = st2.wl.display_flush {
                    flush(st2.g_display_proxy);
                }
            }
        }
        return ret;
    }
}

#[cfg(not(test))]
extern "C" fn on_usr1_signal(_sig: c_int) {
    FORCE_RELOAD.store(true, Ordering::Release);
    PENDING_PANEL_REFRESH.store(true, Ordering::Release);
}

#[cfg(not(test))]
extern "C" fn on_usr2_signal(_sig: c_int) {
    PENDING_MENU_TOGGLE.store(true, Ordering::Release);
}

#[cfg(not(test))]
extern "C" fn init_desktop_icons() {
    unsafe {
        unsetenv(c"LD_PRELOAD".as_ptr());
        let st = &mut *state_ptr();
        st.api.resolve_missing();
        st.wl.resolve_missing();
        st.theme = Some(BesThemeState::light_default());
        let bg = BesBackgroundState::dark_default();
        st.bg_luma = bg.color.luma();
        st.background = Some(bg);
        st.taskbar = BesTaskbarState::default_floating_bar();

        for (sig, handler) in [
            (SIGUSR1, on_usr1_signal as *const () as usize),
            (SIGUSR2, on_usr2_signal as *const () as usize),
            (13 /* SIGPIPE */, 1usize /* SIG_IGN */),
        ] {
            let mut sa = SigAction {
                sa_handler: handler,
                sa_mask: [0usize; 16],
                sa_flags: 0,
                sa_restorer: 0,
            };
            sigemptyset(sa.sa_mask.as_mut_ptr());
            sigaction(sig, &sa, std::ptr::null_mut());
        }
    }
}

#[cfg(not(test))]
#[used]
#[link_section = ".init_array"]
static INIT_ARRAY_DESKTOP_ICONS: extern "C" fn() = init_desktop_icons;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hit_test_window_slot_rects_distinguishes_adjacent_pills() {
        let rects = vec![
            (1001usize, 185.0, 5.0, 353.0, 39.0),
            (2002usize, 358.0, 5.0, 526.0, 39.0),
        ];
        assert_eq!(hit_test_window_slot_rects(&rects, 180, 20), 0);
        assert_eq!(hit_test_window_slot_rects(&rects, 215, 20), 1001);
        assert_eq!(hit_test_window_slot_rects(&rects, 355, 20), 0);
        assert_eq!(hit_test_window_slot_rects(&rects, 360, 20), 2002);
        assert_eq!(hit_test_window_slot_rects(&rects, 450, 20), 2002);
        assert_eq!(hit_test_window_slot_rects(&rects, 530, 20), 0);
    }

    #[test]
    fn test_resolve_bg_logical_and_scale_handles_normal_hidpi_rotated_and_fallbacks() {
        assert_eq!(resolve_bg_logical_and_scale(1280, 800, 1.0, 0.0), (1280, 800, 1));
        assert_eq!(resolve_bg_logical_and_scale(1280, 800, 2.0, 0.0), (640, 400, 2));
        assert_eq!(resolve_bg_logical_and_scale(800, 1280, 0.0, 2.0), (400, 640, 2));
        assert_eq!(resolve_bg_logical_and_scale(1280, 800, -2.0, 0.0), (640, 400, 2));
        assert_eq!(resolve_bg_logical_and_scale(1281, 800, 2.0, 0.0), (1281, 800, 1));
        assert_eq!(resolve_bg_logical_and_scale(600, 400, 2.0, 0.0), (600, 400, 1));
        assert_eq!(resolve_bg_logical_and_scale(1280, 800, f64::NAN, 0.0), (1280, 800, 1));
    }
}
