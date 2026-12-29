//! Live multi-monitor display reconfiguration (`weston_output_mode_set_native`, scale,
//! rotation transform, layout positioning, enable/disable, and safe fallback modesetting).

use crate::abi::{
    OFF_OUTPUT_CURRENT_MODE, OFF_OUTPUT_CURRENT_SCALE, OFF_OUTPUT_ENABLED, OFF_OUTPUT_HEIGHT,
    OFF_OUTPUT_SCALE, OFF_OUTPUT_TRANSFORM, OFF_OUTPUT_WIDTH,
};
use crate::display_control::snapshot::{
    compute_compositor_positions, publish_live_displays, select_best_mode_index,
    select_default_primary_name,
};
use crate::display_control::state::{
    ctrl_mut, emit_output_resized_signal, find_head_by_name, read_cstr_opt, read_output_modes,
    resolve_api, WestonDrmOutputApiV1, WESTON_DRM_BACKEND_OUTPUT_PREFERRED,
    WESTON_DRM_OUTPUT_API_SIZE,
};
use crate::state::atomic_write_file;
use dragon_common::display_ipc::{
    display_apply_path, display_result_path, parse_display_apply_plan, resolve_ui_scale_components,
    DisplayApplyPlan, DisplayApplyTarget, LiveDisplayMode,
};
use std::ffi::{c_void, CString};
use std::fs;
use std::ptr;

/// Standard VESA/CEA fallback modelines attempted when a monitor's preferred EDID mode exceeds
/// an older GPU's HDMI/VGA/DP TMDS clock or CRTC bandwidth (e.g. 2011 laptops on 4K/high-Hz TVs).
const SAFE_FALLBACK_MODELINES: &[&str] = &[
    "1920x1080@60",
    "1600x900@60",
    "1366x768@60",
    "1280x720@60",
    "1024x768@60",
    "800x600@60",
];

unsafe fn try_enable_output_with_mode(
    api_ptr: *const WestonDrmOutputApiV1,
    out: *mut c_void,
    modeline: Option<&str>,
    enable_out: unsafe extern "C" fn(*mut c_void) -> std::ffi::c_int,
) -> bool {
    if !api_ptr.is_null() {
        let rc = match modeline {
            Some(ml) => match CString::new(ml) {
                Ok(c_ml) => ((*api_ptr).set_mode)(
                    out,
                    WESTON_DRM_BACKEND_OUTPUT_PREFERRED,
                    c_ml.as_ptr(),
                ),
                Err(_) => -1,
            },
            None => ((*api_ptr).set_mode)(out, WESTON_DRM_BACKEND_OUTPUT_PREFERRED, ptr::null()),
        };
        if rc < 0 && modeline.is_some() {
            return false;
        }
    }
    enable_out(out) == 0
}

/// Ensures `head` is backed by an enabled `weston_output`, trying the requested mode first,
/// then preferred EDID mode, then safe VESA/CEA fallback modes so hotplugged HDMI/VGA/DP
/// monitors always light up even on older dual-pipe / 165 MHz TMDS GPUs.
pub(super) unsafe fn enable_head_with_fallback(
    comp: *mut c_void,
    head: *mut c_void,
    name: &str,
    req_mode: Option<(u32, u32, u32)>,
    transform: u32,
    ws_scale: i32,
) -> *mut c_void {
    let st = ctrl_mut();
    let Some(get_out) = st.api.head_get_output else {
        return ptr::null_mut();
    };
    let mut out = get_out(head);
    if !out.is_null() {
        let enabled = ptr::read_unaligned((out as *const u8).add(OFF_OUTPUT_ENABLED)) != 0;
        if enabled {
            return out;
        }
    }

    let mut created_fresh = false;
    if out.is_null() {
        let (Some(create_out), Some(attach_head)) = (st.api.create_output, st.api.output_attach_head)
        else {
            return ptr::null_mut();
        };
        let Ok(c_name) = CString::new(name) else {
            return ptr::null_mut();
        };
        out = create_out(comp, c_name.as_ptr());
        if out.is_null() {
            return ptr::null_mut();
        }
        if attach_head(out, head) < 0 {
            if let Some(destroy_out) = st.api.output_destroy {
                destroy_out(out);
            }
            return ptr::null_mut();
        }
        created_fresh = true;
    }

    if let Some(set_scale) = st.api.output_set_scale {
        set_scale(out, ws_scale.max(1));
    }
    if let Some(set_tf) = st.api.output_set_transform {
        set_tf(out, transform & 3);
    }

    let api_ptr = st
        .api
        .plugin_api_get
        .map(|get_api| {
            get_api(
                comp,
                c"weston_drm_output_api_v1".as_ptr(),
                WESTON_DRM_OUTPUT_API_SIZE,
            ) as *const WestonDrmOutputApiV1
        })
        .unwrap_or(ptr::null());

    if let Some(enable_out) = st.api.output_enable {
        if let Some((req_w, req_h, req_hz)) = req_mode.filter(|&(w, h, _)| w > 0 && h > 0) {
            let req_ml = format!("{}x{}@{}", req_w, req_h, req_hz.max(1));
            if try_enable_output_with_mode(api_ptr, out, Some(&req_ml), enable_out) {
                return out;
            }
        }
        if try_enable_output_with_mode(api_ptr, out, None, enable_out) {
            return out;
        }
        if !api_ptr.is_null() {
            for &fallback_ml in SAFE_FALLBACK_MODELINES {
                if try_enable_output_with_mode(api_ptr, out, Some(fallback_ml), enable_out) {
                    return out;
                }
            }
        }
    }

    if created_fresh {
        if let Some(detach) = st.api.head_detach {
            detach(head);
        }
        if let Some(destroy_out) = st.api.output_destroy {
            destroy_out(out);
        }
    }
    ptr::null_mut()
}

/// Repositions all currently enabled outputs cleanly in compositor space (primary at `(0, 0)`,
/// additional displays extended horizontally with zero overlap) and schedules a full repaint.
pub(super) unsafe fn layout_all_enabled_outputs(comp: *mut c_void, mode: &str, primary_hint: &str) {
    let st = ctrl_mut();
    let (Some(iter_heads), Some(get_name), Some(is_en), Some(get_out)) = (
        st.api.iterate_heads,
        st.api.head_get_name,
        st.api.head_is_enabled,
        st.api.head_get_output,
    ) else {
        return;
    };

    let mut enabled_outputs: Vec<(String, *mut c_void)> = Vec::new();
    let mut head = iter_heads(comp, ptr::null_mut());
    let mut guard = 0usize;
    while !head.is_null() && guard < 32 {
        if is_en(head) != 0 {
            let out = get_out(head);
            if !out.is_null() && !enabled_outputs.iter().any(|(_, o)| *o == out) {
                let name = read_cstr_opt(get_name(head));
                if !name.is_empty() {
                    enabled_outputs.push((name, out));
                }
            }
        }
        head = iter_heads(comp, head);
        guard += 1;
    }
    if enabled_outputs.is_empty() {
        return;
    }

    let names: Vec<String> = enabled_outputs.iter().map(|(n, _)| n.clone()).collect();
    let primary = if !primary_hint.is_empty() && names.iter().any(|n| n == primary_hint) {
        primary_hint.to_string()
    } else {
        select_default_primary_name(&names)
    };

    let enabled_dims: Vec<(String, i32, i32)> = enabled_outputs
        .iter()
        .map(|(name, out)| {
            let ob = *out as *const u8;
            let lw = ptr::read_unaligned(ob.add(OFF_OUTPUT_WIDTH) as *const i32).max(1);
            let lh = ptr::read_unaligned(ob.add(OFF_OUTPUT_HEIGHT) as *const i32).max(1);
            (name.clone(), lw, lh)
        })
        .collect();

    let positions = compute_compositor_positions(mode, &primary, &enabled_dims);
    if let Some(move_out) = st.api.output_move {
        for (name, px, py) in &positions {
            if let Some((_, out)) = enabled_outputs.iter().find(|(n, _)| n == name) {
                move_out(*out, *px as f64, *py as f64);
            }
        }
    }
    if let Some(damage_all) = st.api.damage_all {
        damage_all(comp);
    }
}

unsafe fn ensure_head_has_enabled_output(
    comp: *mut c_void,
    head: *mut c_void,
    target: &DisplayApplyTarget,
    transform: u32,
    ws_scale: i32,
) -> *mut c_void {
    enable_head_with_fallback(
        comp,
        head,
        &target.name,
        Some((target.width, target.height, target.refresh_hz)),
        transform,
        ws_scale,
    )
}

fn write_apply_result(msg: &str) {
    let path = display_result_path();
    let _ = atomic_write_file(&path, "txt.tmp", msg.as_bytes());
}

/// Applies `$XDG_RUNTIME_DIR/besos-display-apply.tsv` LIVE inside Weston.
/// Returns a human-readable summary string for WM logging & status reporting.
pub unsafe fn apply_saved_display_plan() -> String {
    let st = ctrl_mut();
    if st.compositor == 0 {
        let msg = "ERR: Compositor not initialized".to_string();
        write_apply_result(&msg);
        return msg;
    }
    resolve_api(&mut st.api);

    let plan_path = display_apply_path();
    let Ok(raw) = fs::read_to_string(&plan_path) else {
        let msg = "ERR: No display apply plan found".to_string();
        write_apply_result(&msg);
        return msg;
    };
    let Some(plan) = parse_display_apply_plan(&raw) else {
        let msg = "ERR: Invalid display apply plan".to_string();
        write_apply_result(&msg);
        return msg;
    };

    st.applying_plan = true;
    let msg = apply_plan_live(st.compositor as *mut c_void, &plan);
    st.applying_plan = false;
    publish_live_displays();
    write_apply_result(&msg);
    msg
}

unsafe fn apply_plan_live(comp: *mut c_void, plan: &DisplayApplyPlan) -> String {
    let st = ctrl_mut();
    let Some(get_out) = st.api.head_get_output else {
        return "ERR: libweston head API unavailable".to_string();
    };

    // Safety guard: guarantee at least one display stays enabled
    let any_enabled = plan.outputs.iter().any(|o| o.enabled);
    let mut applied_count = 0usize;
    let mut notes: Vec<String> = Vec::new();
    let mut enabled_outputs: Vec<(String, *mut c_void)> = Vec::new();

    for (idx, target) in plan.outputs.iter().enumerate() {
        let head = find_head_by_name(comp, &target.name);
        if head.is_null() {
            notes.push(format!("{} not attached to Weston", target.name));
            continue;
        }
        let want_enabled = target.enabled || (!any_enabled && idx == 0);
        let (ws_scale, _, _) = resolve_ui_scale_components(target.scale_pct as f64 / 100.0);
        let want_tf = target.transform & 3;

        if !want_enabled {
            let out = get_out(head);
            if !out.is_null() {
                let is_en = ptr::read_unaligned((out as *const u8).add(OFF_OUTPUT_ENABLED)) != 0;
                if is_en {
                    if let Some(disable_out) = st.api.output_disable {
                        disable_out(out);
                        applied_count += 1;
                    }
                }
            }
            continue;
        }

        let out = ensure_head_has_enabled_output(comp, head, target, want_tf, ws_scale);
        if out.is_null() {
            notes.push(format!("could not enable {}", target.name));
            continue;
        }

        let ob = out as *const u8;

        // 1. Switch resolution & refresh rate if a matching hardware mode exists in output->mode_list
        if target.width > 0 && target.height > 0 {
            let mode_entries = read_output_modes(out);
            let just_modes: Vec<LiveDisplayMode> = mode_entries.iter().map(|(_, m)| *m).collect();
            if let Some(best_idx) =
                select_best_mode_index(&just_modes, target.width, target.height, target.refresh_hz)
            {
                let (mode_ptr, matched_mode) = mode_entries[best_idx];
                let cur_mode_ptr =
                    ptr::read_unaligned(ob.add(OFF_OUTPUT_CURRENT_MODE) as *const *mut c_void);
                let cur_scale =
                    ptr::read_unaligned(ob.add(OFF_OUTPUT_CURRENT_SCALE) as *const i32);
                if mode_ptr != cur_mode_ptr || ws_scale != cur_scale {
                    if let Some(set_native) = st.api.output_mode_set_native {
                        let rc = set_native(out, mode_ptr, ws_scale);
                        if rc < 0 {
                            notes.push(format!(
                                "{} rejected {}x{}@{}Hz",
                                target.name,
                                matched_mode.width,
                                matched_mode.height,
                                matched_mode.refresh_hz()
                            ));
                        }
                    }
                }
            } else {
                notes.push(format!(
                    "{} does not advertise {}x{}",
                    target.name, target.width, target.height
                ));
            }
        }

        // 2. Always synchronize output->scale (`0x2d4`) & current_scale (`0x1e0`)
        let cur_cfg_scale = ptr::read_unaligned(ob.add(OFF_OUTPUT_SCALE) as *const i32);
        let cur_live_scale = ptr::read_unaligned(ob.add(OFF_OUTPUT_CURRENT_SCALE) as *const i32);
        if cur_cfg_scale != ws_scale || cur_live_scale != ws_scale {
            if let Some(set_scale) = st.api.output_set_scale {
                set_scale(out, ws_scale);
            }
        }

        // 3. Switch rotation transform live & emit compositor->output_resized_signal
        //    (weston_output_set_transform updates geometry/clients but does not emit
        //    output_resized_signal like weston_output_set_scale does).
        let cur_tf = ptr::read_unaligned(ob.add(OFF_OUTPUT_TRANSFORM) as *const u32);
        if cur_tf != want_tf {
            if let Some(set_tf) = st.api.output_set_transform {
                set_tf(out, want_tf);
                emit_output_resized_signal(comp, out);
            }
        }

        enabled_outputs.push((target.name.clone(), out));
        applied_count += 1;
    }

    // 4. Reposition all enabled outputs according to post-transform/post-scale logical widths
    let enabled_dims: Vec<(String, i32, i32)> = enabled_outputs
        .iter()
        .map(|(name, out)| {
            let ob = *out as *const u8;
            let lw = ptr::read_unaligned(ob.add(OFF_OUTPUT_WIDTH) as *const i32).max(1);
            let lh = ptr::read_unaligned(ob.add(OFF_OUTPUT_HEIGHT) as *const i32).max(1);
            (name.clone(), lw, lh)
        })
        .collect();

    let positions = compute_compositor_positions(&plan.mode, &plan.primary, &enabled_dims);
    if let Some(move_out) = st.api.output_move {
        for (name, px, py) in &positions {
            if let Some((_, out)) = enabled_outputs.iter().find(|(n, _)| n == name) {
                move_out(*out, *px as f64, *py as f64);
            }
        }
    }

    if let Some(damage_all) = st.api.damage_all {
        damage_all(comp);
    }

    if notes.is_empty() {
        format!("OK: Applied live to {} display(s)", applied_count)
    } else {
        format!(
            "OK: Applied live to {} display(s) ({})",
            applied_count,
            notes.join("; ")
        )
    }
}
