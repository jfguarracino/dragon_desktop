//! Low-level Weston output, surface, view, layer, seat, and focus primitives.

use crate::abi::{
    WestonGeometry, WlList, OFF_COMPOSITOR_OUTPUT_LIST, OFF_COMPOSITOR_SEAT_LIST, OFF_KBD_FOCUS,
    OFF_KBD_SEAT, OFF_LAYER_VIEW_LIST, OFF_OUTPUT_HEIGHT, OFF_OUTPUT_LINK, OFF_OUTPUT_POS_X,
    OFF_OUTPUT_POS_Y, OFF_OUTPUT_WIDTH, OFF_SEAT_LINK, OFF_SEAT_MODIFIER_STATE, OFF_SHSURF_VIEW,
    OFF_SURF_OUTPUT, OFF_VIEW_LAYER_PTR, OFF_VIEW_PARENT, OFF_VIEW_POS_X, OFF_VIEW_POS_Y,
    WESTON_ACTIVATE_FLAG_CLICKED,
};
use crate::state::{damage_compositor, TrackedWindow, WmState};
use dragon_common::window_layout::{
    compute_work_area, load_panel_reserve_ex, resolve_window_icon_stem, AnchorZone, WmRect,
};
use std::ffi::{c_void, CStr};
use std::ptr;

pub(crate) unsafe fn collect_outputs(compositor: usize) -> Vec<*mut c_void> {
    let mut outs = Vec::new();
    if compositor == 0 {
        return outs;
    }
    let head = (compositor + OFF_COMPOSITOR_OUTPUT_LIST) as *const WlList;
    let mut link = (*head).next;
    let mut guard = 0usize;
    while !link.is_null() && !ptr::eq(link, head) && guard < 64 {
        let output = (link as usize - OFF_OUTPUT_LINK) as *mut c_void;
        if !output.is_null() {
            outs.push(output);
        }
        link = (*link).next;
        guard += 1;
    }
    outs
}

pub(crate) unsafe fn output_rect(output: *mut c_void) -> Option<(i32, i32, i32, i32)> {
    if output.is_null() {
        return None;
    }
    let base = output as *const u8;
    let x = ptr::read_unaligned(base.add(OFF_OUTPUT_POS_X) as *const f64).round() as i32;
    let y = ptr::read_unaligned(base.add(OFF_OUTPUT_POS_Y) as *const f64).round() as i32;
    let w = ptr::read_unaligned(base.add(OFF_OUTPUT_WIDTH) as *const i32);
    let h = ptr::read_unaligned(base.add(OFF_OUTPUT_HEIGHT) as *const i32);
    if w > 0 && h > 0 {
        Some((x, y, w, h))
    } else {
        None
    }
}

pub(crate) unsafe fn pick_output_for_point(st: &WmState, px: f64, py: f64) -> *mut c_void {
    if st.compositor == 0 {
        return ptr::null_mut();
    }
    let outs = collect_outputs(st.compositor);
    let first = outs.first().copied().unwrap_or(ptr::null_mut());
    for output in outs {
        if let Some((ox, oy, ow, oh)) = output_rect(output) {
            if px >= ox as f64
                && px < (ox + ow) as f64
                && py >= oy as f64
                && py < (oy + oh) as f64
            {
                return output;
            }
        }
    }
    if !first.is_null() {
        return first;
    }
    if let Some(f) = st.api.get_default_output {
        return f(st.compositor as *mut c_void);
    }
    ptr::null_mut()
}

pub(crate) unsafe fn resolve_window_output(st: &WmState, dsurf: usize) -> *mut c_void {
    if let Some(get_surf) = st.api.dsurf_get_surface {
        let surf = get_surf(dsurf as *mut c_void);
        if !surf.is_null() {
            let out = ptr::read_unaligned(
                (surf as *const u8).add(OFF_SURF_OUTPUT) as *const *mut c_void,
            );
            if !out.is_null() {
                return out;
            }
        }
    }
    if let Some(f) = st.api.get_focused_output {
        let out = f(st.compositor as *mut c_void);
        if !out.is_null() {
            return out;
        }
    }
    pick_output_for_point(st, 0.0, 0.0)
}

pub(crate) unsafe fn compute_output_work_area_for_zone(
    _st: &WmState,
    output: *mut c_void,
    zone: Option<AnchorZone>,
) -> Option<(WmRect, WmRect)> {
    let (ox, oy, ow, oh) = output_rect(output)?;
    let reserve = load_panel_reserve_ex(matches!(zone, Some(AnchorZone::Maximize)));
    let out_rect = WmRect { x: ox, y: oy, width: ow, height: oh };
    Some((out_rect, compute_work_area(ox, oy, ow, oh, reserve)))
}

pub(crate) unsafe fn compute_output_work_area(
    st: &WmState,
    output: *mut c_void,
) -> Option<(WmRect, WmRect)> {
    compute_output_work_area_for_zone(st, output, None)
}

pub(crate) unsafe fn refresh_tracked_view(
    st: &mut WmState,
    dsurf: usize,
) -> Option<TrackedWindow> {
    let win = st.windows.get_mut(&dsurf)?;
    if win.view == 0 && win.shsurf != 0 {
        let v = ptr::read_unaligned((win.shsurf as *const u8).add(OFF_SHSURF_VIEW) as *const usize);
        win.view = v;
    }
    Some(*win)
}

/// Safely reads `(x, y)` of a top-level `weston_view` ONLY when `view->geometry.parent == NULL`.
pub(crate) unsafe fn read_view_pos_safe(view: usize) -> Option<(f64, f64)> {
    if view == 0 {
        return None;
    }
    let parent = ptr::read_unaligned((view as *const u8).add(OFF_VIEW_PARENT) as *const usize);
    if parent != 0 {
        return None;
    }
    let x = ptr::read_unaligned((view as *const u8).add(OFF_VIEW_POS_X) as *const f64);
    let y = ptr::read_unaligned((view as *const u8).add(OFF_VIEW_POS_Y) as *const f64);
    if x.is_finite() && y.is_finite() {
        Some((x, y))
    } else {
        None
    }
}

pub(crate) unsafe fn update_view_transform_safe(st: &WmState, view: usize) {
    if view == 0 || (*(view as *const *mut c_void)).is_null() {
        return;
    }
    if let Some(upd) = st.api.view_update_transform {
        upd(view as *mut c_void);
    }
}

pub(crate) unsafe fn move_view_pos_dirty(st: &WmState, view: usize, x: f64, y: f64) {
    if view == 0 || !x.is_finite() || !y.is_finite() || read_view_pos_safe(view).is_none() {
        return;
    }
    if (*(view as *const *mut c_void)).is_null() {
        return;
    }
    if let Some(set_pos) = st.api.view_set_pos {
        set_pos(view as *mut c_void, x, y);
    }
    update_view_transform_safe(st, view);
}

pub(crate) unsafe fn dsurf_title_str<'a>(st: &WmState, dsurf: usize) -> Option<&'a str> {
    let ptr = (st.api.dsurf_get_title?)(dsurf as *mut c_void);
    if ptr.is_null() {
        None
    } else {
        CStr::from_ptr(ptr).to_str().ok()
    }
}

pub(crate) unsafe fn dsurf_app_id_str<'a>(st: &WmState, dsurf: usize) -> Option<&'a str> {
    let ptr = (st.api.dsurf_get_app_id?)(dsurf as *mut c_void);
    if ptr.is_null() {
        None
    } else {
        CStr::from_ptr(ptr).to_str().ok()
    }
}

pub(crate) unsafe fn dsurf_geometry(st: &WmState, dsurf: usize) -> WestonGeometry {
    st.api
        .dsurf_get_geometry
        .map(|f| f(dsurf as *mut c_void))
        .unwrap_or_default()
}

pub(crate) unsafe fn dsurf_has_parent(st: &WmState, dsurf: usize) -> bool {
    st.api
        .dsurf_get_parent
        .is_some_and(|f| !f(dsurf as *mut c_void).is_null())
}

pub(crate) unsafe fn resolve_window_display_meta(
    st: &WmState,
    dsurf: usize,
) -> (String, String, String) {
    let app_id = dsurf_app_id_str(st, dsurf).unwrap_or("").trim().to_string();
    let raw_title = dsurf_title_str(st, dsurf).unwrap_or("").trim().to_string();
    let title = if !raw_title.is_empty() {
        raw_title
    } else if !app_id.is_empty() {
        app_id.clone()
    } else {
        "Window".to_string()
    };
    let icon_stem = resolve_window_icon_stem(&app_id, &title).to_string();
    (app_id, title, icon_stem)
}

pub(crate) unsafe fn is_auxiliary_chrome_window(st: &WmState, dsurf: usize) -> bool {
    let app_id = dsurf_app_id_str(st, dsurf).unwrap_or("");
    let title = dsurf_title_str(st, dsurf).unwrap_or("");
    if matches!(
        app_id,
        "besos-menu-focus" | "bes-start-menu" | "bes-power" | "bes-session-lock"
    ) || matches!(
        title,
        "BesOS Menu Focus"
            | "Power Options"
            | "BesOS Lock Screen"
            | "BesOS Start Menu"
            | "BesOS Applications"
    ) {
        return true;
    }
    if title.is_empty() && app_id.is_empty() {
        let geom = dsurf_geometry(st, dsurf);
        if geom.width <= 2 && geom.height <= 2 {
            return true;
        }
    }
    false
}

pub(crate) unsafe fn is_surface_mapped_with_content(st: &WmState, dsurf: usize) -> bool {
    let Some(get_surf) = st.api.dsurf_get_surface else { return false };
    let surf = get_surf(dsurf as *mut c_void);
    if surf.is_null() {
        return false;
    }
    st.api.surf_is_mapped.is_some_and(|f| f(surf) != 0)
        && st.api.surf_has_content.is_some_and(|f| f(surf) != 0)
}

pub(crate) unsafe fn is_tileable_window(st: &WmState, dsurf: usize) -> bool {
    if dsurf_has_parent(st, dsurf)
        || st.api.dsurf_get_fullscreen.is_some_and(|f| f(dsurf as *mut c_void) != 0)
        || is_auxiliary_chrome_window(st, dsurf)
    {
        return false;
    }
    is_surface_mapped_with_content(st, dsurf)
}

/// Returns `true` if `dsurf` is a user application window (normal, maximized, fullscreen, or
/// child modal dialog) that participates in virtual desktop workspace switching.
pub(crate) unsafe fn is_workspace_window(st: &WmState, dsurf: usize) -> bool {
    !is_auxiliary_chrome_window(st, dsurf) && is_surface_mapped_with_content(st, dsurf)
}

pub(crate) unsafe fn is_lock_screen_active(st: &WmState) -> bool {
    for &dsurf in st.windows.keys() {
        if dsurf_title_str(st, dsurf) == Some("BesOS Lock Screen") {
            if let Some(get_surf) = st.api.dsurf_get_surface {
                let surf = get_surf(dsurf as *mut c_void);
                if !surf.is_null() && st.api.surf_is_mapped.is_some_and(|f| f(surf) != 0) {
                    return true;
                }
            }
        }
    }
    false
}

pub(crate) unsafe fn find_focused_dsurf_from_keyboard(st: &WmState, kbd: *mut c_void) -> usize {
    if kbd.is_null() {
        return 0;
    }
    let focus_surf =
        ptr::read_unaligned((kbd as *const u8).add(OFF_KBD_FOCUS) as *const *mut c_void);
    if focus_surf.is_null() {
        return 0;
    }
    let main_surf = st
        .api
        .surf_get_main
        .map(|f| f(focus_surf))
        .unwrap_or(ptr::null_mut());
    if main_surf.is_null() || !st.api.surf_is_desktop.is_some_and(|f| f(main_surf) != 0) {
        return 0;
    }
    let dsurf = st
        .api
        .surf_get_dsurf
        .map(|f| f(main_surf))
        .unwrap_or(ptr::null_mut()) as usize;
    if dsurf != 0 && st.windows.contains_key(&dsurf) {
        dsurf
    } else {
        0
    }
}

pub(crate) unsafe fn find_focused_dsurf_any_seat(st: &WmState, kbd_hint: *mut c_void) -> usize {
    let k = find_focused_dsurf_from_keyboard(st, kbd_hint);
    if k != 0 {
        return k;
    }
    if st.compositor != 0 {
        if let Some(get_kbd) = st.api.seat_get_keyboard {
            let head = (st.compositor + OFF_COMPOSITOR_SEAT_LIST) as *const WlList;
            let mut link = (*head).next;
            while !link.is_null() && !ptr::eq(link, head) {
                let seat = (link as usize - OFF_SEAT_LINK) as *mut c_void;
                let found = find_focused_dsurf_from_keyboard(st, get_kbd(seat));
                if found != 0 {
                    return found;
                }
                link = (*link).next;
            }
        }
    }
    0
}

pub(crate) unsafe fn focused_user_dsurf(st: &WmState, kbd_hint: *mut c_void) -> usize {
    let raw = find_focused_dsurf_any_seat(st, kbd_hint);
    if raw != 0 && !is_auxiliary_chrome_window(st, raw) {
        raw
    } else {
        0
    }
}

pub(crate) unsafe fn resolve_active_window_for_command(
    st: &WmState,
    kbd_hint: *mut c_void,
) -> usize {
    let k = focused_user_dsurf(st, kbd_hint);
    if k != 0 {
        return k;
    }
    if st.last_active_dsurf != 0 {
        if let Some(w) = st.windows.get(&st.last_active_dsurf) {
            if w.is_visible_on(st.current_workspace) {
                return st.last_active_dsurf;
            }
        }
    }
    st.windows
        .values()
        .filter(|w| w.is_visible_on(st.current_workspace))
        .max_by_key(|w| w.seq)
        .map(|w| w.dsurf)
        .unwrap_or(0)
}

pub(crate) unsafe fn resolve_seat_from_keyboard(st: &WmState, kbd: *mut c_void) -> *mut c_void {
    if !kbd.is_null() {
        let seat = ptr::read_unaligned((kbd as *const u8).add(OFF_KBD_SEAT) as *const *mut c_void);
        if !seat.is_null() {
            return seat;
        }
    }
    if st.compositor != 0 {
        let head = (st.compositor + OFF_COMPOSITOR_SEAT_LIST) as *const WlList;
        let link = (*head).next;
        if !link.is_null() && !ptr::eq(link, head) {
            return (link as usize - OFF_SEAT_LINK) as *mut c_void;
        }
    }
    ptr::null_mut()
}

pub(crate) unsafe fn seat_modifier_state(st: &WmState, kbd: *mut c_void) -> u32 {
    let seat = resolve_seat_from_keyboard(st, kbd);
    if seat.is_null() {
        return 0;
    }
    ptr::read_unaligned((seat as *const u8).add(OFF_SEAT_MODIFIER_STATE) as *const u32)
}

pub(crate) unsafe fn clear_keyboard_focus(st: &WmState, kbd_hint: *mut c_void) {
    let seat = resolve_seat_from_keyboard(st, kbd_hint);
    if !seat.is_null() {
        if let Some(set_focus) = st.api.seat_set_kbd_focus {
            set_focus(seat, ptr::null_mut());
        }
    }
}

pub(crate) unsafe fn hidden_layer_entry(st: &mut WmState) -> *mut c_void {
    if !st.hidden_layer_ready {
        return ptr::null_mut();
    }
    (st.hidden_layer.as_mut_ptr() as *mut u8).add(OFF_LAYER_VIEW_LIST) as *mut c_void
}

pub(crate) unsafe fn capture_normal_layer_from_view(st: &mut WmState, view: usize) {
    if view == 0 {
        return;
    }
    let layer_ptr =
        ptr::read_unaligned((view as *const u8).add(OFF_VIEW_LAYER_PTR) as *const usize);
    let snap_ptr = st.snap_layer.as_ptr() as usize;
    let hidden_ptr = st.hidden_layer.as_ptr() as usize;
    if layer_ptr != 0 && layer_ptr != snap_ptr && layer_ptr != hidden_ptr {
        st.normal_layer_entry = layer_ptr + OFF_LAYER_VIEW_LIST;
    }
}

pub(crate) unsafe fn ensure_normal_layer_captured(st: &mut WmState, ids: &[usize]) {
    if st.normal_layer_entry != 0 {
        return;
    }
    for &id in ids {
        if let Some(w) = refresh_tracked_view(st, id) {
            if !w.is_minimized_or_hidden() && !w.hidden_for_workspace && w.view != 0 {
                capture_normal_layer_from_view(st, w.view);
                if st.normal_layer_entry != 0 {
                    break;
                }
            }
        }
    }
}

pub(crate) unsafe fn raise_and_focus_window(
    st: &mut WmState,
    dsurf: usize,
    kbd_hint: *mut c_void,
) {
    let prev_focused = find_focused_dsurf_any_seat(st, kbd_hint);
    let prev_last = st.last_active_dsurf;

    let Some(win) = refresh_tracked_view(st, dsurf) else {
        return;
    };
    if st.normal_layer_entry == 0 && win.view != 0 {
        capture_normal_layer_from_view(st, win.view);
    }
    if let Some(entry) = st.windows.get_mut(&dsurf) {
        entry.minimized = false;
        entry.hidden_for_desktop = false;
        if entry.workspace == st.current_workspace {
            entry.hidden_for_workspace = false;
        }
    }
    if win.view != 0 && st.normal_layer_entry != 0 {
        if let Some(move_layer) = st.api.view_move_to_layer {
            move_layer(win.view as *mut c_void, st.normal_layer_entry as *mut c_void);
        }
    }
    if let Some(set_act) = st.api.dsurf_set_activated {
        for prev in [prev_focused, prev_last] {
            if prev != 0 && prev != dsurf && st.windows.contains_key(&prev) {
                set_act(prev as *mut c_void, 0);
            }
        }
    }
    let seat = resolve_seat_from_keyboard(st, kbd_hint);
    if win.view != 0 && !seat.is_null() {
        if let Some(activate) = st.api.view_activate_input {
            activate(win.view as *mut c_void, seat, WESTON_ACTIVATE_FLAG_CLICKED);
        } else if let (Some(set_focus), Some(get_surf)) =
            (st.api.seat_set_kbd_focus, st.api.dsurf_get_surface)
        {
            let surf = get_surf(dsurf as *mut c_void);
            if !surf.is_null() {
                set_focus(seat, surf);
            }
        }
    }
    if let Some(set_act) = st.api.dsurf_set_activated {
        set_act(dsurf as *mut c_void, 1);
    }
    if let Some(entry) = st.windows.get_mut(&dsurf) {
        entry.seq = st.next_seq;
        st.next_seq += 1;
    }
    st.last_active_dsurf = dsurf;
    damage_compositor(st);
}
