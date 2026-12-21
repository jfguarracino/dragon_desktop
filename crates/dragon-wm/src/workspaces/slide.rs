//! Ease-out cubic 60 FPS workspace horizontal slide transition & sweep curtains.

use crate::abi::{WestonCurtainParams, OFF_LAYER_VIEW_LIST, WS_SLIDE_FRAME_MS};
use crate::state::{damage_compositor, wm_mut, write_c_label, WmState};
use crate::views::{
    clear_keyboard_focus, hidden_layer_entry, move_view_pos_dirty, raise_and_focus_window,
    read_view_pos_safe,
};
use crate::windows::{publish_taskbar_windows, schedule_retile};
use std::ffi::{c_char, c_int, c_void};
use std::ptr;

/// Computes horizontal slide offsets `(outgoing_dx, incoming_dx, seam_x)` for a workspace
/// transition of progress `progress_0_to_1` in `0.0..=1.0`, output width `screen_w`, and
/// `direction` (`+1` moving right to a higher workspace, `-1` moving left to a lower workspace).
/// Uses a smooth ease-out cubic curve (`1 - (1 - t)^3`).
pub fn compute_workspace_slide_offsets(
    progress_0_to_1: f64,
    screen_w: f64,
    direction: i32,
) -> (f64, f64, f64) {
    let t = progress_0_to_1.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let eased = 1.0 - inv * inv * inv;
    let dir = if direction >= 0 { 1.0 } else { -1.0 };
    let outgoing_dx = -dir * eased * screen_w;
    let incoming_dx = dir * (1.0 - eased) * screen_w;
    let seam_x = if direction >= 0 {
        screen_w * (1.0 - eased)
    } else {
        screen_w * eased
    };
    (outgoing_dx, incoming_dx, seam_x)
}

unsafe extern "C" fn ws_slide_curtain_label(
    _surface: *mut c_void,
    buf: *mut c_char,
    len: usize,
) -> c_int {
    write_c_label(buf, len, b"besos-ws-slide")
}

pub(crate) unsafe fn create_ws_sweep_curtain(
    st: &mut WmState,
    rect: (f64, f64, i32, i32),
    rgba: (f32, f32, f32, f32),
) -> usize {
    let (x, y, width, height) = rect;
    let (r, g, b, alpha) = rgba;
    let Some(create) = st.api.curtain_create else {
        return 0;
    };
    if st.compositor == 0 || !st.snap_layer_ready {
        return 0;
    }
    let params = WestonCurtainParams {
        get_label: Some(ws_slide_curtain_label),
        surface_committed: None,
        surface_private: ptr::null_mut(),
        r,
        g,
        b,
        a: 1.0,
        x,
        y,
        width: width.max(2),
        height: height.max(32),
        capture_input: 0,
        _pad: [0; 7],
    };
    let curtain = create(st.compositor as *mut c_void, &params);
    if curtain.is_null() {
        return 0;
    }
    let view = *(curtain as *const *mut c_void);
    if !view.is_null() {
        if let Some(set_alpha) = st.api.view_set_alpha {
            set_alpha(view, alpha);
        }
        if let Some(move_layer) = st.api.view_move_to_layer {
            let layer_entry =
                (st.snap_layer.as_mut_ptr() as *mut u8).add(OFF_LAYER_VIEW_LIST) as *mut c_void;
            move_layer(view, layer_entry);
        }
    }
    curtain as usize
}

unsafe fn update_curtain_x_and_alpha(
    st: &WmState,
    curtain: usize,
    x: f64,
    y: f64,
    alpha: f32,
) {
    if curtain == 0 {
        return;
    }
    let view = *(curtain as *const *mut c_void);
    if view.is_null() {
        return;
    }
    if let Some(set_pos) = st.api.view_set_pos {
        set_pos(view, x, y);
    }
    if let Some(set_alpha) = st.api.view_set_alpha {
        set_alpha(view, alpha);
    }
    if let Some(dirty) = st.api.view_geometry_dirty {
        dirty(view);
    }
}

/// Completes any active workspace slide animation cleanly: snaps incoming windows to exact
/// resting coordinates, restores outgoing windows' resting coordinates before parking them
/// on `hidden_layer`, destroys sweep curtains, and removes the timer.
pub(crate) unsafe fn finish_workspace_slide_anim(st: &mut WmState, apply_focus: bool) {
    let Some(anim) = st.ws_slide.take() else {
        return;
    };
    if anim.timer_src != 0 {
        if let Some(rm) = st.api.wl_source_remove {
            rm(anim.timer_src as *mut c_void);
        }
    }
    if let Some(destroy) = st.api.curtain_destroy {
        if anim.seam_curtain != 0 {
            destroy(anim.seam_curtain as *mut c_void);
        }
        if anim.glow_curtain != 0 {
            destroy(anim.glow_curtain as *mut c_void);
        }
    }

    let hidden_entry = hidden_layer_entry(st);
    for item in anim.outgoing {
        if !st.windows.contains_key(&item.dsurf) {
            continue;
        }
        // Restore exact resting coordinates BEFORE parking on hidden_layer
        if item.view != 0 && read_view_pos_safe(item.view).is_some() {
            move_view_pos_dirty(st, item.view, item.base_x, item.base_y);
        }
        let different_ws = st
            .windows
            .get(&item.dsurf)
            .is_some_and(|w| w.workspace != st.current_workspace);
        if different_ws {
            if item.view != 0 && !hidden_entry.is_null() {
                if let Some(move_layer) = st.api.view_move_to_layer {
                    move_layer(item.view as *mut c_void, hidden_entry);
                }
            }
            if let Some(w) = st.windows.get_mut(&item.dsurf) {
                w.hidden_for_workspace = true;
            }
        }
    }

    for item in anim.incoming {
        if st.windows.contains_key(&item.dsurf)
            && item.view != 0
            && read_view_pos_safe(item.view).is_some()
        {
            move_view_pos_dirty(st, item.view, item.base_x, item.base_y);
        }
    }

    if apply_focus {
        if anim.focus_dsurf != 0 && st.windows.contains_key(&anim.focus_dsurf) {
            raise_and_focus_window(st, anim.focus_dsurf, ptr::null_mut());
        } else {
            clear_keyboard_focus(st, ptr::null_mut());
        }
        schedule_retile(st);
        publish_taskbar_windows(st);
    }

    damage_compositor(st);
}

pub(crate) unsafe extern "C" fn on_ws_slide_timer(_data: *mut c_void) -> c_int {
    let st = wm_mut();
    let Some(ref anim) = st.ws_slide else {
        return 0;
    };

    let elapsed_ms = anim.start.elapsed().as_millis() as u64;
    let progress = (elapsed_ms as f64) / (anim.duration_ms.max(1) as f64);
    if progress >= 1.0 {
        finish_workspace_slide_anim(st, true);
        return 0;
    }

    let (out_dx, in_dx, seam_x_rel) =
        compute_workspace_slide_offsets(progress, anim.out_w as f64, anim.direction);
    let fade = (1.0 - (2.0 * progress - 1.0).powi(2)).clamp(0.12, 1.0) as f32;

    if st.api.view_set_pos.is_some() {
        for (items, dx) in [(&anim.outgoing, out_dx), (&anim.incoming, in_dx)] {
            for item in items {
                if st.windows.contains_key(&item.dsurf)
                    && item.view != 0
                    && read_view_pos_safe(item.view).is_some()
                {
                    move_view_pos_dirty(st, item.view, item.base_x + dx, item.base_y);
                }
            }
        }
    }

    let seam_abs_x = anim.out_x as f64 + seam_x_rel;
    update_curtain_x_and_alpha(
        st,
        anim.seam_curtain,
        seam_abs_x - 3.0,
        anim.out_y as f64,
        0.58 * fade,
    );
    let glow_x = if anim.direction >= 0 {
        seam_abs_x - 3.0
    } else {
        seam_abs_x - 77.0
    };
    update_curtain_x_and_alpha(st, anim.glow_curtain, glow_x, anim.out_y as f64, 0.16 * fade);
    damage_compositor(st);

    let timer_src = anim.timer_src;
    if timer_src != 0 {
        if let Some(update) = st.api.wl_timer_update {
            update(timer_src as *mut c_void, WS_SLIDE_FRAME_MS);
        }
    }
    0
}
