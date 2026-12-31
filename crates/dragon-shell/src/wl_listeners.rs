//! Wayland registry/shell listener wrappers, `cairo_destroy` target handler, and signal dispatch.

use crate::desktop_bg::{
    desired_bg_commit_key, draw_desktop_overlays_for_state, refresh_clean_bg_for_theme,
    refresh_desktop_items, reload_config_state, resolve_bg_logical_and_scale,
};
#[cfg(not(test))]
use crate::desktop_bg::{desired_theme_commit_key, render_and_commit_bg};
use crate::multi_output::{
    configure_extra_bg, paint_wallpaper_onto_secondary_target, register_background_surface,
    register_panel_surface,
};
#[cfg(not(test))]
use crate::multi_output::render_and_commit_all_extra_bgs;
#[cfg(not(test))]
use crate::panel_autohide::autohide_sync_config_change;
#[cfg(not(test))]
use crate::panel_sync::{render_and_commit_panel, render_and_commit_panel_fast};
use crate::render::blit_clean_bg_to_context;
#[cfg(not(test))]
use crate::render::occupied_workspace_mask;
#[cfg(not(test))]
use crate::quick_settings::hook::{close_quick_settings, render_and_commit_quick_settings};
#[cfg(not(test))]
use crate::spotlight_hook::{render_and_commit_spotlight, sync_spotlight_trigger_from_wm};
use crate::start_menu_hook::on_xdg_wm_base_ping;
#[cfg(not(test))]
use crate::start_menu_hook::{render_and_commit_menu, trigger_start_menu_toggle};
use crate::state::{state_ptr, ShellHookState, BES_REAL_MARSHAL_FLAGS};
#[cfg(not(test))]
use crate::state::{FORCE_RELOAD, PENDING_MENU_TOGGLE, PENDING_PANEL_REFRESH};
use crate::status::refresh_system_live_status;
use crate::wl_call::mf4;
#[cfg(not(test))]
use crate::ws_overview_hook::{
    close_workspace_overview, render_and_commit_ws_overview, sync_workspace_state_from_wm,
};
#[cfg(not(test))]
use crate::ws_switcher_hook::sync_switcher_state_from_wm;
use crate::xdg_kbd::XDG_WM_BASE_INTERFACE;
use dragon_common::cairo::{CairoMatrix, CAIRO_STATUS_SUCCESS};
#[cfg(not(test))]
use dragon_common::window_layout::load_taskbar_windows;
use std::ffi::{c_char, c_void, CStr};
#[cfg(not(test))]
use std::sync::atomic::Ordering;

pub(crate) unsafe extern "C" fn my_registry_global(
    data: *mut c_void,
    registry: *mut c_void,
    name: u32,
    interface: *const c_char,
    version: u32,
) {
    let st = &mut *state_ptr();
    st.bes_registry = registry;
    if !interface.is_null() && !BES_REAL_MARSHAL_FLAGS.is_null() {
        if let Ok(iface_str) = CStr::from_ptr(interface).to_str() {
            if iface_str == "wl_compositor"
                && st.bes_compositor.is_null()
                && !st.wl.iface_compositor.is_null()
            {
                let v = version.min(4);
                st.bes_compositor = mf4(
                    st.bes_registry,
                    0,
                    st.wl.iface_compositor,
                    v,
                    0,
                    name,
                    c"wl_compositor".as_ptr(),
                    v,
                    std::ptr::null::<c_void>(),
                );
            } else if iface_str == "wl_shm" && st.bes_shm.is_null() && !st.wl.iface_shm.is_null() {
                st.bes_shm = mf4(
                    st.bes_registry,
                    0,
                    st.wl.iface_shm,
                    1,
                    0,
                    name,
                    c"wl_shm".as_ptr(),
                    1u32,
                    std::ptr::null::<c_void>(),
                );
            } else if iface_str == "wl_subcompositor"
                && st.bes_subcompositor.is_null()
                && !st.wl.iface_subcompositor.is_null()
            {
                st.bes_subcompositor = mf4(
                    st.bes_registry,
                    0,
                    st.wl.iface_subcompositor,
                    1,
                    0,
                    name,
                    c"wl_subcompositor".as_ptr(),
                    1u32,
                    std::ptr::null::<c_void>(),
                );
            } else if iface_str == "wl_data_device_manager"
                && st.bes_data_device_manager.is_null()
                && !st.wl.iface_data_device_manager.is_null()
            {
                let v = version.min(3);
                st.bes_data_device_manager = mf4(
                    st.bes_registry,
                    0,
                    st.wl.iface_data_device_manager,
                    v,
                    0,
                    name,
                    c"wl_data_device_manager".as_ptr(),
                    v,
                    std::ptr::null::<c_void>(),
                );
            } else if iface_str == "xdg_wm_base" && st.bes_xdg_wm_base.is_null() {
                st.bes_xdg_wm_base = mf4(
                    st.bes_registry,
                    0,
                    &XDG_WM_BASE_INTERFACE as *const _ as *const c_void,
                    1,
                    0,
                    name,
                    c"xdg_wm_base".as_ptr(),
                    1u32,
                    std::ptr::null::<c_void>(),
                );
                if !st.bes_xdg_wm_base.is_null() {
                    st.wm_base_listener[0] = on_xdg_wm_base_ping as *mut c_void;
                    if let Some(add) = st.wl.add_listener {
                        add(
                            st.bes_xdg_wm_base,
                            st.wm_base_listener.as_mut_ptr(),
                            std::ptr::null_mut(),
                        );
                    }
                }
            }
        }
    }

    let orig_ptr = st.orig_reg_listener[0];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *const c_char, u32);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, registry, name, interface, version);
    }
}

pub(crate) unsafe extern "C" fn my_desktop_shell_configure(
    data: *mut c_void,
    shell: *mut c_void,
    edges: u32,
    surface: *mut c_void,
    width: i32,
    height: i32,
) {
    let st = &mut *state_ptr();
    st.g_desktop_shell = shell;
    if edges == 0 && width >= 320 && height >= 200 {
        if !surface.is_null()
            && surface != st.panel_surface
            && !st.multi_out.is_extra_panel(surface)
        {
            if st.multi_out.is_extra_bg(surface) {
                configure_extra_bg(st, surface, width, height);
            } else {
                register_background_surface(st, surface);
                if surface == st.bg_surface {
                    let resized = st.desktop_w != width || st.desktop_h != height;
                    st.desktop_w = width;
                    st.desktop_h = height;
                    if resized {
                        st.display_resized_pending = true;
                        #[cfg(not(test))]
                        PENDING_PANEL_REFRESH.store(true, Ordering::Release);
                    }
                } else {
                    configure_extra_bg(st, surface, width, height);
                }
            }
        }
    } else if !surface.is_null()
        && surface != st.bg_surface
        && !st.multi_out.is_extra_bg(surface)
    {
        register_panel_surface(st, surface);
    }

    let orig_ptr = st.orig_shell_listener[0];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void, i32, i32);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, shell, edges, surface, width, height);
    }
}

/// Intercepts `weston-desktop-shell`'s background surface before `cairo_destroy` finalizes it,
/// unconditionally blitting our cached native wallpaper (`blit_clean_bg_to_context`) and
/// compositing HiDPI desktop icons & dock tray overlays.
pub(crate) unsafe fn on_cairo_destroy_target(st: &mut ShellHookState, cr: *mut c_void) {
    let (Some(get_t), Some(s_status), Some(gw), Some(gh)) = (
        st.api.get_target,
        st.api.surface_status,
        st.api.image_surface_get_width,
        st.api.image_surface_get_height,
    ) else {
        return;
    };
    let target = get_t(cr);
    if target.is_null() || s_status(target) != CAIRO_STATUS_SUCCESS {
        return;
    }
    let pix_w = gw(target);
    let pix_h = gh(target);
    if pix_w < 400 || pix_h < 300 {
        return;
    }

    let mut ctm = CairoMatrix::default();
    let (ctm_xx, ctm_yx) = if let Some(get_m) = st.api.get_matrix {
        get_m(cr, &mut ctm);
        (ctm.xx, ctm.yx)
    } else {
        (1.0, 0.0)
    };
    let (log_w, log_h, sc) = resolve_bg_logical_and_scale(pix_w, pix_h, ctm_xx, ctm_yx);
    reload_config_state(st);
    st.status = refresh_system_live_status();

    // Secondary monitor background draw: paint crisp wallpaper at that output's exact size
    // without overwriting primary desktop dimensions, icons, or st.clean_bg_surface.
    if st.multi_out.has_extra_bgs()
        && !st.bg_surface.is_null()
        && (log_w != st.desktop_w || log_h != st.desktop_h)
    {
        paint_wallpaper_onto_secondary_target(st, cr, pix_w, pix_h);
        return;
    }

    let geom_changed = st.desktop_w != log_w || st.desktop_h != log_h || st.bg_scale != sc;
    st.desktop_w = log_w;
    st.desktop_h = log_h;
    st.bg_scale = sc;
    if geom_changed {
        st.display_resized_pending = true;
        #[cfg(not(test))]
        PENDING_PANEL_REFRESH.store(true, Ordering::Release);
    }

    // Always ensure our cached clean wallpaper matches this target's physical dimensions and
    // unconditionally blit it over weston-desktop-shell's canvas so Weston's solid gray fallback
    // never survives a display reconfigure or revert.
    refresh_clean_bg_for_theme(st, pix_w, pix_h);
    let _ = blit_clean_bg_to_context(&st.api, cr, st.clean_bg_surface);

    refresh_desktop_items(st);
    draw_desktop_overlays_for_state(st, cr, log_w, log_h, sc);
    st.last_committed_bg_key = desired_bg_commit_key(st);
}

#[cfg(not(test))]
pub(crate) unsafe fn process_pending_shell_signals(st: &mut ShellHookState) -> bool {
    let want_toggle = PENDING_MENU_TOGGLE.swap(false, Ordering::AcqRel);
    let want_refresh = PENDING_PANEL_REFRESH.swap(false, Ordering::AcqRel);
    if !want_toggle && !want_refresh {
        return false;
    }

    let mut flushed_work = false;
    if want_toggle && !st.panel_surface.is_null() {
        let bounce_from_leave = !st.menu_open
            && st
                .menu_closed_by_leave_at
                .is_some_and(|t| t.elapsed().as_millis() < 80);
        st.menu_closed_by_leave_at = None;
        if !bounce_from_leave {
            if st.ws_ov.open {
                close_workspace_overview(st);
            }
            if st.qs.open {
                close_quick_settings(st);
            }
            trigger_start_menu_toggle(st);
            flushed_work = true;
        }
    }
    if want_refresh && !st.panel_surface.is_null() {
        let mut displays_changed = std::mem::take(&mut st.display_resized_pending);
        let disp_path = dragon_common::display_ipc::displays_state_path();
        let disp_mt = std::fs::metadata(&disp_path).ok().and_then(|m| m.modified().ok());
        let force_disp_check = FORCE_RELOAD.load(Ordering::Acquire);
        if disp_mt.is_some()
            && (disp_mt != st.last_displays_mtime || displays_changed || force_disp_check)
        {
            st.last_displays_mtime = disp_mt;
            if let Ok(raw) = std::fs::read_to_string(&disp_path) {
                let heads = dragon_common::display_ipc::parse_live_displays(&raw);
                let primary = heads
                    .iter()
                    .find(|h| h.enabled && h.x == 0 && h.y == 0)
                    .or_else(|| heads.iter().find(|h| h.enabled));
                if let Some(p) = primary {
                    let lw = p.logical_width as i32;
                    let lh = p.logical_height as i32;
                    let sc = p.scale.clamp(1, 4);
                    if lw >= 320
                        && lh >= 200
                        && (lw != st.desktop_w || lh != st.desktop_h || sc != st.bg_scale)
                    {
                        st.desktop_w = lw;
                        st.desktop_h = lh;
                        st.bg_scale = sc;
                        displays_changed = true;
                    }
                }
            }
        }
        let prev_theme_id = st.theme.as_ref().map(|t| t.id.clone());
        let prev_theme_bg = st.theme.as_ref().map(|t| (t.taskbar_bg.r, t.taskbar_bg.g, t.taskbar_bg.b));
        let prev_theme_accent = st.theme.as_ref().map(|t| {
            (
                t.accent_color,
                t.is_dark,
                t.is_glass,
                t.accent.r,
                t.accent.g,
                t.accent.b,
            )
        });
        let prev_bg_wp = st.background.as_ref().map(|b| b.wallpaper_path.clone());
        let prev_bg_col = st.background.as_ref().map(|b| (b.color.r, b.color.g, b.color.b));
        let prev_icon_color = st.icon_color;
        let prev_taskbar = st.taskbar;
        reload_config_state(st);
        autohide_sync_config_change(st, prev_taskbar.auto_hide);
        let new_windows = load_taskbar_windows();
        let windows_changed = new_windows != st.taskbar_windows;
        st.taskbar_windows = new_windows;

        let theme_changed = st.theme.as_ref().map(|t| t.id.as_str()) != prev_theme_id.as_deref()
            || st.theme.as_ref().map(|t| (t.taskbar_bg.r, t.taskbar_bg.g, t.taskbar_bg.b)) != prev_theme_bg
            || st.theme.as_ref().map(|t| {
                (
                    t.accent_color,
                    t.is_dark,
                    t.is_glass,
                    t.accent.r,
                    t.accent.g,
                    t.accent.b,
                )
            }) != prev_theme_accent
            || st.icon_color != prev_icon_color;
        let bg_changed = st.background.as_ref().map(|b| b.wallpaper_path.as_str()) != prev_bg_wp.as_deref()
            || st.background.as_ref().map(|b| (b.color.r, b.color.g, b.color.b)) != prev_bg_col;
        let config_changed = theme_changed
            || bg_changed
            || st.taskbar.mode != prev_taskbar.mode
            || st.taskbar.position != prev_taskbar.position
            || st.taskbar.size_px != prev_taskbar.size_px
            || st.taskbar.auto_hide != prev_taskbar.auto_hide;
        let prev_ws_sig = (
            st.ws_state.current_workspace,
            st.ws_state.num_workspaces,
            occupied_workspace_mask(&st.ws_state),
        );
        if sync_workspace_state_from_wm(st) {
            flushed_work = true;
        }
        let ws_changed = (
            st.ws_state.current_workspace,
            st.ws_state.num_workspaces,
            occupied_workspace_mask(&st.ws_state),
        ) != prev_ws_sig;

        let status_stale = st
            .last_status_poll_at
            .is_none_or(|t| t.elapsed().as_millis() >= 1500);
        let bg_out_of_sync = desired_bg_commit_key(st) != st.last_committed_bg_key;
        let theme_out_of_sync = desired_theme_commit_key(st) != st.last_committed_theme_key;
        let visual_changed = theme_changed || bg_changed || bg_out_of_sync || theme_out_of_sync;

        if config_changed || displays_changed || bg_out_of_sync {
            render_and_commit_bg(st);
            render_and_commit_all_extra_bgs(st);
            st.last_bg_sig_poll_at = Some(std::time::Instant::now());
            flushed_work = true;
        }
        if windows_changed || ws_changed || config_changed || displays_changed || theme_out_of_sync || status_stale {
            if config_changed || displays_changed || theme_out_of_sync || status_stale {
                render_and_commit_panel(st);
            } else {
                render_and_commit_panel_fast(st);
            }
            flushed_work = true;
        }
        if st.menu_open && visual_changed {
            render_and_commit_menu(st);
            flushed_work = true;
        }
        if st.qs.open && (visual_changed || displays_changed || status_stale) {
            render_and_commit_quick_settings(st);
            flushed_work = true;
        }
        if sync_spotlight_trigger_from_wm(st) {
            flushed_work = true;
        } else if st.spotlight.open && (visual_changed || displays_changed) {
            render_and_commit_spotlight(st);
            flushed_work = true;
        }
        if st.ws_ov.open && (visual_changed || displays_changed) {
            render_and_commit_ws_overview(st);
            flushed_work = true;
        }
        if sync_switcher_state_from_wm(st) {
            flushed_work = true;
        }
    }
    if flushed_work && !st.g_display_proxy.is_null() {
        if let Some(flush) = st.wl.display_flush {
            flush(st.g_display_proxy);
        }
    }
    true
}
