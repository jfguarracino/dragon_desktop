//! Live multi-workspace snapshot publishing for the Workspace OSD & Miniatures Overview.

use crate::abi::NUM_WORKSPACES;
use crate::state::{atomic_write_file, signal_desktop_shell, WmState};
use crate::views::{
    dsurf_geometry, dsurf_has_parent, focused_user_dsurf, is_auxiliary_chrome_window,
    is_surface_mapped_with_content, output_rect, pick_output_for_point, read_view_pos_safe,
    resolve_window_display_meta,
};
use dragon_common::sys::SIGUSR1;
use dragon_common::window_layout::{
    serialize_workspace_state, workspace_state_path, WorkspaceEventKind, WorkspaceStateSnapshot,
    WorkspaceWindowSnapshot,
};
use std::ptr;

/// Atomically publishes full multi-workspace state + per-workspace window geometry for the
/// transient Workspace OSD sign and `Ctrl+Alt+Up` Workspace Miniatures Overview.
pub(crate) unsafe fn publish_workspace_state(
    st: &mut WmState,
    event_kind: WorkspaceEventKind,
    from_workspace: usize,
    slide_dir: i32,
    force_event: bool,
) {
    publish_workspace_state_ex(st, event_kind, from_workspace, slide_dir, force_event, false);
}

pub(crate) unsafe fn publish_workspace_state_ex(
    st: &mut WmState,
    event_kind: WorkspaceEventKind,
    from_workspace: usize,
    slide_dir: i32,
    force_event: bool,
    suppress_signal: bool,
) {
    let focused_dsurf = focused_user_dsurf(st, ptr::null_mut());
    let default_out = pick_output_for_point(st, 0.0, 0.0);
    let (out_x, out_y, out_w, out_h) = output_rect(default_out).unwrap_or((0, 0, 1280, 800));

    let mut rows: Vec<(u64, WorkspaceWindowSnapshot)> = Vec::new();
    for (&dsurf, w) in &st.windows {
        if is_auxiliary_chrome_window(st, dsurf) || dsurf_has_parent(st, dsurf) {
            continue;
        }
        let is_min_or_hidden = w.is_minimized_or_hidden();
        if !is_min_or_hidden && !w.hidden_for_workspace && !is_surface_mapped_with_content(st, dsurf)
        {
            continue;
        }

        let geom = dsurf_geometry(st, dsurf);
        // If this window is mid-slide, report its true resting coordinates rather than transient slide offset
        let resting_pos = st
            .ws_slide
            .as_ref()
            .and_then(|anim| {
                anim.outgoing
                    .iter()
                    .chain(anim.incoming.iter())
                    .find(|item| item.dsurf == dsurf)
                    .map(|item| (item.base_x, item.base_y))
            })
            .or_else(|| read_view_pos_safe(w.view));

        let (wx, wy) = if let Some((vx, vy)) = resting_pos {
            (
                (vx.round() as i32) + geom.x - out_x,
                (vy.round() as i32) + geom.y - out_y,
            )
        } else {
            (80, 48)
        };
        let ww = if geom.width > 0 {
            geom.width
        } else {
            w.float_size.map(|s| s.0).unwrap_or(640)
        };
        let wh = if geom.height > 0 {
            geom.height
        } else {
            w.float_size.map(|s| s.1).unwrap_or(420)
        };

        let (app_id, title, icon_stem) = resolve_window_display_meta(st, dsurf);
        let active = w.workspace == st.current_workspace
            && !is_min_or_hidden
            && (dsurf == focused_dsurf
                || (focused_dsurf == 0 && dsurf == st.last_active_dsurf));

        rows.push((
            w.seq,
            WorkspaceWindowSnapshot {
                dsurf_id: dsurf,
                workspace: w.workspace.min(NUM_WORKSPACES - 1),
                minimized: is_min_or_hidden,
                active,
                x: wx,
                y: wy,
                width: ww.max(120),
                height: wh.max(80),
                icon_stem,
                app_id,
                title,
            },
        ));
    }

    // Order bottom-to-top by focus sequence so miniatures paint front-most windows on top
    rows.sort_by_key(|(seq, _)| *seq);
    let windows: Vec<WorkspaceWindowSnapshot> = rows.into_iter().map(|(_, e)| e).collect();

    let (next_seq, eff_kind, eff_from, eff_dir) = if force_event {
        (
            st.ws_event_seq.wrapping_add(1).max(1),
            event_kind,
            from_workspace,
            slide_dir,
        )
    } else {
        // Preserve the latest event metadata for the same event_seq so a background window Sync
        // right after a Switch/OverviewToggle can never clobber an unconsumed event.
        (
            st.ws_event_seq,
            st.last_ws_event_kind,
            st.last_ws_from,
            st.last_ws_slide_dir,
        )
    };
    let snap = WorkspaceStateSnapshot {
        current_workspace: st.current_workspace,
        num_workspaces: NUM_WORKSPACES,
        event_seq: next_seq,
        event_kind: eff_kind,
        from_workspace: eff_from,
        slide_dir: eff_dir,
        output_width: out_w,
        output_height: out_h,
        windows,
    };
    let payload = serialize_workspace_state(&snap);
    if !force_event && payload == st.last_published_ws {
        return;
    }

    st.ws_event_seq = next_seq;
    st.last_ws_event_kind = eff_kind;
    st.last_ws_from = eff_from;
    st.last_ws_slide_dir = eff_dir;
    let path = workspace_state_path();
    if atomic_write_file(&path, "tsv.tmp", payload.as_bytes()) {
        st.last_published_ws = payload;
        if !suppress_signal {
            let _ = signal_desktop_shell(st, SIGUSR1);
        }
    }
}
