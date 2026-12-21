//! High-level window operations (float, minimize/restore, show desktop, maximize, taskbar publish).

use crate::state::{
    atomic_write_file, compositor_event_loop, damage_compositor, signal_desktop_shell, wm_mut,
    WmState,
};
use crate::tiling::{anchor_window_on_output, tile_all_windows};
use crate::views::{
    capture_normal_layer_from_view, clear_keyboard_focus, compute_output_work_area, dsurf_geometry,
    dsurf_has_parent, dsurf_title_str, find_focused_dsurf_from_keyboard, focused_user_dsurf,
    hidden_layer_entry, is_auxiliary_chrome_window, is_surface_mapped_with_content,
    is_tileable_window, move_view_pos_dirty, raise_and_focus_window, refresh_tracked_view,
    resolve_active_window_for_command, resolve_window_display_meta, resolve_window_output,
};
use crate::workspaces::publish_workspace_state_ex;
use dragon_common::sys::SIGUSR1;
use dragon_common::window_layout::{
    serialize_taskbar_windows, taskbar_windows_path, AnchorZone, TaskbarWindowEntry,
    WorkspaceEventKind,
};
use std::ffi::c_void;
use std::ptr;

pub(crate) unsafe fn restore_window_floating(
    st: &mut WmState,
    dsurf: usize,
    center_on_output: bool,
) {
    let Some(win) = refresh_tracked_view(st, dsurf) else {
        return;
    };
    let dsurf_ptr = dsurf as *mut c_void;
    if let (Some(get_max), Some(set_max)) = (st.api.dsurf_get_maximized, st.api.dsurf_set_maximized)
    {
        if get_max(dsurf_ptr) != 0 {
            if let Some(real_max) = st.real_desktop_api.and_then(|a| a.maximized_requested) {
                if st.shell_user_data != 0 {
                    real_max(dsurf_ptr, 0, st.shell_user_data as *mut c_void);
                }
            }
            set_max(dsurf_ptr, 0);
        }
    }

    let (fw, fh) = win.float_size.unwrap_or((860, 560));
    if let Some(entry) = st.windows.get_mut(&dsurf) {
        entry.clear_tiling();
    }
    if let Some(set_size) = st.api.dsurf_set_size {
        set_size(dsurf_ptr, fw.max(200), fh.max(150));
    }
    if center_on_output && win.view != 0 {
        let out = resolve_window_output(st, dsurf);
        if let Some((_, work)) = compute_output_work_area(st, out) {
            let geom = dsurf_geometry(st, dsurf);
            let cx = work.x + (work.width - fw).max(0) / 2 - geom.x;
            let cy = work.y + (work.height - fh).max(0) / 2 - geom.y;
            move_view_pos_dirty(st, win.view, cx as f64, cy as f64);
        }
    }
    publish_taskbar_windows(st);
}

pub(crate) unsafe fn anchor_window(st: &mut WmState, dsurf: usize, zone: AnchorZone) {
    anchor_window_on_output(st, dsurf, zone, ptr::null_mut());
}

extern "C" fn idle_retile_cb(_data: *mut c_void) {
    unsafe {
        let st = wm_mut();
        st.retile_pending = false;
        if st.cfg.auto_tile {
            tile_all_windows(st);
        }
    }
}

pub(crate) unsafe fn schedule_retile(st: &mut WmState) {
    if !st.cfg.auto_tile || st.retile_pending {
        return;
    }
    if let Some(add_idle) = st.api.wl_loop_add_idle {
        let ev_loop = compositor_event_loop(st);
        if !ev_loop.is_null() {
            st.retile_pending = true;
            add_idle(ev_loop, idle_retile_cb, ptr::null_mut());
        }
    }
}

/// Lightweight allocation-free FNV-1a hash used to detect window title changes in `wrapped_committed`.
pub fn fnv1a_hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Returns `true` only when a surface commit changed taskbar- or workspace-visible state,
/// preventing idle cursor blinks and chart redraws across many windows from triggering O(N) publishes.
pub fn should_publish_on_commit(
    is_aux: bool,
    just_mapped: bool,
    geom_changed: bool,
    aligned: bool,
    title_changed: bool,
    focus_changed: bool,
) -> bool {
    !is_aux && (just_mapped || geom_changed || aligned || title_changed || focus_changed)
}

/// Atomically publishes current workspace open & minimized windows for the taskbar/dock
/// and signals `weston-desktop-shell` (`SIGUSR1`) whenever the list or focus state changes.
pub(crate) unsafe fn publish_taskbar_windows(st: &mut WmState) {
    let focused_dsurf = focused_user_dsurf(st, ptr::null_mut());
    let mut rows: Vec<(u64, TaskbarWindowEntry)> = Vec::new();

    for (&dsurf, w) in &st.windows {
        if w.workspace != st.current_workspace || w.hidden_for_workspace {
            continue;
        }
        if is_auxiliary_chrome_window(st, dsurf) || dsurf_has_parent(st, dsurf) {
            continue;
        }
        let is_min_or_hidden = w.is_minimized_or_hidden();
        if !is_min_or_hidden && !is_surface_mapped_with_content(st, dsurf) {
            continue;
        }

        let (app_id, title, icon_stem) = resolve_window_display_meta(st, dsurf);
        let active = !is_min_or_hidden
            && (dsurf == focused_dsurf
                || (focused_dsurf == 0 && dsurf == st.last_active_dsurf));
        let maximized = !is_min_or_hidden
            && (matches!(w.anchor, Some(AnchorZone::Maximize))
                || st
                    .api
                    .dsurf_get_maximized
                    .is_some_and(|f| f(dsurf as *mut c_void) != 0));

        rows.push((
            w.created_seq,
            TaskbarWindowEntry {
                dsurf_id: dsurf,
                title,
                app_id,
                icon_stem,
                minimized: is_min_or_hidden,
                active,
                maximized,
                workspace: w.workspace,
            },
        ));
    }

    rows.sort_by_key(|(cseq, _)| *cseq);
    let entries: Vec<TaskbarWindowEntry> = rows.into_iter().map(|(_, e)| e).collect();
    st.last_published_focus_dsurf = focused_dsurf;
    let payload = serialize_taskbar_windows(&entries);
    let mut sent_sigusr1 = false;
    if payload != st.last_published_windows {
        let path = taskbar_windows_path();
        if atomic_write_file(&path, "tsv.tmp", payload.as_bytes()) {
            st.last_published_windows = payload;
            sent_sigusr1 = signal_desktop_shell(st, SIGUSR1);
        }
    }
    publish_workspace_state_ex(
        st,
        WorkspaceEventKind::Sync,
        st.current_workspace,
        0,
        false,
        sent_sigusr1,
    );
}

pub(crate) unsafe fn minimize_window(st: &mut WmState, dsurf: usize, kbd_hint: *mut c_void) {
    if !st.hidden_layer_ready || !st.windows.contains_key(&dsurf) {
        return;
    }
    if is_auxiliary_chrome_window(st, dsurf) {
        return;
    }
    let Some(win) = refresh_tracked_view(st, dsurf) else {
        return;
    };
    if win.view != 0 {
        capture_normal_layer_from_view(st, win.view);
        let hidden_entry = hidden_layer_entry(st);
        if !hidden_entry.is_null() {
            if let Some(move_layer) = st.api.view_move_to_layer {
                move_layer(win.view as *mut c_void, hidden_entry);
            }
        }
    }
    if let Some(set_act) = st.api.dsurf_set_activated {
        set_act(dsurf as *mut c_void, 0);
    }
    if let Some(entry) = st.windows.get_mut(&dsurf) {
        entry.minimized = true;
    }
    let next_focus = st
        .windows
        .values()
        .filter(|w| {
            w.dsurf != dsurf
                && w.is_visible_on(st.current_workspace)
                && !is_auxiliary_chrome_window(st, w.dsurf)
        })
        .max_by_key(|w| w.seq)
        .map(|w| w.dsurf)
        .unwrap_or(0);
    if next_focus != 0 {
        raise_and_focus_window(st, next_focus, kbd_hint);
    } else {
        st.last_active_dsurf = 0;
        clear_keyboard_focus(st, kbd_hint);
    }
    damage_compositor(st);
    schedule_retile(st);
    publish_taskbar_windows(st);
}

pub(crate) unsafe fn restore_minimized_window(
    st: &mut WmState,
    dsurf: usize,
    kbd_hint: *mut c_void,
) {
    let Some(w) = st.windows.get_mut(&dsurf) else {
        return;
    };
    w.minimized = false;
    w.hidden_for_desktop = false;
    w.hidden_for_workspace = false;
    if w.workspace != st.current_workspace {
        w.workspace = st.current_workspace;
    }
    st.show_desktop_active = false;
    raise_and_focus_window(st, dsurf, kbd_hint);
    if let Some(set_act) = st.api.dsurf_set_activated {
        set_act(dsurf as *mut c_void, 1);
    }
    schedule_retile(st);
    publish_taskbar_windows(st);
}

pub(crate) unsafe fn activate_or_restore_window(
    st: &mut WmState,
    dsurf: usize,
    kbd_hint: *mut c_void,
) {
    let is_min = st
        .windows
        .get(&dsurf)
        .is_some_and(crate::state::TrackedWindow::is_minimized_or_hidden);
    if is_min {
        restore_minimized_window(st, dsurf, kbd_hint);
    } else {
        raise_and_focus_window(st, dsurf, kbd_hint);
        publish_taskbar_windows(st);
    }
}

pub(crate) unsafe fn toggle_taskbar_window(
    st: &mut WmState,
    dsurf: usize,
    kbd_hint: *mut c_void,
) {
    let Some(win) = st.windows.get(&dsurf).copied() else {
        return;
    };
    if win.is_minimized_or_hidden() {
        restore_minimized_window(st, dsurf, kbd_hint);
        return;
    }
    let focused = focused_user_dsurf(st, kbd_hint);
    let is_active = dsurf == focused || (focused == 0 && dsurf == st.last_active_dsurf);
    if is_active {
        minimize_window(st, dsurf, kbd_hint);
    } else {
        restore_minimized_window(st, dsurf, kbd_hint);
    }
}

unsafe fn resolve_non_lock_active_window(st: &WmState, kbd_hint: *mut c_void) -> usize {
    let mut target = find_focused_dsurf_from_keyboard(st, kbd_hint);
    if target == 0 {
        target = resolve_active_window_for_command(st, kbd_hint);
    }
    if target == 0 || dsurf_title_str(st, target) == Some("BesOS Lock Screen") {
        0
    } else {
        target
    }
}

pub(crate) unsafe fn minimize_active_window(st: &mut WmState, kbd_hint: *mut c_void) {
    let target = resolve_non_lock_active_window(st, kbd_hint);
    if target != 0 {
        minimize_window(st, target, kbd_hint);
    }
}

pub(crate) unsafe fn close_active_window(st: &mut WmState, kbd_hint: *mut c_void) {
    let target = resolve_non_lock_active_window(st, kbd_hint);
    if target != 0 {
        if let Some(close_fn) = st.api.dsurf_close {
            close_fn(target as *mut c_void);
        }
    }
}

pub(crate) unsafe fn toggle_show_desktop(st: &mut WmState, kbd_hint: *mut c_void) {
    if !st.hidden_layer_ready {
        return;
    }
    let visible_ids: Vec<usize> = st
        .windows
        .iter()
        .filter(|(&dsurf, w)| {
            w.is_visible_on(st.current_workspace) && is_tileable_window(st, dsurf)
        })
        .map(|(&dsurf, _)| dsurf)
        .collect();

    if !visible_ids.is_empty() {
        let hidden_entry = hidden_layer_entry(st);
        for dsurf in visible_ids {
            if let Some(w) = refresh_tracked_view(st, dsurf) {
                if w.view != 0 {
                    capture_normal_layer_from_view(st, w.view);
                    if let Some(move_layer) = st.api.view_move_to_layer {
                        move_layer(w.view as *mut c_void, hidden_entry);
                    }
                }
            }
            if let Some(entry) = st.windows.get_mut(&dsurf) {
                entry.hidden_for_desktop = true;
            }
        }
        st.show_desktop_active = true;
        clear_keyboard_focus(st, kbd_hint);
    } else if st.normal_layer_entry != 0 {
        let mut restore_ids: Vec<(u64, usize)> = st
            .windows
            .iter()
            .filter(|(_, w)| w.workspace == st.current_workspace && w.hidden_for_desktop)
            .map(|(&dsurf, w)| (w.seq, dsurf))
            .collect();
        restore_ids.sort_by_key(|(seq, _)| *seq);
        let mut top_dsurf = 0usize;
        for (_, dsurf) in restore_ids {
            if let Some(w) = refresh_tracked_view(st, dsurf) {
                if w.view != 0 {
                    if let Some(move_layer) = st.api.view_move_to_layer {
                        move_layer(w.view as *mut c_void, st.normal_layer_entry as *mut c_void);
                    }
                }
            }
            if let Some(entry) = st.windows.get_mut(&dsurf) {
                entry.hidden_for_desktop = false;
            }
            top_dsurf = dsurf;
        }
        st.show_desktop_active = false;
        if top_dsurf != 0 {
            raise_and_focus_window(st, top_dsurf, kbd_hint);
        }
    }

    damage_compositor(st);
    publish_taskbar_windows(st);
}

pub(crate) unsafe fn toggle_maximize_active(st: &mut WmState, kbd_hint: *mut c_void) {
    let dsurf = resolve_active_window_for_command(st, kbd_hint);
    if dsurf == 0 {
        return;
    }
    let is_max = st
        .windows
        .get(&dsurf)
        .is_some_and(|w| matches!(w.anchor, Some(AnchorZone::Maximize)))
        || st
            .api
            .dsurf_get_maximized
            .is_some_and(|f| f(dsurf as *mut c_void) != 0);
    if is_max {
        restore_window_floating(st, dsurf, true);
    } else {
        anchor_window(st, dsurf, AnchorZone::Maximize);
    }
}
