//! Live display enumeration, hotplug subscription, mode matching, and layout positioning.

use crate::abi::{
    WlList, WlListener, OFF_HEAD_MAKE, OFF_HEAD_MODEL, OFF_MODE_HEIGHT, OFF_MODE_REFRESH,
    OFF_MODE_WIDTH, OFF_OUTPUT_CURRENT_MODE, OFF_OUTPUT_CURRENT_SCALE, OFF_OUTPUT_HEIGHT,
    OFF_OUTPUT_NAME, OFF_OUTPUT_POS_X, OFF_OUTPUT_POS_Y, OFF_OUTPUT_TRANSFORM, OFF_OUTPUT_WIDTH,
};
use crate::display_control::state::{ctrl_mut, read_cstr_opt, read_output_modes, resolve_api};
use crate::state::atomic_write_file;
use dragon_common::display_ipc::{
    displays_state_path, serialize_live_displays, LiveDisplayHead, LiveDisplayMode,
};
use std::ffi::{c_char, c_void};
use std::ptr;

/// Selects the best matching hardware mode index for `(target_w, target_h, target_refresh_hz)`.
/// Prefers exact `(width, height)` with minimum distance in millihertz to `target_refresh_hz * 1000`.
pub fn select_best_mode_index(
    modes: &[LiveDisplayMode],
    target_w: u32,
    target_h: u32,
    target_refresh_hz: u32,
) -> Option<usize> {
    let target_mhz = (target_refresh_hz.max(1) as i64) * 1000;
    let mut best: Option<(usize, i64)> = None;
    for (idx, m) in modes.iter().enumerate() {
        if m.width == target_w && m.height == target_h {
            let diff = (m.refresh_mhz as i64 - target_mhz).abs();
            if best.is_none_or(|(_, best_diff)| diff < best_diff) {
                best = Some((idx, diff));
            }
        }
    }
    best.map(|(idx, _)| idx)
}

/// Computes the compositor logical `(x, y)` coordinates for each enabled display
/// given `mode` (`"expanded"` / `"mirrored"` / `"single"`) and `primary`.
pub fn compute_compositor_positions(
    mode: &str,
    primary: &str,
    enabled_dims: &[(String, i32, i32)],
) -> Vec<(String, i32, i32)> {
    if mode.eq_ignore_ascii_case("mirrored") {
        return enabled_dims
            .iter()
            .map(|(name, _, _)| (name.clone(), 0, 0))
            .collect();
    }
    let mut out = Vec::with_capacity(enabled_dims.len());
    let mut cur_x: i32 = 0;
    if let Some((pname, pw, _)) = enabled_dims.iter().find(|(n, _, _)| n == primary) {
        out.push((pname.clone(), 0, 0));
        cur_x += (*pw).max(1);
    }
    for (name, w, _) in enabled_dims {
        if name != primary {
            out.push((name.clone(), cur_x, 0));
            cur_x += (*w).max(1);
        }
    }
    out
}

/// Registers the compositor pointer and subscribes to live DRM/output hotplug (`heads_changed`).
pub unsafe fn register_compositor(compositor: *mut c_void) {
    if compositor.is_null() {
        return;
    }
    let st = ctrl_mut();
    st.compositor = compositor as usize;
    resolve_api(&mut st.api);

    if !st.heads_listener_registered {
        if let Some(add_listener) = st.api.add_heads_changed {
            st.heads_listener.link = WlList {
                prev: ptr::null_mut(),
                next: ptr::null_mut(),
            };
            st.heads_listener.notify = Some(on_heads_changed);
            add_listener(compositor, &mut st.heads_listener);
            st.heads_listener_registered = true;
        }
    }
    publish_live_displays();
}

pub(super) unsafe extern "C" fn on_heads_changed(_listener: *mut WlListener, _data: *mut c_void) {
    publish_live_displays();
}

/// Captures every `weston_head` and `weston_output` currently known to Weston and
/// atomically writes `$XDG_RUNTIME_DIR/besos-displays-state.tsv`.
pub unsafe fn publish_live_displays() {
    let st = ctrl_mut();
    if st.compositor == 0 {
        return;
    }
    resolve_api(&mut st.api);
    let (Some(iter_heads), Some(get_name), Some(is_conn), Some(is_en), Some(get_out)) = (
        st.api.iterate_heads,
        st.api.head_get_name,
        st.api.head_is_connected,
        st.api.head_is_enabled,
        st.api.head_get_output,
    ) else {
        return;
    };

    let comp = st.compositor as *mut c_void;
    let mut heads = Vec::new();
    let mut head = iter_heads(comp, ptr::null_mut());
    let mut guard = 0usize;

    while !head.is_null() && guard < 32 {
        let name = read_cstr_opt(get_name(head));
        let connected = is_conn(head) != 0;
        let enabled = is_en(head) != 0;
        let out = get_out(head);

        let head_base = head as *const u8;
        let make = read_cstr_opt(ptr::read_unaligned(
            head_base.add(OFF_HEAD_MAKE) as *const *const c_char,
        ));
        let model = read_cstr_opt(ptr::read_unaligned(
            head_base.add(OFF_HEAD_MODEL) as *const *const c_char,
        ));

        let (
            output_name,
            x,
            y,
            width,
            height,
            logical_w,
            logical_h,
            refresh_mhz,
            scale,
            transform,
            modes,
        ) = if !out.is_null() {
            let ob = out as *const u8;
            let oname = read_cstr_opt(ptr::read_unaligned(
                ob.add(OFF_OUTPUT_NAME) as *const *const c_char,
            ));
            let ox = ptr::read_unaligned(ob.add(OFF_OUTPUT_POS_X) as *const f64).round() as i32;
            let oy = ptr::read_unaligned(ob.add(OFF_OUTPUT_POS_Y) as *const f64).round() as i32;
            let lw = ptr::read_unaligned(ob.add(OFF_OUTPUT_WIDTH) as *const i32).max(0) as u32;
            let lh = ptr::read_unaligned(ob.add(OFF_OUTPUT_HEIGHT) as *const i32).max(0) as u32;
            let tf = ptr::read_unaligned(ob.add(OFF_OUTPUT_TRANSFORM) as *const u32);
            let sc = ptr::read_unaligned(ob.add(OFF_OUTPUT_CURRENT_SCALE) as *const i32).max(1);
            let cur_mode = ptr::read_unaligned(ob.add(OFF_OUTPUT_CURRENT_MODE) as *const *const u8);
            let (pw, ph, rmhz) = if !cur_mode.is_null() {
                let mw =
                    ptr::read_unaligned(cur_mode.add(OFF_MODE_WIDTH) as *const i32).max(0) as u32;
                let mh =
                    ptr::read_unaligned(cur_mode.add(OFF_MODE_HEIGHT) as *const i32).max(0) as u32;
                let mr = ptr::read_unaligned(cur_mode.add(OFF_MODE_REFRESH) as *const u32);
                (mw, mh, mr)
            } else {
                (lw, lh, 60000)
            };
            let mode_list: Vec<LiveDisplayMode> =
                read_output_modes(out).into_iter().map(|(_, m)| m).collect();
            (oname, ox, oy, pw, ph, lw, lh, rmhz, sc, tf, mode_list)
        } else {
            (String::new(), 0, 0, 0, 0, 0, 0, 60000, 1, 0, Vec::new())
        };

        if !name.is_empty() && (connected || enabled) {
            heads.push(LiveDisplayHead {
                name,
                connected,
                enabled,
                output_name,
                x,
                y,
                width,
                height,
                logical_width: logical_w,
                logical_height: logical_h,
                refresh_mhz,
                scale,
                transform,
                make,
                model,
                modes,
            });
        }

        head = iter_heads(comp, head);
        guard += 1;
    }

    let path = displays_state_path();
    let raw = serialize_live_displays(&heads);
    let _ = atomic_write_file(&path, "tsv.tmp", raw.as_bytes());
}
