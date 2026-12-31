//! Virtual Workspaces Wayland subsurface lifecycle: transient Switch OSD & 2×2 Overview.

mod cache;
pub(crate) use cache::WsOverviewState;

use cache::ensure_overview_thumb_bg;
#[cfg(not(test))]
use crate::ctx_menu_hook::close_desktop_ctx_menu;
#[cfg(not(test))]
use crate::panel_autohide::{autohide_pin_open, AutohidePhase};
use crate::panel_autohide::autohide_on_overlay_closed;
#[cfg(not(test))]
use crate::panel_sync::render_and_commit_panel_fast;
use crate::panel_sync::{commit_panel_parent, panel_screen_origin};
#[cfg(not(test))]
use crate::start_menu_hook::{close_start_menu, create_focus_toplevel};
use crate::start_menu_hook::destroy_focus_toplevel;
use crate::state::{InternalCairoGuard, ShellHookState, BES_REAL_MARSHAL_FLAGS};
use crate::wl_call::{
    acquire_double_shm, create_panel_subsurface, flush_wl_display, mf2, surface_apply_regions,
    surface_attach_damage_commit, surface_detach_and_commit,
};
use crate::workspaces::{
    compute_osd_anim_state, compute_overview_layout, hit_test_overview,
    render_workspace_osd_surface, render_workspace_overview_surface, OverviewHit,
    WorkspaceCardRect, WS_OSD_H, WS_OSD_W, WS_OV_ANIM_MS,
};
use dragon_common::window_layout::send_wm_command;
#[cfg(not(test))]
use dragon_common::window_layout::{load_workspace_state, WorkspaceEventKind};
use std::time::Instant;

pub(crate) unsafe fn ensure_ws_osd_surface(st: &mut ShellHookState) -> bool {
    if !st.ws_osd_surface.is_null() && !st.ws_osd_subsurface.is_null() {
        return true;
    }
    let Some((surf, sub)) = create_panel_subsurface(st) else {
        return false;
    };
    surface_apply_regions(st, surf, None, Some((0, 0, 0, 0)));
    st.ws_osd_surface = surf;
    st.ws_osd_subsurface = sub;
    true
}

pub(crate) unsafe fn render_and_commit_ws_osd(st: &mut ShellHookState) {
    if !st.ws_osd_active
        || st.ws_osd_surface.is_null()
        || st.ws_osd_subsurface.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
    {
        return;
    }
    let elapsed_ms = st.ws_osd_start.map(|t| t.elapsed().as_millis() as u64).unwrap_or(0);
    let sample = compute_osd_anim_state(elapsed_ms, st.ws_osd_dir, st.ws_osd_boundary);
    if sample.done {
        hide_workspace_osd(st);
        return;
    }

    let Some((buf_proxy, map, stride)) = acquire_double_shm(
        &st.wl,
        st.bes_shm,
        &mut st.ws_osd_shm,
        &mut st.ws_osd_buf_idx,
        WS_OSD_W,
        WS_OSD_H,
    ) else {
        return;
    };

    let theme = st.ensure_theme().clone();
    render_workspace_osd_surface(
        &st.api,
        map,
        stride,
        &theme,
        &st.ws_state,
        st.ws_osd_dir,
        sample.alpha,
    );

    let (px, py) = panel_screen_origin(st);
    let screen_x = ((st.desktop_w - WS_OSD_W) / 2) + sample.dx.round() as i32;
    let screen_y = ((st.desktop_h - WS_OSD_H) / 2).max(32);
    mf2(st.ws_osd_subsurface, 1 /* set_position */, std::ptr::null(), 1, 0, screen_x - px, screen_y - py);

    surface_apply_regions(st, st.ws_osd_surface, None, Some((0, 0, 0, 0)));
    surface_attach_damage_commit(st, st.ws_osd_surface, buf_proxy, WS_OSD_W, WS_OSD_H);
    commit_panel_parent(st);
}

pub(crate) unsafe fn show_workspace_osd(
    st: &mut ShellHookState,
    slide_dir: i32,
    is_boundary: bool,
) {
    if st.ws_ov.open || !ensure_ws_osd_surface(st) {
        return;
    }
    st.ws_osd_active = true;
    st.ws_osd_start = Some(Instant::now());
    st.ws_osd_dir = slide_dir;
    st.ws_osd_boundary = is_boundary;
    render_and_commit_ws_osd(st);
}

pub(crate) unsafe fn hide_workspace_osd(st: &mut ShellHookState) {
    if !st.ws_osd_active && st.ws_osd_start.is_none() {
        return;
    }
    st.ws_osd_active = false;
    st.ws_osd_start = None;
    if !st.ws_osd_surface.is_null() && !BES_REAL_MARSHAL_FLAGS.is_null() {
        surface_detach_and_commit(st, st.ws_osd_surface);
        commit_panel_parent(st);
    }
}

#[cfg(not(test))]
unsafe fn ensure_ws_ov_surface(st: &mut ShellHookState) -> bool {
    if !st.ws_ov.surface.is_null() && !st.ws_ov.subsurface.is_null() {
        return true;
    }
    let Some((surf, sub)) = create_panel_subsurface(st) else {
        return false;
    };
    st.ws_ov.surface = surf;
    st.ws_ov.subsurface = sub;
    true
}

pub(crate) unsafe fn render_and_commit_ws_overview(st: &mut ShellHookState) {
    if !st.ws_ov.open
        || st.ws_ov.surface.is_null()
        || st.ws_ov.subsurface.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
    {
        return;
    }
    st.ws_ov.drag_dirty = false;
    let w = st.desktop_w.max(640);
    let h = st.desktop_h.max(480);

    let Some((buf_proxy, map, stride)) =
        acquire_double_shm(&st.wl, st.bes_shm, &mut st.ws_ov.shm, &mut st.ws_ov.buf_idx, w, h)
    else {
        return;
    };

    let progress = st
        .ws_ov
        .start
        .map(|t| (t.elapsed().as_millis() as f64 / WS_OV_ANIM_MS as f64).clamp(0.0, 1.0))
        .unwrap_or(1.0);
    let theme = st.ensure_theme().clone();
    let bg_color = st.ensure_background().color;
    let clean_bg = st.clean_bg_surface;
    let taskbar = st.taskbar;

    let (cards, _, _) = overview_cards_for_state(st);
    let _cairo_guard = InternalCairoGuard::enter();
    let thumb_bg = if let Some(first) = cards.first() {
        ensure_overview_thumb_bg(
            st,
            first.thumb_w.ceil() as i32 + 2,
            first.thumb_h.ceil() as i32 + 2,
        )
    } else {
        std::ptr::null_mut()
    };

    render_workspace_overview_surface(
        &st.api,
        &mut st.wp_api,
        map,
        stride,
        w,
        h,
        &theme,
        bg_color,
        clean_bg,
        thumb_bg,
        &taskbar,
        &st.ws_state,
        st.ws_ov.selected,
        st.ws_ov.hover,
        st.ws_ov.drag.as_ref(),
        progress,
    );

    let (px, py) = panel_screen_origin(st);
    let want_pos = (-px, -py);
    let geom_changed =
        !st.ws_ov.regions_set || st.ws_ov.last_pos != Some(want_pos) || st.ws_ov.last_size != (w, h);
    if geom_changed {
        mf2(st.ws_ov.subsurface, 1 /* set_position */, std::ptr::null(), 1, 0, want_pos.0, want_pos.1);
        surface_apply_regions(st, st.ws_ov.surface, None, Some((0, 0, w, h)));
        st.ws_ov.last_pos = Some(want_pos);
        st.ws_ov.last_size = (w, h);
        st.ws_ov.regions_set = true;
    }
    surface_attach_damage_commit(st, st.ws_ov.surface, buf_proxy, w, h);
    if geom_changed {
        commit_panel_parent(st);
    }
    flush_wl_display(st);
}

#[cfg(not(test))]
unsafe fn open_workspace_overview(st: &mut ShellHookState) {
    if st.menu_open {
        close_start_menu(st);
    }
    if st.ctx_menu_open {
        close_desktop_ctx_menu(st);
    }
    hide_workspace_osd(st);

    if let Some(snap) = load_workspace_state() {
        st.ws_state = snap;
    }
    if !ensure_ws_ov_surface(st) {
        return;
    }
    let panel_needs_expand = st.taskbar.auto_hide && st.autohide.phase != AutohidePhase::Shown;
    autohide_pin_open(st);
    st.ws_ov.open = true;
    st.ws_ov.start = Some(Instant::now());
    st.ws_ov.selected = st
        .ws_state
        .current_workspace
        .min(st.ws_state.num_workspaces.saturating_sub(1));
    st.ws_ov.hover = OverviewHit::Backdrop;
    st.ws_ov.drag = None;
    st.ws_ov.drag_dirty = false;
    st.ws_ov.pending_move = None;
    st.ws_ov.regions_set = false;
    st.ws_ov.last_pos = None;
    if panel_needs_expand {
        render_and_commit_panel_fast(st);
    }
    create_focus_toplevel(st);
    render_and_commit_ws_overview(st);
}

pub(crate) unsafe fn close_workspace_overview(st: &mut ShellHookState) {
    if !st.ws_ov.open {
        return;
    }
    st.ws_ov.open = false;
    st.ws_ov.start = None;
    st.ws_ov.hover = OverviewHit::Backdrop;
    st.ws_ov.drag = None;
    st.ws_ov.drag_dirty = false;
    st.ws_ov.pending_move = None;
    st.ws_ov.regions_set = false;
    st.ws_ov.last_pos = None;
    if !st.menu_open && !st.ctx_menu_open {
        destroy_focus_toplevel(st);
    }
    if !st.ws_ov.surface.is_null() && !BES_REAL_MARSHAL_FLAGS.is_null() {
        surface_detach_and_commit(st, st.ws_ov.surface);
        autohide_on_overlay_closed(st);
        commit_panel_parent(st);
        flush_wl_display(st);
    }
}

pub(crate) unsafe fn activate_overview_workspace(st: &mut ShellHookState, ws_idx: usize) {
    let cur = st.ws_state.current_workspace;
    close_workspace_overview(st);
    if ws_idx != cur {
        let _ = send_wm_command(&format!("workspace {}", ws_idx));
    } else {
        show_workspace_osd(st, 0, false);
    }
}

pub(crate) unsafe fn activate_overview_window(
    st: &mut ShellHookState,
    ws_idx: usize,
    dsurf_id: usize,
) {
    close_workspace_overview(st);
    let _ = send_wm_command(&format!("workspace-focus {} {}", ws_idx, dsurf_id));
}

#[cfg(not(test))]
pub(crate) unsafe fn sync_workspace_state_from_wm(st: &mut ShellHookState) -> bool {
    let Some(mut snap) = load_workspace_state() else {
        return false;
    };
    if let Some((pid, target_ws, sent_at)) = st.ws_ov.pending_move {
        let confirmed = snap
            .windows
            .iter()
            .find(|w| w.dsurf_id == pid)
            .is_none_or(|w| w.workspace == target_ws);
        if confirmed || sent_at.elapsed().as_millis() >= 450 {
            st.ws_ov.pending_move = None;
        } else if let Some(w) = snap.windows.iter_mut().find(|w| w.dsurf_id == pid) {
            w.workspace = target_ws;
            w.active = target_ws == snap.current_workspace && !w.minimized;
        }
    }
    let is_new_event = snap.event_seq > st.ws_last_event_seq;
    let changed_windows = snap.windows != st.ws_state.windows
        || snap.current_workspace != st.ws_state.current_workspace;
    let kind = snap.event_kind;
    let slide_dir = snap.slide_dir;
    st.ws_state = snap;

    if is_new_event {
        st.ws_last_event_seq = st.ws_state.event_seq;
        match kind {
            WorkspaceEventKind::Switch => {
                if st.ws_ov.open {
                    close_workspace_overview(st);
                }
                show_workspace_osd(st, slide_dir, false);
                return true;
            }
            WorkspaceEventKind::Boundary => {
                if !st.ws_ov.open {
                    show_workspace_osd(st, slide_dir, true);
                }
                return true;
            }
            WorkspaceEventKind::OverviewToggle => {
                if st.ws_ov.open {
                    st.ws_ov.closed_by_leave_at = None;
                    close_workspace_overview(st);
                } else {
                    let bounce_from_leave = st
                        .ws_ov
                        .closed_by_leave_at
                        .is_some_and(|t| t.elapsed().as_millis() < 80);
                    st.ws_ov.closed_by_leave_at = None;
                    if !bounce_from_leave {
                        open_workspace_overview(st);
                    }
                }
                return true;
            }
            WorkspaceEventKind::OverviewClose => {
                if st.ws_ov.open {
                    close_workspace_overview(st);
                } else {
                    show_workspace_osd(st, 0, false);
                }
                return true;
            }
            WorkspaceEventKind::Sync => {}
        }
    }

    if changed_windows && st.ws_ov.open {
        if let Some(ref drag) = st.ws_ov.drag {
            if !st.ws_state.windows.iter().any(|w| w.dsurf_id == drag.dsurf_id) {
                st.ws_ov.drag = None;
            }
        }
        render_and_commit_ws_overview(st);
        return true;
    }
    false
}

#[inline]
pub(crate) unsafe fn overview_cards_for_state(
    st: &ShellHookState,
) -> (Vec<WorkspaceCardRect>, i32, i32) {
    let w = st.desktop_w.max(640);
    let h = st.desktop_h.max(480);
    let ow = st.ws_state.output_width.max(w);
    let oh = st.ws_state.output_height.max(h);
    let cards = compute_overview_layout(w, h, ow, oh, st.ws_state.num_workspaces);
    (cards, ow, oh)
}

#[inline]
pub(crate) unsafe fn overview_hit_for_cursor(st: &ShellHookState) -> OverviewHit {
    let (cards, ow, oh) = overview_cards_for_state(st);
    hit_test_overview(&cards, &st.ws_state.windows, ow, oh, st.cur_x as f64, st.cur_y as f64)
}

#[cfg(not(test))]
pub(crate) unsafe fn has_active_workspace_animation(st: &ShellHookState) -> bool {
    if st.ws_osd_active {
        return true;
    }
    if st.ws_ov.open {
        if st.ws_ov.drag_dirty {
            return true;
        }
        if let Some(t0) = st.ws_ov.start {
            if (t0.elapsed().as_millis() as u64) <= WS_OV_ANIM_MS + 24 {
                return true;
            }
        }
    }
    false
}

#[cfg(not(test))]
pub(crate) unsafe fn tick_workspace_animations(st: &mut ShellHookState) -> bool {
    let mut did_work = false;
    if st.ws_osd_active {
        render_and_commit_ws_osd(st);
        did_work = true;
    }
    if st.ws_ov.open {
        let mut need_ov_repaint = st.ws_ov.drag_dirty;
        if let Some(t0) = st.ws_ov.start {
            let elapsed = t0.elapsed().as_millis() as u64;
            need_ov_repaint = true;
            if elapsed >= WS_OV_ANIM_MS {
                st.ws_ov.start = None;
            }
        }
        if need_ov_repaint {
            st.ws_ov.last_drag_repaint = Some(Instant::now());
            render_and_commit_ws_overview(st);
            did_work = true;
        }
    }
    did_work
}
