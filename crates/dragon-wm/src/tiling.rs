//! Compositor Window Anchoring, Adaptive Min-Size-Aware Tiling & Post-Tile Convergence
//! (`tiling.rs`, module of `libbesos-wm.so`).

use crate::state::{compositor_event_loop, damage_compositor, wm_mut, WmState};
use crate::views::{
    compute_output_work_area_for_zone, dsurf_geometry, is_tileable_window, move_view_pos_dirty,
    pick_output_for_point, read_view_pos_safe, refresh_tracked_view, resolve_window_output,
};
use crate::windows::publish_taskbar_windows;
use dragon_common::tiling_solver::{
    compute_adaptive_tile_rects, compute_paired_anchor_rect, WindowMinSize,
};
use dragon_common::window_layout::{
    compute_anchor_rect, compute_clamped_window_pos, effective_anchor_gap, AnchorZone, WmRect,
};
use std::ffi::{c_int, c_void};
use std::ptr;

const TILE_VERIFY_DELAY_MS: c_int = 160;
const MAX_TILE_REBALANCE_PASSES: u8 = 2;

/// Queries the effective minimum `(width, height)` for a tracked window, combining
/// `weston_desktop_surface_get_min_size()` with dynamically observed shrink floors.
pub(crate) unsafe fn query_window_min_size(st: &WmState, dsurf: usize) -> WindowMinSize {
    let mut min_w = 120i32;
    let mut min_h = 96i32;

    if let Some(get_min) = st.api.dsurf_get_min_size {
        let sz = get_min(dsurf as *mut c_void);
        if sz.width > 0 && sz.width <= 4096 {
            min_w = min_w.max(sz.width);
        }
        if sz.height > 0 && sz.height <= 4096 {
            min_h = min_h.max(sz.height);
        }
    }
    if let Some(w) = st.windows.get(&dsurf) {
        if w.inferred_min_w > 0 {
            min_w = min_w.max(w.inferred_min_w);
        }
        if w.inferred_min_h > 0 {
            min_h = min_h.max(w.inferred_min_h);
        }
    }
    WindowMinSize::new(min_w, min_h)
}

/// Applies a target rectangle `(x, y, width, height)` to a tracked window, cleanly clearing
/// `desktop-shell.so` maximize/fullscreen state first so Weston never fights tiled placement.
pub(crate) unsafe fn apply_rect_to_window(
    st: &mut WmState,
    dsurf: usize,
    rect: WmRect,
    work: WmRect,
    zone: Option<AnchorZone>,
    is_tiled: bool,
) {
    let Some(win) = refresh_tracked_view(st, dsurf) else {
        return;
    };
    let dsurf_ptr = dsurf as *mut c_void;

    let want_maximized = matches!(zone, Some(AnchorZone::Maximize));
    if let (Some(get_max), Some(set_max)) = (st.api.dsurf_get_maximized, st.api.dsurf_set_maximized)
    {
        let cur_max = get_max(dsurf_ptr) != 0;
        if cur_max != want_maximized {
            if cur_max && !want_maximized {
                // Inform Weston's desktop-shell so its internal `shsurf->state.maximized` clears
                // instead of snapping the window back to `(0, 0)` on the next client commit.
                if let Some(real_max) = st.real_desktop_api.and_then(|a| a.maximized_requested) {
                    if st.shell_user_data != 0 {
                        real_max(dsurf_ptr, 0, st.shell_user_data as *mut c_void);
                    }
                }
            }
            set_max(dsurf_ptr, if want_maximized { 1 } else { 0 });
        }
    }
    if let (Some(get_fs), Some(set_fs)) = (st.api.dsurf_get_fullscreen, st.api.dsurf_set_fullscreen)
    {
        if get_fs(dsurf_ptr) != 0 {
            set_fs(dsurf_ptr, 0);
        }
    }

    let geom = dsurf_geometry(st, dsurf);
    if let Some(entry) = st.windows.get_mut(&dsurf) {
        if entry.anchor.is_none() && !entry.tiled && geom.width > 0 && geom.height > 0 {
            entry.float_size = Some((geom.width, geom.height));
        }
        entry.anchor = zone;
        entry.tiled = is_tiled;
        entry.target_rect = Some(rect);
        entry.target_work = Some(work);
        entry.last_geom = geom;
        entry.pending_commits_left = 24;
    }

    if let Some(set_size) = st.api.dsurf_set_size {
        set_size(dsurf_ptr, rect.width.max(120), rect.height.max(96));
    }

    if win.view != 0 {
        let (vis_x, vis_y) = compute_clamped_window_pos(rect, work, zone, geom.width, geom.height);
        move_view_pos_dirty(st, win.view, (vis_x - geom.x) as f64, (vis_y - geom.y) as f64);
    }
    damage_compositor(st);
}

/// Inspects visible opposite-side anchored windows on the same workspace to determine if a
/// neighboring window already extends past the work-area midpoint.
unsafe fn find_opposite_anchored_edge(
    st: &WmState,
    self_dsurf: usize,
    zone: AnchorZone,
    gap: i32,
) -> Option<i32> {
    let opp_zone = match zone {
        AnchorZone::Left => AnchorZone::Right,
        AnchorZone::Right => AnchorZone::Left,
        AnchorZone::Top => AnchorZone::Bottom,
        AnchorZone::Bottom => AnchorZone::Top,
        _ => return None,
    };
    let mut best_edge: Option<i32> = None;
    for (&id, w) in &st.windows {
        if id == self_dsurf
            || !w.is_visible_on(st.current_workspace)
            || w.anchor != Some(opp_zone)
            || w.view == 0
        {
            continue;
        }
        let Some((vx, vy)) = read_view_pos_safe(w.view) else {
            continue;
        };
        let geom = dsurf_geometry(st, id);
        if geom.width <= 0 || geom.height <= 0 {
            continue;
        }
        let vis_x = vx.round() as i32 + geom.x;
        let vis_y = vy.round() as i32 + geom.y;
        let candidate = match zone {
            AnchorZone::Right => vis_x + geom.width + gap,
            AnchorZone::Left => vis_x - gap,
            AnchorZone::Bottom => vis_y + geom.height + gap,
            AnchorZone::Top => vis_y - gap,
            _ => continue,
        };
        best_edge = Some(match (zone, best_edge) {
            (AnchorZone::Right | AnchorZone::Bottom, Some(prev)) => prev.max(candidate),
            (AnchorZone::Left | AnchorZone::Top, Some(prev)) => prev.min(candidate),
            (_, None) => candidate,
            _ => candidate,
        });
    }
    best_edge
}

/// Anchors a window to an edge, corner, or full work area, yielding cleanly to any wide
/// opposite-side anchored neighbor when space allows so snapped halves do not overlap.
pub(crate) unsafe fn anchor_window_on_output(
    st: &mut WmState,
    dsurf: usize,
    zone: AnchorZone,
    output_override: *mut c_void,
) {
    let out = if !output_override.is_null() {
        output_override
    } else {
        resolve_window_output(st, dsurf)
    };
    let Some((_, work)) = compute_output_work_area_for_zone(st, out, Some(zone)) else {
        return;
    };
    let gap = effective_anchor_gap(zone, st.cfg.tile_gap);
    let own_min = query_window_min_size(st, dsurf);
    let opp_edge = find_opposite_anchored_edge(st, dsurf, zone, gap);
    let rect = if opp_edge.is_some() {
        compute_paired_anchor_rect(zone, work, gap, opp_edge, own_min)
    } else {
        compute_anchor_rect(zone, work, gap)
    };
    apply_rect_to_window(st, dsurf, rect, work, Some(zone), false);
    if let Some(entry) = st.windows.get_mut(&dsurf) {
        entry.seq = st.next_seq;
        st.next_seq += 1;
    }
    st.last_active_dsurf = dsurf;
    publish_taskbar_windows(st);
}

/// Arms or resets the single-shot 160 ms post-tile verification & rebalance timer.
unsafe fn arm_tile_verify_timer(st: &mut WmState) {
    if st.tile_verify_timer != 0 {
        if let Some(update) = st.api.wl_timer_update {
            update(st.tile_verify_timer as *mut c_void, TILE_VERIFY_DELAY_MS);
            return;
        }
    }
    if let (Some(add_timer), Some(update)) = (st.api.wl_loop_add_timer, st.api.wl_timer_update) {
        let ev_loop = compositor_event_loop(st);
        if !ev_loop.is_null() {
            let src = add_timer(ev_loop, on_tile_verify_timer, ptr::null_mut());
            if !src.is_null() {
                st.tile_verify_timer = src as usize;
                update(src, TILE_VERIFY_DELAY_MS);
            }
        }
    }
}

/// Post-tile settlement callback: verifies every tiled window's committed geometry & position,
/// learns minimum sizes of any client that refused to shrink below its slot, and triggers at
/// most `MAX_TILE_REBALANCE_PASSES` adaptive rebalance passes to eliminate overlap.
unsafe extern "C" fn on_tile_verify_timer(_data: *mut c_void) -> c_int {
    let st = wm_mut();
    if st.drag.is_some() || st.ws_slide.is_some() {
        return 0;
    }

    let tiled_keys: Vec<usize> = st
        .windows
        .iter()
        .filter(|(&dsurf, w)| {
            w.tiled && w.is_visible_on(st.current_workspace) && is_tileable_window(st, dsurf)
        })
        .map(|(&dsurf, _)| dsurf)
        .collect();

    if tiled_keys.is_empty() {
        return 0;
    }

    let mut need_rebalance = false;
    let mut repositioned = false;

    for dsurf in tiled_keys {
        let Some(win) = refresh_tracked_view(st, dsurf) else {
            continue;
        };
        let (Some(rect), Some(work)) = (win.target_rect, win.target_work) else {
            continue;
        };
        let geom = dsurf_geometry(st, dsurf);
        if geom.width <= 0 || geom.height <= 0 {
            continue;
        }

        // Detect clients that clamped their committed dimensions larger than their assigned slot.
        if geom.width > rect.width + 6 {
            if let Some(entry) = st.windows.get_mut(&dsurf) {
                if geom.width > entry.inferred_min_w {
                    entry.inferred_min_w = geom.width;
                    need_rebalance = true;
                }
            }
        }
        if geom.height > rect.height + 6 {
            if let Some(entry) = st.windows.get_mut(&dsurf) {
                if geom.height > entry.inferred_min_h {
                    entry.inferred_min_h = geom.height;
                    need_rebalance = true;
                }
            }
        }

        if win.view != 0 {
            let (vis_x, vis_y) =
                compute_clamped_window_pos(rect, work, win.anchor, geom.width, geom.height);
            let exp_vx = (vis_x - geom.x) as f64;
            let exp_vy = (vis_y - geom.y) as f64;
            let drifted = read_view_pos_safe(win.view)
                .map(|(vx, vy)| (vx - exp_vx).abs() > 1.0 || (vy - exp_vy).abs() > 1.0)
                .unwrap_or(true);
            if drifted {
                move_view_pos_dirty(st, win.view, exp_vx, exp_vy);
                repositioned = true;
            }
        }
    }

    if need_rebalance && st.tile_rebalance_pass < MAX_TILE_REBALANCE_PASSES {
        st.tile_rebalance_pass += 1;
        tile_all_windows_inner(st, true);
        return 0;
    }

    if repositioned {
        damage_compositor(st);
    }
    publish_taskbar_windows(st);
    0
}

/// Tiles all visible tileable windows on the active workspace into an overlap-free,
/// minimum-size-aware layout and arms the post-tile convergence verifier.
pub(crate) unsafe fn tile_all_windows(st: &mut WmState) {
    st.tile_rebalance_pass = 0;
    tile_all_windows_inner(st, false);
}

unsafe fn tile_all_windows_inner(st: &mut WmState, is_rebalance: bool) {
    let mut out = if st.last_active_dsurf != 0
        && st
            .windows
            .get(&st.last_active_dsurf)
            .is_some_and(|w| w.is_visible_on(st.current_workspace))
        && is_tileable_window(st, st.last_active_dsurf)
    {
        resolve_window_output(st, st.last_active_dsurf)
    } else {
        ptr::null_mut()
    };

    let mut tile_ids: Vec<(u64, usize)> = Vec::new();
    for (&dsurf, w) in &st.windows {
        if w.is_visible_on(st.current_workspace) && is_tileable_window(st, dsurf) {
            if out.is_null() {
                out = resolve_window_output(st, dsurf);
            }
            tile_ids.push((w.created_seq, dsurf));
        }
    }
    if tile_ids.is_empty() {
        return;
    }
    if out.is_null() {
        out = pick_output_for_point(st, 0.0, 0.0);
    }
    let single_zone = (tile_ids.len() == 1).then_some(AnchorZone::Maximize);
    let Some((_, work)) = compute_output_work_area_for_zone(st, out, single_zone) else {
        return;
    };

    tile_ids.sort_by_key(|&(cseq, id)| (cseq, id));
    let min_sizes: Vec<WindowMinSize> = tile_ids
        .iter()
        .map(|&(_, dsurf)| query_window_min_size(st, dsurf))
        .collect();
    let rects = compute_adaptive_tile_rects(&min_sizes, work, st.cfg.tile_gap);

    for ((_, dsurf), rect) in tile_ids.into_iter().zip(rects) {
        apply_rect_to_window(st, dsurf, rect, work, single_zone, true);
    }

    if !is_rebalance || st.tile_rebalance_pass < MAX_TILE_REBALANCE_PASSES {
        arm_tile_verify_timer(st);
    }
    publish_taskbar_windows(st);
}

/// If a dragged window in Auto-Tile mode is released over another tiled window on the same
/// workspace, swaps their deterministic `created_seq` slot ordering so dragging swaps tiles cleanly.
pub(crate) unsafe fn maybe_swap_tiled_slot_at_point(
    st: &mut WmState,
    dragged_dsurf: usize,
    px: f64,
    py: f64,
) {
    let px_i = px.round() as i32;
    let py_i = py.round() as i32;
    let target = st
        .windows
        .iter()
        .find(|(&id, w)| {
            id != dragged_dsurf
                && w.tiled
                && w.is_visible_on(st.current_workspace)
                && w.target_rect.is_some_and(|r| {
                    px_i >= r.x
                        && px_i <= r.x + r.width
                        && py_i >= r.y
                        && py_i <= r.y + r.height
                })
        })
        .map(|(&id, _)| id);

    if let Some(other_id) = target {
        let a_seq = st.windows.get(&dragged_dsurf).map(|w| w.created_seq);
        let b_seq = st.windows.get(&other_id).map(|w| w.created_seq);
        if let (Some(sa), Some(sb)) = (a_seq, b_seq) {
            if let Some(wa) = st.windows.get_mut(&dragged_dsurf) {
                wa.created_seq = sb;
            }
            if let Some(wb) = st.windows.get_mut(&other_id) {
                wb.created_seq = sa;
            }
        }
    }
}
