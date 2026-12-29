//! `WestonDesktopApi` surface lifecycle wrappers (`surface_added`, `surface_removed`,
//! `committed`, `resize`, `move_cb`, `maximized_requested`, `minimized_requested`).

use crate::abi::{WestonCoordSurface, WestonDesktopApi, WestonGeometry, OFF_SHSURF_VIEW};
use crate::drag::destroy_drag_curtain;
use crate::state::{
    wm_mut, TrackedWindow, WmState, IN_API_MOVE_DSURF, IN_API_RESIZE_DSURF,
};
use crate::switcher::{cancel_window_switcher, publish_switcher_state};
use crate::views::{
    capture_normal_layer_from_view, compute_output_work_area_for_zone, dsurf_geometry,
    dsurf_has_parent, dsurf_title_str, focused_user_dsurf, is_auxiliary_chrome_window,
    is_tileable_window, move_view_pos_dirty, read_view_pos_safe, resolve_window_output,
    update_view_transform_safe,
};
use crate::windows::{
    fnv1a_hash_str, minimize_window, publish_taskbar_windows, restore_window_floating,
    schedule_retile, should_publish_on_commit,
};
use dragon_common::window_layout::{
    compute_anchor_rect, compute_clamped_window_pos, effective_anchor_gap, AnchorZone, WmRect,
};
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::Ordering;

pub(crate) fn install_desktop_api_hooks(st: &mut WmState, orig: WestonDesktopApi) {
    st.real_desktop_api = Some(orig);
    st.hooked_desktop_api = orig;
    st.hooked_desktop_api.surface_added = Some(wrapped_surface_added);
    st.hooked_desktop_api.surface_removed = Some(wrapped_surface_removed);
    st.hooked_desktop_api.committed = Some(wrapped_committed);
    st.hooked_desktop_api.move_cb = Some(wrapped_move_cb);
    st.hooked_desktop_api.resize = Some(wrapped_resize_cb);
    st.hooked_desktop_api.maximized_requested = Some(wrapped_maximized_requested);
    st.hooked_desktop_api.minimized_requested = Some(wrapped_minimized_requested);
}

unsafe extern "C" fn wrapped_surface_added(dsurf: *mut c_void, user_data: *mut c_void) {
    let real_added = { wm_mut().real_desktop_api.and_then(|a| a.surface_added) };
    if let Some(real_added) = real_added {
        real_added(dsurf, user_data);
    }
    let st = wm_mut();
    let shsurf = st
        .api
        .dsurf_get_user_data
        .map(|f| f(dsurf))
        .unwrap_or(ptr::null_mut()) as usize;
    let view = if shsurf != 0 {
        ptr::read_unaligned((shsurf as *const u8).add(OFF_SHSURF_VIEW) as *const usize)
    } else {
        0
    };
    let seq = st.next_seq;
    st.next_seq += 1;
    let key = dsurf as usize;
    let parent_ws = st
        .api
        .dsurf_get_parent
        .map(|f| f(dsurf) as usize)
        .filter(|&p| p != 0)
        .and_then(|p| st.windows.get(&p).map(|w| w.workspace))
        .unwrap_or(st.current_workspace);
    st.windows.insert(
        key,
        TrackedWindow {
            dsurf: key,
            shsurf,
            view,
            anchor: None,
            tiled: false,
            float_size: None,
            target_rect: None,
            target_work: None,
            last_geom: WestonGeometry::default(),
            last_title_hash: 0,
            inferred_min_w: 0,
            inferred_min_h: 0,
            pending_commits_left: 0,
            first_mapped: false,
            created_seq: seq,
            seq,
            workspace: parent_ws,
            minimized: false,
            hidden_for_desktop: false,
            hidden_for_workspace: false,
        },
    );
    if shsurf != 0 {
        st.shsurf_to_dsurf.insert(shsurf, key);
    }
    if !is_auxiliary_chrome_window(st, key) {
        st.last_active_dsurf = key;
        publish_taskbar_windows(st);
    }
}

unsafe extern "C" fn wrapped_surface_removed(dsurf: *mut c_void, user_data: *mut c_void) {
    let key = dsurf as usize;
    let (is_aux, real_removed) = {
        let st = wm_mut();
        let is_aux = is_auxiliary_chrome_window(st, key);
        if st.drag.as_ref().is_some_and(|d| d.dsurf == key) {
            destroy_drag_curtain(st);
            st.drag = None;
        }
        if let Some(ref mut anim) = st.ws_slide {
            anim.outgoing.retain(|item| item.dsurf != key);
            anim.incoming.retain(|item| item.dsurf != key);
            if anim.focus_dsurf == key {
                anim.focus_dsurf = 0;
            }
        }
        if let Some(old) = st.windows.remove(&key) {
            if old.shsurf != 0 {
                st.shsurf_to_dsurf.remove(&old.shsurf);
            }
        }
        if st.switcher.active {
            if let Some(pos) = st.switcher.ordered_dsurfs.iter().position(|&id| id == key) {
                st.switcher.ordered_dsurfs.remove(pos);
                if st.switcher.original_dsurf == key {
                    st.switcher.original_dsurf = 0;
                }
                if st.switcher.ordered_dsurfs.is_empty() {
                    cancel_window_switcher(st);
                } else {
                    if st.switcher.selected_idx >= st.switcher.ordered_dsurfs.len() {
                        st.switcher.selected_idx = st.switcher.ordered_dsurfs.len() - 1;
                    }
                    publish_switcher_state(st, true);
                }
            }
        }
        if st.last_active_dsurf == key {
            st.last_active_dsurf = st
                .windows
                .values()
                .filter(|w| {
                    !w.is_minimized_or_hidden()
                        && !w.hidden_for_workspace
                        && !is_auxiliary_chrome_window(st, w.dsurf)
                })
                .max_by_key(|w| w.seq)
                .map(|w| w.dsurf)
                .unwrap_or(0);
        }
        (is_aux, st.real_desktop_api.and_then(|a| a.surface_removed))
    };
    if let Some(real_removed) = real_removed {
        real_removed(dsurf, user_data);
    }
    if !is_aux {
        let st = wm_mut();
        schedule_retile(st);
        publish_taskbar_windows(st);
    }
}

unsafe extern "C" fn wrapped_committed(
    dsurf: *mut c_void,
    buf_offset: WestonCoordSurface,
    user_data: *mut c_void,
) {
    let real_committed = { wm_mut().real_desktop_api.and_then(|a| a.committed) };
    if let Some(real_committed) = real_committed {
        real_committed(dsurf, buf_offset, user_data);
    }
    let st = wm_mut();
    let key = dsurf as usize;
    let is_aux = is_auxiliary_chrome_window(st, key);
    if is_aux {
        return;
    }
    let is_top_level = !dsurf_has_parent(st, key);
    let geom = dsurf_geometry(st, key);
    let tileable_now = is_tileable_window(st, key);
    let is_dragging = st.drag.as_ref().is_some_and(|d| d.dsurf == key);
    let is_resizing = st
        .api
        .dsurf_get_resizing
        .is_some_and(|f| f(dsurf) != 0);
    let slide_active = st.ws_slide.is_some();
    let has_buf_offset = buf_offset.x.abs() > 0.5 || buf_offset.y.abs() > 0.5;
    let title_hash = dsurf_title_str(st, key).map(fnv1a_hash_str).unwrap_or(0);

    let mut just_mapped = false;
    let mut geom_changed_flag = false;
    let mut title_changed_flag = false;
    let mut need_retile = false;
    let mut align_view: Option<(usize, WmRect, WmRect, Option<AnchorZone>)> = None;
    let mut capture_layer_view: usize = 0;
    let mut committed_view: usize = 0;

    if let Some(win) = st.windows.get_mut(&key) {
        if win.view == 0 && win.shsurf != 0 {
            win.view =
                ptr::read_unaligned((win.shsurf as *const u8).add(OFF_SHSURF_VIEW) as *const usize);
        }
        committed_view = win.view;
        if tileable_now
            && win.view != 0
            && !win.is_minimized_or_hidden()
            && !win.hidden_for_workspace
        {
            capture_layer_view = win.view;
        }
        if !win.first_mapped && is_top_level && tileable_now && geom.width > 0 && geom.height > 0 {
            win.first_mapped = true;
            just_mapped = true;
            win.float_size.get_or_insert((geom.width, geom.height));
            if st.cfg.auto_tile {
                need_retile = true;
            }
        }
        let geom_changed = geom != win.last_geom;
        geom_changed_flag = geom_changed;
        if title_hash != win.last_title_hash {
            win.last_title_hash = title_hash;
            title_changed_flag = true;
        }
        let can_align = win.view != 0
            && !win.is_minimized_or_hidden()
            && !win.hidden_for_workspace
            && !is_dragging
            && !is_resizing
            && !slide_active
            && (win.anchor.is_some() || win.tiled);
        if can_align {
            if let (Some(rect), Some(work)) = (win.target_rect, win.target_work) {
                let (exp_vis_x, exp_vis_y) =
                    compute_clamped_window_pos(rect, work, win.anchor, geom.width, geom.height);
                let exp_vx = (exp_vis_x - geom.x) as f64;
                let exp_vy = (exp_vis_y - geom.y) as f64;
                let pos_drifted = read_view_pos_safe(win.view).is_some_and(|(vx, vy)| {
                    (vx - exp_vx).abs() > 1.0 || (vy - exp_vy).abs() > 1.0
                });
                let needs_align =
                    win.pending_commits_left > 0 || geom_changed || has_buf_offset || pos_drifted;
                if needs_align {
                    align_view = Some((win.view, rect, work, win.anchor));
                }
                if win.pending_commits_left > 0 {
                    win.pending_commits_left -= 1;
                }
            }
        }
        win.last_geom = geom;
    }

    if capture_layer_view != 0 && st.normal_layer_entry == 0 {
        capture_normal_layer_from_view(st, capture_layer_view);
    }

    let did_align = align_view.is_some();
    if let Some((view, saved_rect, saved_work, zone)) = align_view {
        // Refresh live output work area for anchored windows so display scale/resolution
        // changes keep right-anchored windows clamped flush to the current monitor edge.
        let (eff_rect, eff_work) = if let Some(z) = zone {
            let out = resolve_window_output(st, key);
            if let Some((_, live_work)) = compute_output_work_area_for_zone(st, out, Some(z)) {
                let gap = effective_anchor_gap(z, st.cfg.tile_gap);
                let live_rect = compute_anchor_rect(z, live_work, gap);
                if let Some(win) = st.windows.get_mut(&key) {
                    win.target_rect = Some(live_rect);
                    win.target_work = Some(live_work);
                }
                (live_rect, live_work)
            } else {
                (saved_rect, saved_work)
            }
        } else {
            (saved_rect, saved_work)
        };
        let (vis_x, vis_y) =
            compute_clamped_window_pos(eff_rect, eff_work, zone, geom.width, geom.height);
        move_view_pos_dirty(st, view, (vis_x - geom.x) as f64, (vis_y - geom.y) as f64);
    } else if committed_view != 0 {
        update_view_transform_safe(st, committed_view);
    }
    if need_retile {
        schedule_retile(st);
    }
    let focus_changed = focused_user_dsurf(st, ptr::null_mut()) != st.last_published_focus_dsurf;
    let publish_geom = geom_changed_flag && !is_resizing && !is_dragging;
    if should_publish_on_commit(
        is_aux,
        just_mapped,
        publish_geom,
        did_align,
        title_changed_flag,
        focus_changed,
    ) {
        publish_taskbar_windows(st);
    }
}

unsafe extern "C" fn wrapped_resize_cb(
    dsurf: *mut c_void,
    seat: *mut c_void,
    serial: u32,
    edges: u32,
    user_data: *mut c_void,
) {
    let key = dsurf as usize;
    let real_resize = {
        let st = wm_mut();
        // Manual interactive edge/corner resize exits anchored/tiled alignment so user sizing is never fought.
        let mut view = 0usize;
        if let Some(entry) = st.windows.get_mut(&key) {
            entry.clear_tiling();
            view = entry.view;
        }
        if view != 0 {
            update_view_transform_safe(st, view);
        }
        st.real_desktop_api.and_then(|a| a.resize)
    };
    IN_API_RESIZE_DSURF.store(key, Ordering::Release);
    if let Some(real_resize) = real_resize {
        real_resize(dsurf, seat, serial, edges, user_data);
    }
    IN_API_RESIZE_DSURF.store(0, Ordering::Release);
    let st = wm_mut();
    if let Some(view) = st.windows.get(&key).map(|w| w.view).filter(|&v| v != 0) {
        update_view_transform_safe(st, view);
    }
}

unsafe extern "C" fn wrapped_move_cb(
    dsurf: *mut c_void,
    seat: *mut c_void,
    serial: u32,
    user_data: *mut c_void,
) {
    let key = dsurf as usize;
    let real_move = {
        let st = wm_mut();
        // Allow dragging even if natively maximized via titlebar button by unmaximizing cleanly first.
        if st.api.dsurf_get_maximized.is_some_and(|f| f(dsurf) != 0) {
            restore_window_floating(st, key, false);
            if st.api.dsurf_get_maximized.is_some_and(|f| f(dsurf) != 0) {
                if let Some(set_max) = st.api.dsurf_set_maximized {
                    set_max(dsurf, 0);
                }
            }
        }
        if let Some(view) = st.windows.get(&key).map(|w| w.view).filter(|&v| v != 0) {
            update_view_transform_safe(st, view);
        }
        st.last_active_dsurf = key;
        st.real_desktop_api.and_then(|a| a.move_cb)
    };
    IN_API_MOVE_DSURF.store(key, Ordering::Release);
    if let Some(real_move) = real_move {
        real_move(dsurf, seat, serial, user_data);
    }
    IN_API_MOVE_DSURF.store(0, Ordering::Release);
    let st = wm_mut();
    if let Some(view) = st.windows.get(&key).map(|w| w.view).filter(|&v| v != 0) {
        update_view_transform_safe(st, view);
    }
}

unsafe extern "C" fn wrapped_maximized_requested(
    dsurf: *mut c_void,
    maximized: u8,
    user_data: *mut c_void,
) {
    let key = dsurf as usize;
    let real_max = {
        let st = wm_mut();
        if let Some(entry) = st.windows.get_mut(&key) {
            entry.clear_tiling();
            if maximized != 0 {
                entry.anchor = Some(AnchorZone::Maximize);
            }
        }
        st.real_desktop_api.and_then(|a| a.maximized_requested)
    };
    if let Some(real_max) = real_max {
        real_max(dsurf, maximized, user_data);
    }
    let st = wm_mut();
    if maximized != 0 {
        // Align natively maximized windows flush against the auto-docked panel edge.
        let out = resolve_window_output(st, key);
        if let Some((_, work)) = compute_output_work_area_for_zone(st, out, Some(AnchorZone::Maximize)) {
            if let Some(entry) = st.windows.get_mut(&key) {
                entry.target_rect = Some(work);
                entry.target_work = Some(work);
                entry.pending_commits_left = 16;
            }
            if let Some(set_size) = st.api.dsurf_set_size {
                set_size(dsurf, work.width.max(120), work.height.max(96));
            }
        }
    } else if st.cfg.auto_tile {
        schedule_retile(st);
    }
    publish_taskbar_windows(st);
}

unsafe extern "C" fn wrapped_minimized_requested(dsurf: *mut c_void, _user_data: *mut c_void) {
    let st = wm_mut();
    minimize_window(st, dsurf as usize, ptr::null_mut());
}
