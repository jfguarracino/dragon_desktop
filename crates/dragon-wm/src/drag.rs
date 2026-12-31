//! Drag-to-snap pointer grab wrapper and translucent snap-zone preview curtain.

use crate::abi::{
    WestonCurtainParams, WestonPointerGrab, WestonPointerGrabInterface, OFF_LAYER_VIEW_LIST,
    OFF_MOVE_GRAB_DX, OFF_PTR_BUTTON_COUNT, OFF_PTR_POS_X, OFF_PTR_POS_Y,
};
use crate::state::{
    damage_compositor, wm_mut, write_c_label, DragState, WmState, IN_API_MOVE_DSURF,
    IN_API_RESIZE_DSURF,
};
use crate::tiling::{anchor_window_on_output, maybe_swap_tiled_slot_at_point};
use crate::views::{
    collect_outputs, compute_output_work_area, compute_output_work_area_for_zone, dsurf_geometry,
    pick_output_for_point, resolve_window_output, update_view_transform_safe,
};
use crate::windows::{restore_window_floating, schedule_retile};
use dragon_common::accent::load_active_system_accent;
use dragon_common::window_layout::{
    compute_anchor_rect, detect_drag_snap_zone, effective_anchor_gap, AnchorZone,
};
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::ptr;
use std::sync::atomic::Ordering;

pub(crate) unsafe fn destroy_drag_curtain(st: &mut WmState) {
    if let Some(ref mut d) = st.drag {
        if d.curtain != 0 {
            if let Some(destroy) = st.api.curtain_destroy {
                destroy(d.curtain as *mut c_void);
            }
            d.curtain = 0;
            d.curtain_zone = None;
            damage_compositor(st);
        }
    }
}

unsafe extern "C" fn snap_curtain_label(
    _surface: *mut c_void,
    buf: *mut c_char,
    len: usize,
) -> c_int {
    write_c_label(buf, len, b"besos-snap-preview")
}

unsafe fn update_drag_curtain(st: &mut WmState, zone: Option<AnchorZone>, output: *mut c_void) {
    let current_zone = st.drag.as_ref().and_then(|d| d.curtain_zone);
    if current_zone == zone {
        return;
    }
    destroy_drag_curtain(st);

    let Some(z) = zone else {
        return;
    };
    let Some((_, work)) = compute_output_work_area_for_zone(st, output, Some(z)) else {
        return;
    };
    let gap = effective_anchor_gap(z, st.cfg.tile_gap);
    let rect = compute_anchor_rect(z, work, gap);
    let pad = if gap == 0 { 4 } else { 2 };
    let acc = load_active_system_accent().0.rgb_for_theme(true);
    let params = WestonCurtainParams {
        get_label: Some(snap_curtain_label),
        surface_committed: None,
        surface_private: ptr::null_mut(),
        r: acc.r as f32,
        g: acc.g as f32,
        b: acc.b as f32,
        a: 1.0,
        x: (rect.x + pad) as f64,
        y: (rect.y + pad) as f64,
        width: (rect.width - pad * 2).max(32),
        height: (rect.height - pad * 2).max(32),
        capture_input: 0,
        _pad: [0; 7],
    };

    let Some(create) = st.api.curtain_create else {
        return;
    };
    let curtain = create(st.compositor as *mut c_void, &params);
    if curtain.is_null() {
        return;
    }
    let curtain_view = *(curtain as *const *mut c_void);
    if !curtain_view.is_null() {
        if let Some(set_alpha) = st.api.view_set_alpha {
            set_alpha(curtain_view, 0.30);
        }
        if st.snap_layer_ready {
            if let Some(move_layer) = st.api.view_move_to_layer {
                let layer_entry = (st.snap_layer.as_mut_ptr() as *mut u8).add(OFF_LAYER_VIEW_LIST)
                    as *mut c_void;
                move_layer(curtain_view, layer_entry);
            }
        }
        update_view_transform_safe(st, curtain_view as usize);
    }
    if let Some(ref mut d) = st.drag {
        d.curtain = curtain as usize;
        d.curtain_zone = Some(z);
    }
    damage_compositor(st);
}

unsafe extern "C" fn wrapped_move_focus(grab: *mut WestonPointerGrab) {
    let f = { wm_mut().real_move_iface.and_then(|i| i.focus) };
    if let Some(f) = f {
        f(grab);
    }
}

unsafe extern "C" fn wrapped_move_motion(
    grab: *mut WestonPointerGrab,
    time: *const c_void,
    event: *const c_void,
) {
    if grab.is_null() {
        return;
    }
    // Snapshot pointer, shsurf, and real motion handler BEFORE releasing `&mut WmState`
    // and invoking the real handler, which could end/free `grab` or re-enter hooks.
    let pointer = (*grab).pointer;
    let shsurf = (*grab).shsurf;
    let real_motion = { wm_mut().real_move_iface.and_then(|i| i.motion) };
    if let Some(f) = real_motion {
        f(grab, time, event);
    }

    if pointer.is_null() {
        return;
    }
    let st = wm_mut();
    let Some(active_dsurf) = st
        .drag
        .as_ref()
        .filter(|d| d.grab_ptr == grab as usize)
        .map(|d| d.dsurf)
    else {
        return;
    };
    let Some(active_view) = st.windows.get(&active_dsurf).map(|w| w.view) else {
        return;
    };
    if active_view != 0 {
        update_view_transform_safe(st, active_view);
    }

    let px = ptr::read_unaligned((pointer as *const u8).add(OFF_PTR_POS_X) as *const f64);
    let py = ptr::read_unaligned((pointer as *const u8).add(OFF_PTR_POS_Y) as *const f64);
    if !px.is_finite() || !py.is_finite() {
        return;
    }

    let out = pick_output_for_point(st, px, py);
    let zone = compute_output_work_area(st, out).and_then(|(out_r, work)| {
        detect_drag_snap_zone(px, py, out_r.x, out_r.y, out_r.width, out_r.height, work)
    });

    // If user drags a docked/tiled window away from edges, restore its pre-snap floating size cleanly.
    let restore_info = st.drag.as_ref().and_then(|d| {
        if d.grab_ptr == grab as usize
            && d.was_docked_on_start
            && !d.restored_during_drag
            && zone.is_none()
            && (px - d.start_px).hypot(py - d.start_py) > 16.0
        {
            Some((d.dsurf, shsurf))
        } else {
            None
        }
    });

    if let Some((dsurf, shsurf)) = restore_info {
        let old_w = dsurf_geometry(st, dsurf).width.max(1);
        restore_window_floating(st, dsurf, false);
        let new_w = st
            .windows
            .get(&dsurf)
            .and_then(|w| w.float_size.map(|sz| sz.0))
            .unwrap_or(860);
        if !shsurf.is_null() && new_w > 0 && new_w != old_w {
            let old_dx =
                ptr::read_unaligned((grab as *const u8).add(OFF_MOVE_GRAB_DX) as *const f64);
            let ratio = (-old_dx / (old_w as f64)).clamp(0.15, 0.85);
            let new_dx = -(ratio * (new_w as f64));
            ptr::write_unaligned((grab as *mut u8).add(OFF_MOVE_GRAB_DX) as *mut f64, new_dx);
        }
        if let Some(ref mut d) = st.drag {
            d.restored_during_drag = true;
        }
    }

    if let Some(ref mut d) = st.drag {
        if d.grab_ptr == grab as usize {
            d.hovered_zone = zone;
            d.hovered_output = out as usize;
        }
    }
    update_drag_curtain(st, zone, out);
}

unsafe extern "C" fn wrapped_move_button(
    grab: *mut WestonPointerGrab,
    time: *const c_void,
    button: c_uint,
    state: c_uint,
) {
    if grab.is_null() {
        return;
    }
    let pointer = (*grab).pointer;
    let btn_count = if !pointer.is_null() {
        ptr::read_unaligned((pointer as *const u8).add(OFF_PTR_BUTTON_COUNT) as *const u32)
    } else {
        0
    };
    let ending = (btn_count | state) == 0;
    let (finish_snap, real_button) = {
        let st = wm_mut();
        let finish_snap = if ending && st.drag.as_ref().is_some_and(|d| d.grab_ptr == grab as usize)
        {
            let d = st.drag.take().unwrap();
            if d.curtain != 0 {
                if let Some(destroy) = st.api.curtain_destroy {
                    destroy(d.curtain as *mut c_void);
                }
            }
            let (moved, drop_pos) = if !pointer.is_null() {
                let px =
                    ptr::read_unaligned((pointer as *const u8).add(OFF_PTR_POS_X) as *const f64);
                let py =
                    ptr::read_unaligned((pointer as *const u8).add(OFF_PTR_POS_Y) as *const f64);
                if px.is_finite() && py.is_finite() {
                    ((px - d.start_px).hypot(py - d.start_py) > 4.0, Some((px, py)))
                } else {
                    (false, None)
                }
            } else {
                (false, None)
            };
            Some((d.dsurf, d.hovered_zone, d.hovered_output, moved, drop_pos))
        } else {
            None
        };
        (finish_snap, st.real_move_iface.and_then(|i| i.button))
    };

    if let Some(f) = real_button {
        f(grab, time, button, state);
    }

    if let Some((dsurf, zone_opt, hovered_output, moved, drop_pos)) = finish_snap {
        let st = wm_mut();
        if let Some(view) = st.windows.get(&dsurf).map(|w| w.view).filter(|&v| v != 0) {
            update_view_transform_safe(st, view);
        }
        if let Some(zone) = zone_opt {
            if st.windows.contains_key(&dsurf) {
                let live_outs = collect_outputs(st.compositor);
                let valid_out = if hovered_output != 0
                    && live_outs.contains(&(hovered_output as *mut c_void))
                {
                    hovered_output as *mut c_void
                } else {
                    resolve_window_output(st, dsurf)
                };
                anchor_window_on_output(st, dsurf, zone, valid_out);
            }
        } else if moved {
            if st.cfg.auto_tile {
                if let Some((px, py)) = drop_pos {
                    maybe_swap_tiled_slot_at_point(st, dsurf, px, py);
                }
                schedule_retile(st);
            } else if let Some(entry) = st.windows.get_mut(&dsurf) {
                entry.clear_tiling();
            }
        }
    }
}

unsafe extern "C" fn wrapped_move_cancel(grab: *mut WestonPointerGrab) {
    let real_cancel = {
        let st = wm_mut();
        if st.drag.as_ref().is_some_and(|d| d.grab_ptr == grab as usize) {
            destroy_drag_curtain(st);
            st.drag = None;
        }
        st.real_move_iface.and_then(|i| i.cancel)
    };
    if let Some(f) = real_cancel {
        f(grab);
    }
}

unsafe extern "C" fn wrapped_move_axis(
    grab: *mut WestonPointerGrab,
    time: *const c_void,
    axis: *const c_void,
) {
    let f = { wm_mut().real_move_iface.and_then(|i| i.axis) };
    if let Some(f) = f {
        f(grab, time, axis);
    }
}

unsafe extern "C" fn wrapped_move_axis_source(grab: *mut WestonPointerGrab, source: c_uint) {
    let f = { wm_mut().real_move_iface.and_then(|i| i.axis_source) };
    if let Some(f) = f {
        f(grab, source);
    }
}

unsafe extern "C" fn wrapped_move_frame(grab: *mut WestonPointerGrab) {
    let f = { wm_mut().real_move_iface.and_then(|i| i.frame) };
    if let Some(f) = f {
        f(grab);
    }
}

static MOVE_GRAB_WRAPPER_IFACE: WestonPointerGrabInterface = WestonPointerGrabInterface {
    focus: Some(wrapped_move_focus),
    motion: Some(wrapped_move_motion),
    button: Some(wrapped_move_button),
    axis: Some(wrapped_move_axis),
    axis_source: Some(wrapped_move_axis_source),
    frame: Some(wrapped_move_frame),
    cancel: Some(wrapped_move_cancel),
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveGrabDecision {
    WrapAndLearn,
    WrapKnown,
    RecordResizeIgnore,
    Ignore,
}

/// Pure decision guard for `weston_pointer_start_grab` move-grab classification.
/// Never guesses via heuristic fields: only wraps grabs originated inside `wrapped_move_cb`
/// or matching the exact previously learned `move_grab_interface` pointer, and explicitly
/// rejects active resize grabs, known resize interfaces, and our own wrapper interface.
pub fn classify_move_grab(
    dsurf: usize,
    iface_ptr: usize,
    wrapper_iface_ptr: usize,
    in_api_move_dsurf: usize,
    in_api_resize_dsurf: usize,
    real_move_iface_ptr: usize,
    known_resize_iface_ptr: usize,
) -> MoveGrabDecision {
    if iface_ptr == 0 || iface_ptr == wrapper_iface_ptr {
        return MoveGrabDecision::Ignore;
    }
    if in_api_resize_dsurf != 0 && in_api_resize_dsurf == dsurf {
        return MoveGrabDecision::RecordResizeIgnore;
    }
    if known_resize_iface_ptr != 0 && iface_ptr == known_resize_iface_ptr {
        return MoveGrabDecision::Ignore;
    }
    if in_api_move_dsurf != 0 && in_api_move_dsurf == dsurf {
        return MoveGrabDecision::WrapAndLearn;
    }
    if real_move_iface_ptr != 0 && iface_ptr == real_move_iface_ptr {
        return MoveGrabDecision::WrapKnown;
    }
    MoveGrabDecision::Ignore
}

/// Guards reading `(*grab).shsurf` (+0x10 past the 16-byte `struct weston_pointer_grab`).
/// Only grabs originated inside `wrapped_move_cb` / `wrapped_resize_cb` or matching the
/// already-learned shell `move_grab_interface` are guaranteed to be `struct shell_grab`s.
pub fn should_inspect_grab_shsurf(
    iface_ptr: usize,
    wrapper_iface_ptr: usize,
    in_api_move_dsurf: usize,
    in_api_resize_dsurf: usize,
    real_move_iface_ptr: usize,
    known_resize_iface_ptr: usize,
) -> bool {
    if iface_ptr == 0 || iface_ptr == wrapper_iface_ptr {
        return false;
    }
    if known_resize_iface_ptr != 0 && iface_ptr == known_resize_iface_ptr {
        return false;
    }
    in_api_move_dsurf != 0
        || in_api_resize_dsurf != 0
        || (real_move_iface_ptr != 0 && iface_ptr == real_move_iface_ptr)
}

/// Inspects an incoming `weston_pointer_start_grab` call and wraps verified move grabs
/// with drag-to-snap detection and preview curtains before forwarding to libweston.
pub(crate) unsafe fn maybe_wrap_move_grab(
    st: &mut WmState,
    pointer: *mut c_void,
    grab: *mut WestonPointerGrab,
) {
    if grab.is_null() || pointer.is_null() || (*grab).interface.is_null() {
        return;
    }
    let iface_ptr = (*grab).interface as usize;
    let wrapper_ptr = (&MOVE_GRAB_WRAPPER_IFACE as *const WestonPointerGrabInterface) as usize;
    let in_api_move = IN_API_MOVE_DSURF.load(Ordering::Acquire);
    let in_api_resize = IN_API_RESIZE_DSURF.load(Ordering::Acquire);
    if !should_inspect_grab_shsurf(
        iface_ptr,
        wrapper_ptr,
        in_api_move,
        in_api_resize,
        st.real_move_iface_ptr,
        st.known_resize_iface_ptr,
    ) {
        return;
    }

    let shsurf = (*grab).shsurf as usize;
    let Some(&dsurf) = st.shsurf_to_dsurf.get(&shsurf) else {
        return;
    };

    let decision = classify_move_grab(
        dsurf,
        iface_ptr,
        wrapper_ptr,
        in_api_move,
        in_api_resize,
        st.real_move_iface_ptr,
        st.known_resize_iface_ptr,
    );

    if let Some(view) = st.windows.get(&dsurf).map(|w| w.view).filter(|&v| v != 0) {
        update_view_transform_safe(st, view);
    }

    match decision {
        MoveGrabDecision::RecordResizeIgnore => {
            st.known_resize_iface_ptr = iface_ptr;
            return;
        }
        MoveGrabDecision::Ignore => return,
        MoveGrabDecision::WrapAndLearn => {
            st.real_move_iface = Some(*(*grab).interface);
            st.real_move_iface_ptr = iface_ptr;
        }
        MoveGrabDecision::WrapKnown => {
            if st.real_move_iface.is_none() {
                st.real_move_iface = Some(*(*grab).interface);
            }
        }
    }

    (*grab).interface = &MOVE_GRAB_WRAPPER_IFACE;

    let was_docked = st
        .windows
        .get(&dsurf)
        .is_some_and(|w| w.anchor.is_some() || w.tiled);
    destroy_drag_curtain(st);
    let px = ptr::read_unaligned((pointer as *const u8).add(OFF_PTR_POS_X) as *const f64);
    let py = ptr::read_unaligned((pointer as *const u8).add(OFF_PTR_POS_Y) as *const f64);
    st.drag = Some(DragState {
        grab_ptr: grab as usize,
        dsurf,
        start_px: px,
        start_py: py,
        was_docked_on_start: was_docked,
        restored_during_drag: false,
        hovered_zone: None,
        hovered_output: 0,
        curtain: 0,
        curtain_zone: None,
    });
    st.last_active_dsurf = dsurf;
}
