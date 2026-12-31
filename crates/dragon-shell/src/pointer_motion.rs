//! Wayland `wl_pointer` enter, leave, motion, and scroll-axis listener wrappers.

use crate::config::hit_test_panel_slot_full;
use crate::ctx_menu_hook::{
    render_and_commit_ctx_submenu, render_and_commit_desktop_ctx_menu, sync_ctx_hover_submenu,
};
use crate::desktop_bg::render_and_commit_bg;
use crate::desktop_drag::update_desktop_drag;
use crate::dnd_source::begin_wayland_desktop_drag;
use crate::dnd_target::handle_pending_dnd_file;
use crate::menu::{hit_test_ctx_layout, CTX_HIT_NONE, MAX_VISIBLE_ROWS};
use crate::panel_autohide::{autohide_on_enter_panel, autohide_on_leave, panel_is_hidden_strip};
use crate::panel_sync::{
    hit_test_window_slot, is_panel_auto_docked, render_and_commit_panel_fast,
};
use crate::quick_settings::hook::{
    handle_qs_axis, handle_qs_enter, handle_qs_leave, handle_qs_motion,
};
use crate::render::{hit_test_workspace_pill, point_in_rect, step_workspace_index};
use crate::spotlight_hook::{
    handle_spotlight_axis, handle_spotlight_enter, handle_spotlight_leave, handle_spotlight_motion,
};
use crate::start_menu_hook::{render_and_commit_menu, rollout_hit_for_cursor};
use crate::state::state_ptr;
use crate::wl_call::{apply_saved_cursor, flush_wl_display};
use crate::workspaces::{update_overview_drag, OverviewHit};
use crate::ws_overview_hook::{
    overview_cards_for_state, overview_hit_for_cursor, render_and_commit_ws_overview,
};
use crate::ws_switcher_hook::{render_and_commit_ws_switcher, switcher_hit_for_cursor};
use dragon_common::window_layout::send_wm_command;
use std::ffi::c_void;
use std::time::Instant;

pub(crate) unsafe extern "C" fn my_pointer_enter(
    data: *mut c_void,
    pointer: *mut c_void,
    serial: u32,
    surface: *mut c_void,
    sx: i32,
    sy: i32,
) {
    let st = &mut *state_ptr();
    st.g_pointer_proxy = pointer;
    st.active_surface = surface;
    st.cur_x = sx >> 8;
    st.cur_y = sy >> 8;

    if st.ws_sw_active && !st.ws_sw_surface.is_null() && surface == st.ws_sw_surface {
        st.ws_sw_hover_dsurf = switcher_hit_for_cursor(st);
        render_and_commit_ws_switcher(st);
        apply_saved_cursor(st, pointer, serial);
        return;
    }

    if st.ws_ov.open && !st.ws_ov.surface.is_null() && surface == st.ws_ov.surface {
        st.ws_ov.hover = overview_hit_for_cursor(st);
        if let OverviewHit::Workspace(ws) | OverviewHit::Window { workspace: ws, .. } = st.ws_ov.hover
        {
            st.ws_ov.selected = ws;
        }
        render_and_commit_ws_overview(st);
        apply_saved_cursor(st, pointer, serial);
        return;
    }

    if !st.ctx_sub_surface.is_null() && surface == st.ctx_sub_surface {
        st.ctx_sub_hover_idx =
            hit_test_ctx_layout(&st.ctx_sub_layout, &st.ctx_sub_items, st.cur_x, st.cur_y);
        render_and_commit_ctx_submenu(st);
        apply_saved_cursor(st, pointer, serial);
        return;
    }

    if !st.ctx_surface.is_null() && surface == st.ctx_surface {
        let nh = hit_test_ctx_layout(&st.ctx_layout, &st.ctx_items, st.cur_x, st.cur_y);
        st.ctx_hover_idx = nh;
        st.ctx_kbd_row = None;
        sync_ctx_hover_submenu(st, nh);
        render_and_commit_desktop_ctx_menu(st);
        apply_saved_cursor(st, pointer, serial);
        return;
    }

    if st.spotlight.open && !st.spotlight.surface.is_null() && surface == st.spotlight.surface {
        handle_spotlight_enter(st, pointer, serial);
        return;
    }

    if st.qs.open && !st.qs.surface.is_null() && surface == st.qs.surface {
        handle_qs_enter(st, pointer, serial);
        return;
    }

    if !st.menu_surface.is_null() && surface == st.menu_surface {
        st.menu_hover_idx = rollout_hit_for_cursor(st);
        render_and_commit_menu(st);
        apply_saved_cursor(st, pointer, serial);
        return;
    }

    if !st.panel_surface.is_null() && surface == st.panel_surface {
        let docked = is_panel_auto_docked(st);
        let shown = autohide_on_enter_panel(st, docked);
        st.hover_panel_slot = hit_test_panel_slot_full(
            &st.taskbar,
            st.desktop_w,
            st.desktop_h,
            shown,
            st.menu_open,
            st.pinned_apps.len(),
            st.taskbar_windows.len(),
            docked,
            st.ws_state.num_workspaces,
            st.cur_x,
            st.cur_y,
        );
        st.hover_window_dsurf = hit_test_window_slot(st, st.cur_x, st.cur_y);
        st.ws_pills.hover_ws = hit_test_workspace_pill(&st.ws_pills.rects, st.cur_x, st.cur_y);
        st.qs.tray_pill_hovered = st.panel_tray_rects.hit_any(st.cur_x, st.cur_y);
        render_and_commit_panel_fast(st);
        flush_wl_display(st);
        if apply_saved_cursor(st, pointer, serial) {
            return;
        }
    } else if st.bg_surface.is_null()
        && !surface.is_null()
        && surface != st.focus_surface
        && surface != st.ws_osd_surface
        && surface != st.dnd_icon_surface
        && surface != st.spotlight.surface
        && surface != st.qs.surface
        && !st.multi_out.is_extra_bg(surface)
        && !st.multi_out.is_extra_panel(surface)
    {
        st.bg_surface = surface;
    }

    if !st.bg_surface.is_null() && st.active_surface == st.bg_surface {
        handle_pending_dnd_file(st, st.cur_x, st.cur_y, false);
    }

    let orig_ptr = st.orig_listener[0];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void, i32, i32);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, pointer, serial, surface, sx, sy);
    }
}

pub(crate) unsafe extern "C" fn my_pointer_leave(
    data: *mut c_void,
    pointer: *mut c_void,
    serial: u32,
    surface: *mut c_void,
) {
    let st = &mut *state_ptr();
    if st.active_surface == surface {
        st.active_surface = std::ptr::null_mut();
    }
    st.cur_x = -1;
    st.cur_y = -1;

    if !st.ws_sw_surface.is_null() && surface == st.ws_sw_surface {
        st.ws_sw_hover_dsurf = 0;
        if st.ws_sw_active {
            render_and_commit_ws_switcher(st);
        }
        return;
    }

    if !st.ws_ov.surface.is_null() && surface == st.ws_ov.surface {
        st.ws_ov.hover = OverviewHit::Backdrop;
        st.ws_ov.drag = None;
        st.ws_ov.drag_dirty = false;
        if st.ws_ov.open {
            render_and_commit_ws_overview(st);
        }
        return;
    }

    if !st.ctx_sub_surface.is_null() && surface == st.ctx_sub_surface {
        st.ctx_sub_hover_idx = CTX_HIT_NONE;
        if st.ctx_sub_open {
            render_and_commit_ctx_submenu(st);
        }
        return;
    }

    if !st.ctx_surface.is_null() && surface == st.ctx_surface {
        st.ctx_hover_idx = CTX_HIT_NONE;
        if st.ctx_menu_open {
            render_and_commit_desktop_ctx_menu(st);
        }
        return;
    }

    if !st.spotlight.surface.is_null() && surface == st.spotlight.surface {
        handle_spotlight_leave(st);
        return;
    }

    if !st.qs.surface.is_null() && surface == st.qs.surface {
        handle_qs_leave(st);
        return;
    }

    if !st.menu_surface.is_null() && surface == st.menu_surface {
        st.menu_hover_idx = -1;
        render_and_commit_menu(st);
        return;
    }

    if !st.panel_surface.is_null() && surface == st.panel_surface {
        st.pointer_on_panel = false;
        st.hover_panel_slot = -1;
        st.hover_window_dsurf = 0;
        st.ws_pills.hover_ws = None;
        st.ws_pills.scroll_accum = 0;
        st.qs.tray_pill_hovered = false;
        autohide_on_leave(st);
        render_and_commit_panel_fast(st);
        flush_wl_display(st);
        return;
    }

    if !st.bg_surface.is_null() && surface == st.bg_surface {
        if let Some(drag) = st.desktop_drag.take() {
            if drag.dragging {
                render_and_commit_bg(st);
            }
        }
    }

    let orig_ptr = st.orig_listener[1];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, pointer, serial, surface);
    }
}

pub(crate) unsafe extern "C" fn my_pointer_motion(
    data: *mut c_void,
    pointer: *mut c_void,
    time_ms: u32,
    sx: i32,
    sy: i32,
) {
    let st = &mut *state_ptr();
    st.cur_x = sx >> 8;
    st.cur_y = sy >> 8;

    if st.ws_sw_active && !st.ws_sw_surface.is_null() && st.active_surface == st.ws_sw_surface {
        let nh = switcher_hit_for_cursor(st);
        if nh != st.ws_sw_hover_dsurf {
            st.ws_sw_hover_dsurf = nh;
            render_and_commit_ws_switcher(st);
        }
        return;
    }

    if st.ws_ov.open && !st.ws_ov.surface.is_null() && st.active_surface == st.ws_ov.surface {
        let (cards, _, _) = overview_cards_for_state(st);
        if let Some(ref mut drag) = st.ws_ov.drag {
            let was_dragging = drag.dragging;
            let prev_target = drag.target_workspace;
            let needs_redraw = update_overview_drag(drag, &cards, st.cur_x as f64, st.cur_y as f64);
            let target_changed = drag.target_workspace != prev_target;
            let started = !was_dragging && drag.dragging;
            if drag.dragging {
                if let Some(tws) = drag.target_workspace {
                    st.ws_ov.selected = tws;
                }
            }
            if needs_redraw {
                let due = started
                    || target_changed
                    || st
                        .ws_ov
                        .last_drag_repaint
                        .is_none_or(|t| t.elapsed().as_millis() >= 16);
                if due {
                    st.ws_ov.last_drag_repaint = Some(Instant::now());
                    render_and_commit_ws_overview(st);
                } else {
                    st.ws_ov.drag_dirty = true;
                }
            }
            return;
        }
        let nh = overview_hit_for_cursor(st);
        if nh != st.ws_ov.hover {
            st.ws_ov.hover = nh;
            if let OverviewHit::Workspace(ws) | OverviewHit::Window { workspace: ws, .. } = nh {
                st.ws_ov.selected = ws;
            }
            render_and_commit_ws_overview(st);
        }
        return;
    }

    if !st.ctx_sub_surface.is_null() && st.active_surface == st.ctx_sub_surface {
        let nh = hit_test_ctx_layout(&st.ctx_sub_layout, &st.ctx_sub_items, st.cur_x, st.cur_y);
        if nh != st.ctx_sub_hover_idx {
            st.ctx_sub_hover_idx = nh;
            render_and_commit_ctx_submenu(st);
        }
        return;
    }

    if !st.ctx_surface.is_null() && st.active_surface == st.ctx_surface {
        let nh = hit_test_ctx_layout(&st.ctx_layout, &st.ctx_items, st.cur_x, st.cur_y);
        if nh != st.ctx_hover_idx {
            st.ctx_hover_idx = nh;
            st.ctx_kbd_row = None;
            sync_ctx_hover_submenu(st, nh);
            render_and_commit_desktop_ctx_menu(st);
        }
        return;
    }

    if st.spotlight.open && !st.spotlight.surface.is_null() && st.active_surface == st.spotlight.surface {
        handle_spotlight_motion(st);
        return;
    }

    if st.qs.open && !st.qs.surface.is_null() && st.active_surface == st.qs.surface {
        handle_qs_motion(st);
        return;
    }

    if !st.menu_surface.is_null() && st.active_surface == st.menu_surface {
        let nh = rollout_hit_for_cursor(st);
        if nh != st.menu_hover_idx {
            st.menu_hover_idx = nh;
            render_and_commit_menu(st);
        }
        return;
    }

    if !st.panel_surface.is_null() && st.active_surface == st.panel_surface {
        let shown = !panel_is_hidden_strip(st);
        let ns = hit_test_panel_slot_full(
            &st.taskbar,
            st.desktop_w,
            st.desktop_h,
            shown,
            st.menu_open,
            st.pinned_apps.len(),
            st.taskbar_windows.len(),
            is_panel_auto_docked(st),
            st.ws_state.num_workspaces,
            st.cur_x,
            st.cur_y,
        );
        let nw = hit_test_window_slot(st, st.cur_x, st.cur_y);
        let nws = hit_test_workspace_pill(&st.ws_pills.rects, st.cur_x, st.cur_y);
        let ntray = st.panel_tray_rects.hit_any(st.cur_x, st.cur_y);
        if ns != st.hover_panel_slot
            || nw != st.hover_window_dsurf
            || nws != st.ws_pills.hover_ws
            || ntray != st.qs.tray_pill_hovered
        {
            st.hover_panel_slot = ns;
            st.hover_window_dsurf = nw;
            st.ws_pills.hover_ws = nws;
            st.qs.tray_pill_hovered = ntray;
            render_and_commit_panel_fast(st);
            flush_wl_display(st);
        }
        return;
    } else if !st.bg_surface.is_null() && st.active_surface == st.bg_surface {
        if let Some(mut drag) = st.desktop_drag.take() {
            let was_dragging = drag.dragging;
            let prev_target = drag.hover_target_id.clone();
            let changed = update_desktop_drag(&mut drag, &st.desktop_items, st.cur_x, st.cur_y);
            let now_dragging = drag.dragging;
            let target_changed = drag.hover_target_id != prev_target;
            if now_dragging && !was_dragging && begin_wayland_desktop_drag(st, &drag) {
                return;
            }
            st.desktop_drag = Some(drag);
            if now_dragging {
                let throttle_ok = !was_dragging
                    || target_changed
                    || st
                        .last_drag_repaint
                        .map(|t| t.elapsed().as_millis() >= 16)
                        .unwrap_or(true);
                if changed && throttle_ok {
                    st.last_drag_repaint = Some(Instant::now());
                    render_and_commit_bg(st);
                }
                return;
            }
        }
        handle_pending_dnd_file(st, st.cur_x, st.cur_y, false);
    }

    let orig_ptr = st.orig_listener[2];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, i32, i32);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, pointer, time_ms, sx, sy);
    }
}

pub(crate) unsafe extern "C" fn my_pointer_axis(
    data: *mut c_void,
    pointer: *mut c_void,
    time_ms: u32,
    axis: u32,
    value: i32,
) {
    let st = &mut *state_ptr();
    if st.ws_sw_active && !st.ws_sw_surface.is_null() && st.active_surface == st.ws_sw_surface {
        if axis == 0 {
            st.ws_sw_scroll_accum += value;
            while st.ws_sw_scroll_accum >= 1024 {
                st.ws_sw_scroll_accum -= 1024;
                let _ = send_wm_command("switcher-step 1");
            }
            while st.ws_sw_scroll_accum <= -1024 {
                st.ws_sw_scroll_accum += 1024;
                let _ = send_wm_command("switcher-step -1");
            }
        }
        return;
    }

    if st.spotlight.open && !st.spotlight.surface.is_null() && st.active_surface == st.spotlight.surface {
        handle_spotlight_axis(st, axis, value);
        return;
    }

    if st.qs.open && !st.qs.surface.is_null() && st.active_surface == st.qs.surface {
        handle_qs_axis(st, axis, value);
        return;
    }

    if st.menu_open && !st.menu_surface.is_null() && st.active_surface == st.menu_surface {
        if axis == 0 {
            st.menu_scroll_accum += value;
            let max_scroll = st.menu_items.len().saturating_sub(MAX_VISIBLE_ROWS);
            let mut changed = false;
            while st.menu_scroll_accum >= 2048 {
                st.menu_scroll_accum -= 2048;
                if st.menu_scroll < max_scroll {
                    st.menu_scroll += 1;
                    changed = true;
                }
            }
            while st.menu_scroll_accum <= -2048 {
                st.menu_scroll_accum += 2048;
                if st.menu_scroll > 0 {
                    st.menu_scroll -= 1;
                    changed = true;
                }
            }
            if changed {
                st.menu_hover_idx = rollout_hit_for_cursor(st);
                render_and_commit_menu(st);
            }
        }
        return;
    }

    if !st.panel_surface.is_null()
        && st.active_surface == st.panel_surface
        && axis == 0
        && point_in_rect(st.ws_pills.strip_rect, st.cur_x, st.cur_y)
    {
        st.ws_pills.scroll_accum += value;
        let num = st.ws_state.num_workspaces.max(1);
        let mut target = st.ws_state.current_workspace.min(num - 1);
        while st.ws_pills.scroll_accum >= 1024 {
            st.ws_pills.scroll_accum -= 1024;
            target = step_workspace_index(target, num, 1);
        }
        while st.ws_pills.scroll_accum <= -1024 {
            st.ws_pills.scroll_accum += 1024;
            target = step_workspace_index(target, num, -1);
        }
        if target != st.ws_state.current_workspace {
            let _ = send_wm_command(&format!("workspace {}", target));
        }
        return;
    }

    let orig_ptr = st.orig_listener[4];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32, i32);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, pointer, time_ms, axis, value);
    }
}
