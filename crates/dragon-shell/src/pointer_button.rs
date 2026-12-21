//! Wayland `wl_pointer::button` dispatcher across Switcher, Overview, Menus, Panel, and Desktop.

use crate::config::{
    hit_test_panel_slot_full, is_in_dock_transparent_panel_bluetooth_tray,
    is_in_dock_transparent_panel_network_tray, is_in_panel_bluetooth_tray,
    is_in_panel_network_tray, BES_MODE_DOCK,
};
use crate::ctx_actions::{activate_ctx_action, activate_desktop_ctx_item};
use crate::ctx_menu_hook::{
    close_ctx_submenu, close_desktop_ctx_menu, open_ctx_menu_with_items, open_desktop_ctx_menu,
};
use crate::desktop_bg::{
    activate_desktop_item, ensure_desktop_kbd_focus, refresh_desktop_items,
    release_desktop_kbd_focus, remove_desktop_pos_and_clear_sel, render_and_commit_bg,
};
use crate::desktop_drag::{
    begin_desktop_drag, desktop_positions_mtime, finish_desktop_drag, move_path_into_dir,
    save_desktop_positions, DesktopDropAction,
};
use crate::desktop_items::hit_test_desktop_items;
use crate::dnd_target::handle_pending_dnd_file;
use crate::menu::{
    build_start_menu_app_ctx_items, build_taskbar_ctx_items, hit_test_ctx_layout, MAX_VISIBLE_ROWS,
};
use crate::panel_sync::{hit_test_window_slot, is_panel_auto_docked, panel_screen_origin};
use crate::render::{hit_test_workspace_pill, point_in_rect};
use crate::spotlight_hook::{close_spotlight, handle_spotlight_button};
use crate::start_menu_hook::{
    close_start_menu, handle_rollout_menu_click, rollout_hit_for_cursor, trigger_start_menu_toggle,
};
use crate::state::{state_ptr, ShellHookState};
use crate::wl_call::flush_wl_display;
use crate::workspaces::{
    begin_overview_drag, find_window_miniature_at, finish_overview_drag, OverviewDropOutcome,
    OverviewHit,
};
use crate::ws_overview_hook::{
    activate_overview_window, activate_overview_workspace, close_workspace_overview,
    overview_cards_for_state, overview_hit_for_cursor, render_and_commit_ws_overview,
};
use crate::ws_switcher_hook::switcher_hit_for_cursor;
use dragon_common::desktop_actions::{is_app_pinned, move_path_to_trash};
use dragon_common::process::spawn_detached;
use dragon_common::window_layout::send_wm_command;
use std::ffi::c_void;
use std::path::Path;

unsafe fn handle_overview_button(st: &mut ShellHookState, button: u32, state: u32) {
    if button == 0x110 && state == 1 {
        let (cards, ow, oh) = overview_cards_for_state(st);
        let mx = st.cur_x as f64;
        let my = st.cur_y as f64;
        if let Some(mini) = find_window_miniature_at(&cards, &st.ws_state.windows, ow, oh, mx, my) {
            st.ws_ov_drag = Some(begin_overview_drag(mini, mx, my));
            return;
        }
        match overview_hit_for_cursor(st) {
            OverviewHit::Window { workspace, dsurf_id } => {
                activate_overview_window(st, workspace, dsurf_id);
            }
            OverviewHit::Workspace(ws) => activate_overview_workspace(st, ws),
            OverviewHit::Backdrop => close_workspace_overview(st),
        }
    } else if button == 0x110 && state == 0 {
        if let Some(drag) = st.ws_ov_drag.take() {
            let (cards, _, _) = overview_cards_for_state(st);
            match finish_overview_drag(drag, &cards, st.cur_x as f64, st.cur_y as f64) {
                OverviewDropOutcome::ClickWindow { workspace, dsurf_id } => {
                    activate_overview_window(st, workspace, dsurf_id);
                }
                OverviewDropOutcome::MoveWindow { dsurf_id, to_workspace, .. } => {
                    for w in &mut st.ws_state.windows {
                        if w.dsurf_id == dsurf_id {
                            w.workspace = to_workspace;
                            w.active = to_workspace == st.ws_state.current_workspace && !w.minimized;
                        }
                    }
                    st.ws_ov_selected = to_workspace;
                    st.ws_ov_hover = OverviewHit::Workspace(to_workspace);
                    let _ = send_wm_command(&format!(
                        "move-window-workspace {} {}",
                        dsurf_id, to_workspace
                    ));
                    render_and_commit_ws_overview(st);
                }
                OverviewDropOutcome::Cancel => {
                    st.ws_ov_hover = overview_hit_for_cursor(st);
                    render_and_commit_ws_overview(st);
                }
            }
        }
    } else if button == 0x111 && state == 1 && st.ws_ov_drag.is_some() {
        st.ws_ov_drag = None;
        render_and_commit_ws_overview(st);
    }
}

unsafe fn handle_panel_button(st: &mut ShellHookState, time_ms: u32, button: u32, state: u32) {
    let docked = is_panel_auto_docked(st);
    let num_ws = st.ws_state.num_workspaces;
    if button == 0x112 && state == 1 && point_in_rect(st.ws_pills.strip_rect, st.cur_x, st.cur_y) {
        close_start_menu(st);
        let _ = send_wm_command("workspace-overview");
        return;
    }
    if button == 0x111 && state == 1 {
        let slot = hit_test_panel_slot_full(
            &st.taskbar,
            st.desktop_w,
            st.desktop_h,
            st.pointer_on_panel,
            st.menu_open,
            st.pinned_apps.len(),
            st.taskbar_windows.len(),
            docked,
            num_ws,
            st.cur_x,
            st.cur_y,
        );
        let win_dsurf = hit_test_window_slot(st, st.cur_x, st.cur_y);
        let pinned_hit = if slot >= 1 {
            st.pinned_apps.get((slot - 1) as usize).cloned()
        } else {
            None
        };
        let win_hit = if win_dsurf != 0 {
            st.taskbar_windows.iter().find(|w| w.dsurf_id == win_dsurf).cloned()
        } else {
            None
        };
        let (px, py) = panel_screen_origin(st);
        let items = build_taskbar_ctx_items(pinned_hit.as_ref(), win_hit.as_ref());
        open_ctx_menu_with_items(st, px + st.cur_x, py + st.cur_y, items, false, true);
        return;
    }
    if st.ctx_menu_open && state == 1 {
        close_desktop_ctx_menu(st);
    }
    if st.spotlight.open && state == 1 {
        close_spotlight(st);
    }
    if button == 0x110
        && state == 1
        && (time_ms.wrapping_sub(st.last_click_time) > 80 || time_ms < st.last_click_time)
    {
        let slot = hit_test_panel_slot_full(
            &st.taskbar,
            st.desktop_w,
            st.desktop_h,
            st.pointer_on_panel,
            st.menu_open,
            st.pinned_apps.len(),
            st.taskbar_windows.len(),
            docked,
            num_ws,
            st.cur_x,
            st.cur_y,
        );
        let win_dsurf = hit_test_window_slot(st, st.cur_x, st.cur_y);
        let ws_hit = hit_test_workspace_pill(&st.ws_pills.rects, st.cur_x, st.cur_y);
        st.last_click_time = time_ms;
        if slot == 0 {
            trigger_start_menu_toggle(st);
            flush_wl_display(st);
        } else if let Some(ws_idx) = ws_hit {
            close_start_menu(st);
            if ws_idx == st.ws_state.current_workspace {
                let _ = send_wm_command("workspace-overview");
            } else {
                let _ = send_wm_command(&format!("workspace {}", ws_idx));
            }
        } else if slot >= 1 {
            if let Some(pin) = st.pinned_apps.get((slot - 1) as usize).cloned() {
                close_start_menu(st);
                let arg_refs: Vec<&str> = pin.args.iter().map(String::as_str).collect();
                spawn_detached(&pin.command, &arg_refs, None);
            }
        } else if win_dsurf != 0 {
            close_start_menu(st);
            let _ = send_wm_command(&format!("toggle-window {}", win_dsurf));
        } else if st.status.bt_on
            && (st.panel_tray_rects.hit_bt(st.cur_x, st.cur_y)
                || (st.panel_tray_rects.bt.is_none()
                    && is_in_panel_bluetooth_tray(
                        &st.taskbar,
                        st.desktop_w,
                        st.desktop_h,
                        st.pointer_on_panel,
                        st.menu_open,
                        st.status.bt_on,
                        st.cur_x,
                        st.cur_y,
                    )))
        {
            close_start_menu(st);
            if Path::new("/usr/local/bin/bes-bluetooth").exists() {
                spawn_detached("/usr/local/bin/bes-bluetooth", &[], None);
            }
        } else if st.panel_tray_rects.hit_vol(st.cur_x, st.cur_y) {
            close_start_menu(st);
            if Path::new("/usr/local/bin/bes-audio").exists() {
                spawn_detached("/usr/local/bin/bes-audio", &[], None);
            }
        } else if st.panel_tray_rects.hit_net(st.cur_x, st.cur_y)
            || (st.panel_tray_rects.net.is_none()
                && is_in_panel_network_tray(
                    &st.taskbar,
                    st.desktop_w,
                    st.desktop_h,
                    st.pointer_on_panel,
                    st.menu_open,
                    st.cur_x,
                    st.cur_y,
                ))
        {
            close_start_menu(st);
            if Path::new("/usr/local/bin/bes-network").exists() {
                spawn_detached("/usr/local/bin/bes-network", &[], None);
            } else if Path::new("/usr/bin/nmtui").exists() {
                spawn_detached("/usr/local/bin/bes-terminal", &["--shell=/usr/bin/nmtui"], None);
            }
        } else {
            close_start_menu(st);
        }
    }
}

unsafe fn handle_desktop_bg_left_button(
    st: &mut ShellHookState,
    serial: u32,
    state: u32,
) {
    if state == 0 {
        if let Some(drag) = st.desktop_drag.take() {
            let was_dragging = drag.dragging;
            let orig_x = drag.orig_x;
            let orig_y = drag.orig_y;
            match finish_desktop_drag(drag, &st.desktop_items, &st.taskbar, st.desktop_w, st.desktop_h)
            {
                DesktopDropAction::MoveToTrash { item_id, path } => {
                    let _ = move_path_to_trash(&path);
                    remove_desktop_pos_and_clear_sel(st, &item_id);
                    render_and_commit_bg(st);
                    return;
                }
                DesktopDropAction::MoveIntoFolder { item_id, src, dest_dir } => {
                    if move_path_into_dir(&src, &dest_dir).is_ok() {
                        remove_desktop_pos_and_clear_sel(st, &item_id);
                    }
                    render_and_commit_bg(st);
                    return;
                }
                DesktopDropAction::MoveToPosition { item_id, x, y } => {
                    if (x - orig_x).abs() > 4.0 || (y - orig_y).abs() > 4.0 {
                        st.desktop_positions.set(item_id, x, y);
                        let _ = save_desktop_positions(&st.desktop_positions);
                        st.last_positions_mtime = desktop_positions_mtime();
                        st.desktop_click.reset();
                    }
                    render_and_commit_bg(st);
                    return;
                }
                DesktopDropAction::Cancel => {
                    if was_dragging {
                        render_and_commit_bg(st);
                        return;
                    }
                }
                DesktopDropAction::None => {}
            }
        }
        handle_pending_dnd_file(st, st.cur_x, st.cur_y, true);
        return;
    }

    if state != 1 {
        return;
    }
    st.last_bg_btn_serial = serial;
    if st.ctx_menu_open {
        close_desktop_ctx_menu(st);
        return;
    }
    if st.menu_open {
        close_start_menu(st);
    }
    if st.spotlight.open {
        close_spotlight(st);
    }

    if st.taskbar.mode == BES_MODE_DOCK
        && st.status.bt_on
        && (st.dock_tray_rects.hit_bt(st.cur_x, st.cur_y)
            || (st.dock_tray_rects.bt.is_none()
                && is_in_dock_transparent_panel_bluetooth_tray(
                    &st.taskbar,
                    st.desktop_w,
                    st.status.bt_on,
                    st.cur_x,
                    st.cur_y,
                )))
    {
        st.desktop_click.reset();
        if Path::new("/usr/local/bin/bes-bluetooth").exists() {
            spawn_detached("/usr/local/bin/bes-bluetooth", &[], None);
        }
        return;
    } else if st.taskbar.mode == BES_MODE_DOCK && st.dock_tray_rects.hit_vol(st.cur_x, st.cur_y) {
        st.desktop_click.reset();
        if Path::new("/usr/local/bin/bes-audio").exists() {
            spawn_detached("/usr/local/bin/bes-audio", &[], None);
        }
        return;
    } else if st.taskbar.mode == BES_MODE_DOCK
        && (st.dock_tray_rects.hit_net(st.cur_x, st.cur_y)
            || (st.dock_tray_rects.net.is_none()
                && is_in_dock_transparent_panel_network_tray(
                    &st.taskbar,
                    st.desktop_w,
                    st.cur_x,
                    st.cur_y,
                )))
    {
        st.desktop_click.reset();
        if Path::new("/usr/local/bin/bes-network").exists() {
            spawn_detached("/usr/local/bin/bes-network", &[], None);
        }
        return;
    }

    refresh_desktop_items(st);
    if let Some(idx) = hit_test_desktop_items(&st.desktop_items, st.cur_x, st.cur_y) {
        let item = st.desktop_items[idx].clone();
        if st.desktop_click.record_click(&item.id) {
            st.desktop_drag = None;
            st.selected_desktop_id = None;
            release_desktop_kbd_focus(st);
            activate_desktop_item(&item);
            render_and_commit_bg(st);
        } else {
            let sel_changed = st.selected_desktop_id.as_deref() != Some(item.id.as_str());
            st.selected_desktop_id = Some(item.id.clone());
            st.desktop_drag = Some(begin_desktop_drag(&item, st.cur_x, st.cur_y));
            st.last_drag_repaint = None;
            ensure_desktop_kbd_focus(st);
            if sel_changed {
                render_and_commit_bg(st);
            }
        }
    } else {
        st.desktop_drag = None;
        st.desktop_click.reset();
        if st.selected_desktop_id.is_some() {
            st.selected_desktop_id = None;
            release_desktop_kbd_focus(st);
            render_and_commit_bg(st);
        }
    }
}

pub(crate) unsafe extern "C" fn my_pointer_button(
    data: *mut c_void,
    pointer: *mut c_void,
    serial: u32,
    time_ms: u32,
    button: u32,
    state: u32,
) {
    let st = &mut *state_ptr();
    if st.ws_sw_active && !st.ws_sw_surface.is_null() && st.active_surface == st.ws_sw_surface {
        if button == 0x110 && state == 1 {
            let hit = switcher_hit_for_cursor(st);
            if hit != 0 {
                let _ = send_wm_command(&format!("switcher-select {}", hit));
            }
        } else if button == 0x111 && state == 1 {
            let _ = send_wm_command("switcher-cancel");
        }
        return;
    }

    if st.ws_ov_open && !st.ws_ov_surface.is_null() && st.active_surface == st.ws_ov_surface {
        handle_overview_button(st, button, state);
        return;
    }

    if !st.ctx_sub_surface.is_null() && st.active_surface == st.ctx_sub_surface {
        if button == 0x110 && state == 1 {
            let hit = hit_test_ctx_layout(&st.ctx_sub_layout, &st.ctx_sub_items, st.cur_x, st.cur_y);
            if hit >= 0 {
                if let Some(item) = st.ctx_sub_items.get(hit as usize).cloned() {
                    if item.enabled {
                        activate_ctx_action(st, item.action);
                    }
                }
            }
        } else if button == 0x111 && state == 1 {
            close_ctx_submenu(st);
        }
        return;
    }

    if !st.ctx_surface.is_null() && st.active_surface == st.ctx_surface {
        if button == 0x110 && state == 1 {
            let hit = hit_test_ctx_layout(&st.ctx_layout, &st.ctx_items, st.cur_x, st.cur_y);
            if hit >= 0 {
                activate_desktop_ctx_item(st, hit);
            }
        } else if button == 0x111 && state == 1 {
            close_desktop_ctx_menu(st);
        }
        return;
    }

    if st.spotlight.open && !st.spotlight.surface.is_null() && st.active_surface == st.spotlight.surface {
        handle_spotlight_button(st, button, state);
        return;
    }

    if !st.menu_surface.is_null() && st.active_surface == st.menu_surface {
        if button == 0x110 && state == 1 {
            if st.ctx_menu_open {
                close_desktop_ctx_menu(st);
                return;
            }
            let hit = rollout_hit_for_cursor(st);
            if hit >= 0 {
                handle_rollout_menu_click(st, hit);
            }
        } else if button == 0x111 && state == 1 {
            let hit = rollout_hit_for_cursor(st);
            if hit >= 0 && hit < MAX_VISIBLE_ROWS as i32 {
                let target_idx = st.menu_scroll + hit as usize;
                if let Some(entry) = st.menu_items.get(target_idx).cloned() {
                    if !entry.is_recent_file {
                        let (px, py) = panel_screen_origin(st);
                        let sx = px + st.menu_x_pos + st.cur_x;
                        let sy = py + st.menu_y_pos + st.cur_y;
                        let items =
                            build_start_menu_app_ctx_items(&entry, is_app_pinned(&entry.app_id));
                        open_ctx_menu_with_items(st, sx, sy, items, true, false);
                    }
                }
            } else if st.ctx_menu_open {
                close_desktop_ctx_menu(st);
            }
        }
        return;
    }

    if !st.panel_surface.is_null() && st.active_surface == st.panel_surface {
        handle_panel_button(st, time_ms, button, state);
        return;
    }

    if !st.bg_surface.is_null() && st.active_surface == st.bg_surface && button == 0x111 {
        if state == 1 {
            if let Some(drag) = st.desktop_drag.take() {
                if drag.dragging {
                    render_and_commit_bg(st);
                    return;
                }
            }
            open_desktop_ctx_menu(st, st.cur_x, st.cur_y);
        }
        return;
    }

    let orig_ptr = st.orig_listener[3];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32, u32, u32);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, pointer, serial, time_ms, button, state);
    }

    if !st.bg_surface.is_null()
        && !st.active_surface.is_null()
        && st.active_surface != st.bg_surface
    {
        return;
    }

    if button == 0x110 {
        handle_desktop_bg_left_button(st, serial, state);
    }
}
