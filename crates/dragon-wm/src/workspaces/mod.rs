//! Virtual desktop workspace switching and cross-workspace window movement.

mod publish;
mod slide;

pub(crate) use publish::{publish_workspace_state, publish_workspace_state_ex};
pub use slide::compute_workspace_slide_offsets;

use crate::abi::{NUM_WORKSPACES, WS_SLIDE_DURATION_MS, WS_SLIDE_FRAME_MS};
use crate::state::{
    compositor_event_loop, damage_compositor, SlideWindowItem, WmState, WorkspaceSlideAnim,
};
use crate::views::{
    capture_normal_layer_from_view, clear_keyboard_focus, dsurf_has_parent,
    ensure_normal_layer_captured, find_focused_dsurf_any_seat, hidden_layer_entry,
    is_auxiliary_chrome_window, is_workspace_window, move_view_pos_dirty, output_rect,
    pick_output_for_point, read_view_pos_safe, refresh_tracked_view,
    resolve_active_window_for_command, update_view_transform_safe,
};
use crate::windows::{publish_taskbar_windows, restore_minimized_window, schedule_retile};
use dragon_common::accent::load_active_system_accent;
use dragon_common::window_layout::WorkspaceEventKind;
use slide::{create_ws_sweep_curtain, finish_workspace_slide_anim, on_ws_slide_timer};
use std::ffi::c_void;
use std::ptr;
use std::time::Instant;

/// Target workspace navigation intent for BesOS's 4 virtual desktops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceTarget {
    Previous,
    Next,
    First,
    Last,
    Index(usize),
}

/// Computes the target workspace index (`0..num_workspaces`).
pub fn compute_target_workspace(
    current: usize,
    target: WorkspaceTarget,
    num_workspaces: usize,
) -> usize {
    let max_idx = num_workspaces.saturating_sub(1);
    let cur = current.min(max_idx);
    match target {
        WorkspaceTarget::Previous => cur.saturating_sub(1),
        WorkspaceTarget::Next => (cur + 1).min(max_idx),
        WorkspaceTarget::First => 0,
        WorkspaceTarget::Last => max_idx,
        WorkspaceTarget::Index(idx) => idx.min(max_idx),
    }
}

pub(crate) unsafe fn switch_workspace(
    st: &mut WmState,
    kbd_hint: *mut c_void,
    target: WorkspaceTarget,
    preferred_focus_dsurf: Option<usize>,
) {
    if !st.hidden_layer_ready {
        return;
    }
    // Snap any previous in-flight slide immediately so rapid taps never corrupt window positions
    if st.ws_slide.is_some() {
        finish_workspace_slide_anim(st, false);
    }

    let old_ws = st.current_workspace;
    let new_ws = compute_target_workspace(old_ws, target, NUM_WORKSPACES);
    if new_ws == old_ws {
        let dir = match target {
            WorkspaceTarget::Previous => -1,
            WorkspaceTarget::Next => 1,
            _ => 0,
        };
        // Flash the transient Workspace OSD sign at boundaries so shortcuts still feel responsive
        publish_workspace_state(st, WorkspaceEventKind::Boundary, old_ws, dir, true);
        return;
    }

    let direction = if new_ws > old_ws { 1 } else { -1 };
    let default_out = pick_output_for_point(st, 0.0, 0.0);
    let (out_x, out_y, out_w, out_h) = output_rect(default_out).unwrap_or((0, 0, 1280, 800));

    let old_ids: Vec<usize> = st
        .windows
        .iter()
        .filter(|(&dsurf, w)| w.is_visible_on(old_ws) && is_workspace_window(st, dsurf))
        .map(|(&dsurf, _)| dsurf)
        .collect();

    let mut outgoing_items: Vec<SlideWindowItem> = Vec::new();
    let hidden_entry = hidden_layer_entry(st);
    for dsurf in old_ids {
        if let Some(w) = refresh_tracked_view(st, dsurf) {
            if w.view != 0 {
                capture_normal_layer_from_view(st, w.view);
                if let Some((bx, by)) = read_view_pos_safe(w.view) {
                    outgoing_items.push(SlideWindowItem {
                        dsurf,
                        view: w.view,
                        base_x: bx,
                        base_y: by,
                    });
                } else {
                    if let Some(move_layer) = st.api.view_move_to_layer {
                        move_layer(w.view as *mut c_void, hidden_entry);
                    }
                    if let Some(entry) = st.windows.get_mut(&dsurf) {
                        entry.hidden_for_workspace = true;
                    }
                }
            }
        }
    }

    st.current_workspace = new_ws;
    st.show_desktop_active = false;

    let mut new_ids: Vec<(u64, usize)> = st
        .windows
        .iter()
        .filter(|(&dsurf, w)| {
            w.workspace == new_ws
                && !w.is_minimized_or_hidden()
                && !is_auxiliary_chrome_window(st, dsurf)
        })
        .map(|(&dsurf, w)| (w.seq, dsurf))
        .collect();
    new_ids.sort_by_key(|(seq, _)| *seq);

    let mut incoming_items: Vec<SlideWindowItem> = Vec::new();
    let mut top_dsurf = 0usize;
    let init_in_dx = (direction as f64) * (out_w as f64);

    for (_, dsurf) in new_ids {
        if let Some(w) = refresh_tracked_view(st, dsurf) {
            if w.view != 0 {
                if st.normal_layer_entry != 0 {
                    if let Some(move_layer) = st.api.view_move_to_layer {
                        move_layer(w.view as *mut c_void, st.normal_layer_entry as *mut c_void);
                    }
                }
                if let Some((bx, by)) = read_view_pos_safe(w.view) {
                    incoming_items.push(SlideWindowItem {
                        dsurf,
                        view: w.view,
                        base_x: bx,
                        base_y: by,
                    });
                    move_view_pos_dirty(st, w.view, bx + init_in_dx, by);
                }
            }
        }
        if let Some(entry) = st.windows.get_mut(&dsurf) {
            entry.hidden_for_workspace = false;
        }
        if !dsurf_has_parent(st, dsurf) {
            top_dsurf = dsurf;
        }
    }

    let focus_dsurf = preferred_focus_dsurf
        .filter(|&id| {
            st.windows
                .get(&id)
                .is_some_and(|w| w.workspace == new_ws && !w.minimized)
        })
        .unwrap_or(top_dsurf);

    // Vertical workspace boundary sweep curtains so empty desktop switches visibly slide too
    let seam_init_x = if direction >= 0 {
        (out_x + out_w) as f64
    } else {
        out_x as f64
    };
    let acc = load_active_system_accent().0.rgb_for_theme(true);
    let seam_curtain = create_ws_sweep_curtain(
        st,
        (seam_init_x, out_y as f64, 6, out_h),
        (acc.r as f32, acc.g as f32, acc.b as f32, 0.52),
    );
    let glow_curtain = create_ws_sweep_curtain(
        st,
        (seam_init_x, out_y as f64, 80, out_h),
        (acc.r as f32, acc.g as f32, acc.b as f32, 0.14),
    );

    let mut timer_src = 0usize;
    if let (Some(add_timer), Some(update_timer)) = (st.api.wl_loop_add_timer, st.api.wl_timer_update)
    {
        let ev_loop = compositor_event_loop(st);
        if !ev_loop.is_null() {
            let src = add_timer(ev_loop, on_ws_slide_timer, ptr::null_mut());
            if !src.is_null() {
                update_timer(src, WS_SLIDE_FRAME_MS);
                timer_src = src as usize;
            }
        }
    }

    st.ws_slide = Some(WorkspaceSlideAnim {
        start: Instant::now(),
        duration_ms: WS_SLIDE_DURATION_MS,
        direction,
        out_x,
        out_y,
        out_w,
        outgoing: outgoing_items,
        incoming: incoming_items,
        focus_dsurf,
        seam_curtain,
        glow_curtain,
        timer_src,
    });

    if timer_src == 0 {
        finish_workspace_slide_anim(st, true);
    } else if focus_dsurf == 0 {
        clear_keyboard_focus(st, kbd_hint);
    }

    publish_taskbar_windows(st);
    publish_workspace_state(st, WorkspaceEventKind::Switch, old_ws, direction, true);
    damage_compositor(st);
}

pub(crate) unsafe fn focus_workspace_window(
    st: &mut WmState,
    kbd_hint: *mut c_void,
    target_ws: usize,
    dsurf: usize,
) {
    let clamped_ws = target_ws.min(NUM_WORKSPACES - 1);
    if let Some(w) = st.windows.get_mut(&dsurf) {
        w.minimized = false;
        w.hidden_for_desktop = false;
        w.hidden_for_workspace = false;
        w.workspace = clamped_ws;
    }
    if clamped_ws != st.current_workspace {
        switch_workspace(st, kbd_hint, WorkspaceTarget::Index(clamped_ws), Some(dsurf));
    } else {
        restore_minimized_window(st, dsurf, kbd_hint);
    }
}

/// Moves a window (and any transient child dialogs) to `target_ws` without switching the
/// active workspace — used by drag-and-drop inside the `Ctrl+Alt+Up` Workspace Miniatures Overview.
pub(crate) unsafe fn move_window_to_workspace_silent(
    st: &mut WmState,
    kbd_hint: *mut c_void,
    dsurf: usize,
    target_ws: usize,
) {
    if dsurf == 0 || !st.windows.contains_key(&dsurf) || is_auxiliary_chrome_window(st, dsurf) {
        return;
    }
    let clamped_ws = target_ws.min(NUM_WORKSPACES - 1);
    let Some(old_ws) = st.windows.get(&dsurf).map(|w| w.workspace) else {
        return;
    };
    if old_ws == clamped_ws {
        return;
    }

    let mut move_ids: Vec<usize> = vec![dsurf];
    if let Some(get_parent) = st.api.dsurf_get_parent {
        for &cid in st.windows.keys() {
            if cid != dsurf && get_parent(cid as *mut c_void) as usize == dsurf {
                move_ids.push(cid);
            }
        }
    }

    ensure_normal_layer_captured(st, &move_ids);
    if st.normal_layer_entry == 0 {
        let vis_ids: Vec<usize> = st
            .windows
            .iter()
            .filter(|(&id, w)| w.is_visible_on(st.current_workspace) && !is_auxiliary_chrome_window(st, id))
            .map(|(&id, _)| id)
            .collect();
        ensure_normal_layer_captured(st, &vis_ids);
    }

    let leaving_current = old_ws == st.current_workspace && clamped_ws != st.current_workspace;
    let entering_current = old_ws != st.current_workspace && clamped_ws == st.current_workspace;

    for &id in &move_ids {
        if leaving_current {
            if let Some(w) = refresh_tracked_view(st, id) {
                if w.view != 0 && !w.is_minimized_or_hidden() && st.hidden_layer_ready {
                    capture_normal_layer_from_view(st, w.view);
                    let hidden_entry = hidden_layer_entry(st);
                    if let Some(move_layer) = st.api.view_move_to_layer {
                        move_layer(w.view as *mut c_void, hidden_entry);
                    }
                }
            }
            if let Some(entry) = st.windows.get_mut(&id) {
                entry.workspace = clamped_ws;
                entry.hidden_for_workspace = true;
            }
        } else if entering_current {
            let should_show = st
                .windows
                .get(&id)
                .is_some_and(|w| !w.is_minimized_or_hidden());
            if should_show && st.normal_layer_entry != 0 {
                if let Some(w) = refresh_tracked_view(st, id) {
                    if w.view != 0 {
                        if let Some(move_layer) = st.api.view_move_to_layer {
                            move_layer(w.view as *mut c_void, st.normal_layer_entry as *mut c_void);
                        }
                        update_view_transform_safe(st, w.view);
                    }
                }
            }
            if let Some(entry) = st.windows.get_mut(&id) {
                entry.workspace = clamped_ws;
                entry.hidden_for_workspace = false;
                entry.seq = st.next_seq;
                st.next_seq += 1;
            }
            if should_show && !dsurf_has_parent(st, id) {
                st.last_active_dsurf = id;
            }
        } else if let Some(entry) = st.windows.get_mut(&id) {
            entry.workspace = clamped_ws;
            entry.hidden_for_workspace = true;
        }
    }

    if leaving_current && move_ids.contains(&st.last_active_dsurf) {
        if let Some(set_act) = st.api.dsurf_set_activated {
            set_act(dsurf as *mut c_void, 0);
        }
        st.last_active_dsurf = st
            .windows
            .values()
            .filter(|w| {
                w.is_visible_on(st.current_workspace) && !is_auxiliary_chrome_window(st, w.dsurf)
            })
            .max_by_key(|w| w.seq)
            .map(|w| w.dsurf)
            .unwrap_or(0);
        let focused_now = find_focused_dsurf_any_seat(st, kbd_hint);
        if st.last_active_dsurf == 0 && focused_now != 0 && move_ids.contains(&focused_now) {
            clear_keyboard_focus(st, kbd_hint);
        }
    }

    schedule_retile(st);
    publish_taskbar_windows(st);
    publish_workspace_state(st, WorkspaceEventKind::Sync, st.current_workspace, 0, true);
    damage_compositor(st);
}

pub(crate) unsafe fn move_active_window_to_workspace(
    st: &mut WmState,
    kbd_hint: *mut c_void,
    target: WorkspaceTarget,
) {
    let dsurf = resolve_active_window_for_command(st, kbd_hint);
    if dsurf == 0 || !is_workspace_window(st, dsurf) {
        return;
    }
    let old_ws = st.current_workspace;
    let new_ws = compute_target_workspace(old_ws, target, NUM_WORKSPACES);
    if new_ws == old_ws {
        let dir = match target {
            WorkspaceTarget::Previous => -1,
            WorkspaceTarget::Next => 1,
            _ => 0,
        };
        publish_workspace_state(st, WorkspaceEventKind::Boundary, old_ws, dir, true);
        return;
    }
    if let Some(w) = refresh_tracked_view(st, dsurf) {
        capture_normal_layer_from_view(st, w.view);
    }
    if let Some(entry) = st.windows.get_mut(&dsurf) {
        entry.workspace = new_ws;
        entry.hidden_for_desktop = false;
        entry.hidden_for_workspace = false;
    }
    switch_workspace(st, kbd_hint, WorkspaceTarget::Index(new_ws), Some(dsurf));
}
