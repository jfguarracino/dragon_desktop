//! Taskbar/Dock Wayland surface rendering, buffer-release synchronization, and window slot hit testing.

use crate::config::{
    compute_panel_dimensions_full, is_live_iso, is_trash_non_empty, BES_POS_BOTTOM, BES_POS_LEFT,
    BES_POS_TOP,
};
use crate::desktop_bg::{
    desired_bg_commit_key, desired_theme_commit_key, reload_config_state, render_and_commit_bg,
};
#[cfg(not(test))]
use crate::multi_output::render_and_commit_all_extra_bgs;
use crate::desktop_drag::desktop_positions_mtime;
use crate::desktop_items::{desktop_dir_signature, user_desktop_dir};
use crate::panel_autohide::{
    autohide_ensure_initialized, panel_input_region_for, panel_is_hidden_strip,
    resync_open_panel_subsurfaces,
};
use crate::render::render_panel_buffer;
use crate::state::{state_ptr, InternalCairoGuard, ShellHookState, BES_REAL_MARSHAL_FLAGS};
use crate::status::refresh_system_live_status;
use crate::wallpaper::wallpaper_cache_key;
use crate::wl_call::{
    acquire_double_shm, mf0, mf1, mf3, mf4, proxy_ver, surface_apply_regions, TrackedWlBuf,
    MAX_TRACKED_WL_BUFS,
};
use dragon_common::window_layout::{
    has_visible_maximized_window, load_taskbar_windows, load_workspace_state,
};
use std::ffi::c_void;
use std::time::Instant;

/// Hit-tests `(dsurf_id, x0, y0, x1, y1)` bounding rectangles for taskbar/dock window slots.
#[inline]
pub fn hit_test_window_slot_rects(rects: &[(usize, f64, f64, f64, f64)], x: i32, y: i32) -> usize {
    let fx = x as f64;
    let fy = y as f64;
    for &(dsurf_id, x0, y0, x1, y1) in rects {
        if fx >= x0 && fx <= x1 && fy >= y0 && fy <= y1 {
            return dsurf_id;
        }
    }
    0
}

#[inline]
pub(crate) fn hit_test_window_slot(st: &ShellHookState, x: i32, y: i32) -> usize {
    hit_test_window_slot_rects(&st.window_slot_rects, x, y)
}

/// Returns `true` when Floating Bar mode should auto-dock edge-to-edge because at least
/// one visible (non-minimized) window on the active workspace is maximized.
#[inline]
pub(crate) fn is_panel_auto_docked(st: &ShellHookState) -> bool {
    st.taskbar.is_floating_bar() && has_visible_maximized_window(&st.taskbar_windows)
}

pub(crate) fn panel_screen_origin(st: &ShellHookState) -> (i32, i32) {
    let shown = !panel_is_hidden_strip(st);
    let dim = compute_panel_dimensions_full(
        &st.taskbar,
        st.desktop_w,
        st.desktop_h,
        shown,
        false,
        st.pinned_apps.len(),
        st.taskbar_windows.len(),
        is_panel_auto_docked(st),
    );
    match st.taskbar.position {
        BES_POS_BOTTOM => (0, (st.desktop_h - dim.ph).max(0)),
        BES_POS_TOP | BES_POS_LEFT => (0, 0),
        _ => ((st.desktop_w - dim.pw).max(0), 0),
    }
}

pub(crate) unsafe fn commit_panel_parent(st: &ShellHookState) {
    if !st.panel_surface.is_null() && !BES_REAL_MARSHAL_FLAGS.is_null() {
        let pver = proxy_ver(st, st.panel_surface);
        mf0(st.panel_surface, 6 /* commit */, std::ptr::null(), pver, 0);
    }
}

pub(crate) unsafe fn attach_rendered_panel_to_surface(st: &mut ShellHookState) {
    attach_rendered_panel_to_surface_ex(st, false);
}

pub(crate) unsafe fn attach_rendered_panel_to_surface_ex(
    st: &mut ShellHookState,
    interactive_fast: bool,
) {
    if st.panel_surface.is_null() || BES_REAL_MARSHAL_FLAGS.is_null() {
        return;
    }
    if !interactive_fast {
        reload_config_state(st);
        st.taskbar_windows = load_taskbar_windows();
        if st.ws_state.event_seq == 0 {
            if let Some(snap) = load_workspace_state() {
                st.ws_state = snap;
            }
        }
    }
    let status_stale = st
        .last_status_poll_at
        .is_none_or(|t| t.elapsed().as_millis() >= 1500);
    if status_stale {
        st.status = refresh_system_live_status();
        st.last_status_poll_at = Some(Instant::now());
    }

    if !st.g_desktop_shell.is_null() && st.last_applied_pos != st.taskbar.position {
        let dver = proxy_ver(st, st.g_desktop_shell);
        mf1(
            st.g_desktop_shell,
            6, /* set_panel_position */
            std::ptr::null(),
            dver,
            0,
            st.taskbar.position as u32,
        );
        st.last_applied_pos = st.taskbar.position;
    }

    autohide_ensure_initialized(st);
    let docked = is_panel_auto_docked(st);
    let shown = !panel_is_hidden_strip(st);
    let reveal_progress = if st.taskbar.auto_hide {
        if shown { st.autohide.progress } else { 0.0 }
    } else {
        1.0
    };
    let dim = compute_panel_dimensions_full(
        &st.taskbar,
        st.desktop_w,
        st.desktop_h,
        shown,
        false,
        st.pinned_apps.len(),
        st.taskbar_windows.len(),
        docked,
    );

    let sver = proxy_ver(st, st.panel_surface);
    let sc = if sver >= 3 { st.bg_scale.clamp(1, 4) } else { 1 };

    let Some((buf_proxy, map, stride)) = acquire_double_shm(
        &st.wl,
        st.bes_shm,
        &mut st.panel_shm,
        &mut st.panel_buf_idx,
        dim.pw * sc,
        dim.ph * sc,
    ) else {
        return;
    };

    let _cairo_guard = InternalCairoGuard::enter();
    let theme = st.ensure_theme().clone();
    let icon_color = st.icon_color;
    let layout = render_panel_buffer(
        &st.api,
        &mut st.wp_api,
        map,
        stride,
        dim,
        sc,
        st.desktop_w,
        st.desktop_h,
        &theme,
        icon_color,
        &st.taskbar,
        docked,
        st.status,
        st.hover_panel_slot,
        shown,
        st.menu_open,
        &st.pinned_apps,
        &st.taskbar_windows,
        st.hover_window_dsurf,
        &st.ws_state,
        st.ws_pills.hover_ws,
        st.qs.tray_pill_hovered,
        st.qs.open,
        reveal_progress,
    );
    st.panel_tray_rects = layout.tray;
    st.window_slot_rects = layout.windows;
    st.ws_pills.rects = layout.ws_pills;
    st.ws_pills.strip_rect = layout.ws_strip;

    if sver >= 3 {
        mf1(st.panel_surface, 8 /* set_buffer_scale */, std::ptr::null(), sver, 0, sc);
    }
    mf3(st.panel_surface, 1 /* attach */, std::ptr::null(), sver, 0, buf_proxy, 0i32, 0i32);
    mf4(st.panel_surface, 2 /* damage */, std::ptr::null(), sver, 0, 0i32, 0i32, dim.pw, dim.ph);

    let input_region = panel_input_region_for(&st.taskbar, dim, docked);
    let opaque = (!st.taskbar.auto_hide
        && input_region.is_none()
        && !theme.is_glass)
        .then_some((0, 0, dim.pw, dim.ph));
    surface_apply_regions(st, st.panel_surface, opaque, input_region);

    let new_origin = match st.taskbar.position {
        BES_POS_BOTTOM => (0, (st.desktop_h - dim.ph).max(0)),
        BES_POS_TOP | BES_POS_LEFT => (0, 0),
        _ => ((st.desktop_w - dim.pw).max(0), 0),
    };
    resync_open_panel_subsurfaces(st, new_origin);
    st.last_committed_theme_key = desired_theme_commit_key(st);

    let dragging_now = st
        .desktop_drag
        .as_ref()
        .map(|d| d.dragging)
        .unwrap_or(false)
        || st.self_drag_item_id.is_some();
    if !interactive_fast && !dragging_now && desired_bg_commit_key(st) != st.last_committed_bg_key {
        render_and_commit_bg(st);
        #[cfg(not(test))]
        render_and_commit_all_extra_bgs(st);
    }

    let bg_poll_due = !interactive_fast
        && !st.menu_open
        && st
            .last_bg_sig_poll_at
            .is_none_or(|t| t.elapsed().as_millis() >= 2000);
    if bg_poll_due {
        st.last_bg_sig_poll_at = Some(Instant::now());
        let bg = st.ensure_background().clone();
        let bg_wp = wallpaper_cache_key(&bg.wallpaper_path);
        let (net_txt, pwr_txt, time_txt) = st.status.format_tray_strings();
        let desk_sig = desktop_dir_signature(&user_desktop_dir());
        let pos_sig = desktop_positions_mtime()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let sel_sig = st.selected_desktop_id.as_deref().unwrap_or("");
        let bg_sig = format!(
            "{}|{:.2},{:.2},{:.2}|{}x{}@{}|{}|{}|{}|{}|{}|{:.2},{:.2},{:.2}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            bg_wp,
            bg.color.r,
            bg.color.g,
            bg.color.b,
            st.desktop_w,
            st.desktop_h,
            st.bg_scale,
            theme.id,
            theme.accent_color.as_str(),
            theme.is_dark as i32,
            theme.is_glass as i32,
            icon_color.as_str(),
            theme.taskbar_bg.r,
            theme.taskbar_bg.g,
            theme.taskbar_bg.b,
            st.taskbar.mode,
            st.taskbar.position,
            st.taskbar.size_px,
            st.taskbar.auto_hide as i32,
            is_trash_non_empty() as i32,
            is_live_iso() as i32,
            net_txt,
            pwr_txt,
            time_txt,
            st.status.bt_on as i32,
            st.status.bt_connected as i32,
            st.status.vol_pct,
            st.status.vol_muted as i32,
            desk_sig,
            pos_sig,
            sel_sig
        );
        if bg_sig != st.last_bg_sig && !dragging_now {
            st.last_bg_sig = bg_sig;
            if !st.clean_bg_surface.is_null() {
                render_and_commit_bg(st);
            }
        }
    }
}

pub(crate) unsafe fn render_and_commit_panel(st: &mut ShellHookState) {
    if st.panel_surface.is_null() || BES_REAL_MARSHAL_FLAGS.is_null() {
        return;
    }
    attach_rendered_panel_to_surface_ex(st, false);
    commit_panel_parent(st);
}

pub(crate) unsafe fn render_and_commit_panel_fast(st: &mut ShellHookState) {
    if st.panel_surface.is_null() || BES_REAL_MARSHAL_FLAGS.is_null() {
        return;
    }
    attach_rendered_panel_to_surface_ex(st, true);
    commit_panel_parent(st);
}

pub(crate) unsafe fn track_wl_buffer_listener(
    st: &mut ShellHookState,
    proxy: *mut c_void,
    release_fn: *mut c_void,
    data: *mut c_void,
) {
    let opt_fn = if release_fn.is_null() {
        None
    } else {
        Some(*(&release_fn as *const *mut c_void
            as *const unsafe extern "C" fn(*mut c_void, *mut c_void)))
    };

    for slot in &mut st.tracked_wl_bufs {
        if slot.proxy == proxy {
            slot.release_fn = opt_fn;
            slot.data = data;
            return;
        }
    }
    for slot in &mut st.tracked_wl_bufs {
        if slot.proxy.is_null() {
            *slot = TrackedWlBuf {
                proxy,
                release_fn: opt_fn,
                data,
                wants_release: false,
            };
            return;
        }
    }
    let idx = st.tracked_wl_buf_cursor;
    st.tracked_wl_buf_cursor = (st.tracked_wl_buf_cursor + 1) % MAX_TRACKED_WL_BUFS;
    st.tracked_wl_bufs[idx] = TrackedWlBuf {
        proxy,
        release_fn: opt_fn,
        data,
        wants_release: false,
    };
}

pub(crate) unsafe fn mark_wl_buffer_wants_release(st: &mut ShellHookState, buf: *mut c_void) {
    if buf.is_null() {
        return;
    }
    for slot in &mut st.tracked_wl_bufs {
        if slot.proxy == buf {
            slot.wants_release = true;
            return;
        }
    }
}

pub(crate) unsafe fn untrack_wl_buffer(st: &mut ShellHookState, buf: *mut c_void) {
    if buf.is_null() {
        return;
    }
    for slot in &mut st.tracked_wl_bufs {
        if slot.proxy == buf {
            *slot = TrackedWlBuf::empty();
            return;
        }
    }
}

unsafe extern "C" fn on_panel_buf_sync_done(_data: *mut c_void, cb: *mut c_void, _cb_data: u32) {
    let st = &mut *state_ptr();
    if cb == st.pending_buf_sync_cb {
        st.pending_buf_sync_cb = std::ptr::null_mut();
    }
    if !cb.is_null() {
        if let Some(d) = st.wl.proxy_destroy {
            d(cb);
        }
    }
    for i in 0..MAX_TRACKED_WL_BUFS {
        let entry = st.tracked_wl_bufs[i];
        if !entry.proxy.is_null() && entry.wants_release {
            st.tracked_wl_bufs[i].wants_release = false;
            if let Some(rfn) = entry.release_fn {
                rfn(entry.data, entry.proxy);
            }
        }
    }
}

pub(crate) unsafe fn schedule_panel_buf_release_sync(st: &mut ShellHookState) {
    let any = st
        .tracked_wl_bufs
        .iter()
        .any(|b| !b.proxy.is_null() && b.wants_release);
    if !any
        || !st.pending_buf_sync_cb.is_null()
        || st.g_display_proxy.is_null()
        || st.wl.iface_callback.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
    {
        return;
    }
    st.pending_buf_sync_cb = mf1(
        st.g_display_proxy,
        0, /* sync */
        st.wl.iface_callback,
        1,
        0,
        std::ptr::null::<c_void>(),
    );
    if !st.pending_buf_sync_cb.is_null() {
        st.buf_sync_cb_listener[0] = on_panel_buf_sync_done as *mut c_void;
        if let Some(add) = st.wl.add_listener {
            add(
                st.pending_buf_sync_cb,
                st.buf_sync_cb_listener.as_mut_ptr(),
                std::ptr::null_mut(),
            );
        }
    }
}
