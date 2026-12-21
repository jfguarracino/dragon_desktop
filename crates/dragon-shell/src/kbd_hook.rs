//! Wayland `wl_keyboard` listener wrappers (keymap, focus enter/leave, key nav, modifiers).

use crate::ctx_actions::activate_desktop_ctx_item;
use crate::ctx_menu_hook::{
    close_ctx_submenu, close_desktop_ctx_menu, open_ctx_submenu, render_and_commit_desktop_ctx_menu,
};
use crate::desktop_bg::{
    activate_desktop_item, refresh_desktop_items, release_desktop_kbd_focus, render_and_commit_bg,
    trash_desktop_item,
};
use crate::desktop_drag::step_desktop_selection;
use crate::menu::{
    apply_rollout_menu_nav, CtxAction, MenuFocusPane, MenuNavOutcome, CTX_HIT_NONE,
};
use crate::quick_settings::hook::{close_quick_settings, handle_qs_key};
use crate::spotlight_hook::{close_spotlight, handle_spotlight_key};
use crate::start_menu_hook::{
    close_start_menu, destroy_focus_toplevel, launch_menu_entry, refresh_menu_entries,
    render_and_commit_menu,
};
#[cfg(not(test))]
use crate::state::PENDING_MENU_TOGGLE;
use crate::state::state_ptr;
use crate::wl_call::flush_wl_display;
use crate::workspaces::{step_overview_selection, OverviewHit, OverviewKeyOutcome};
use crate::ws_overview_hook::{
    activate_overview_workspace, close_workspace_overview, render_and_commit_ws_overview,
};
use crate::xdg_kbd::MenuKeyAction;
use dragon_common::process::spawn_detached;
use std::ffi::{c_int, c_void};
#[cfg(not(test))]
use std::sync::atomic::Ordering;
use std::time::Instant;

pub(crate) unsafe extern "C" fn my_kbd_keymap(
    data: *mut c_void,
    kbd: *mut c_void,
    format: u32,
    fd: c_int,
    size: u32,
) {
    let st = &mut *state_ptr();
    st.xkb.load_keymap_fd(format, fd, size);
    let orig_ptr = st.orig_kbd_listener[0];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, c_int, u32);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, kbd, format, fd, size);
    }
}

pub(crate) unsafe extern "C" fn my_kbd_enter(
    data: *mut c_void,
    kbd: *mut c_void,
    serial: u32,
    surface: *mut c_void,
    keys: *mut c_void,
) {
    let st = &mut *state_ptr();
    st.last_kbd_surface = surface;
    if !st.focus_surface.is_null() && surface == st.focus_surface {
        let was_focused = st.menu_search_focused;
        st.focus_has_kbd_enter = true;
        st.menu_search_focused = true;
        if st.menu_open && !was_focused {
            render_and_commit_menu(st);
            flush_wl_display(st);
        }
        return;
    }
    let orig_ptr = st.orig_kbd_listener[1];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void, *mut c_void);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, kbd, serial, surface, keys);
    }
}

pub(crate) unsafe extern "C" fn my_kbd_leave(
    data: *mut c_void,
    kbd: *mut c_void,
    serial: u32,
    surface: *mut c_void,
) {
    let st = &mut *state_ptr();
    if st.last_kbd_surface == surface {
        st.last_kbd_surface = std::ptr::null_mut();
    }
    if !st.focus_surface.is_null() && surface == st.focus_surface {
        let was_entered = st.focus_has_kbd_enter;
        st.focus_has_kbd_enter = false;
        let on_ctx = (!st.ctx_surface.is_null() && st.active_surface == st.ctx_surface)
            || (!st.ctx_sub_surface.is_null() && st.active_surface == st.ctx_sub_surface);
        if was_entered && st.ctx_menu_open && !on_ctx {
            close_desktop_ctx_menu(st);
        }
        if was_entered && st.menu_open && !on_ctx {
            // Weston sends a synthetic wl_keyboard.leave+enter pair whenever any compositor
            // keybinding fires (e.g., Ctrl+Escape, Alt+F1, Super+Space). Clear any queued
            // SIGUSR2 toggle and record the close timestamp so closing the Start Menu via
            // a keybinding never bounces immediately back open.
            #[cfg(not(test))]
            PENDING_MENU_TOGGLE.store(false, Ordering::Release);
            st.menu_closed_by_leave_at = Some(Instant::now());
            close_start_menu(st);
        }
        if was_entered && st.spotlight.open {
            st.spotlight.closed_by_leave_at = Some(Instant::now());
            close_spotlight(st);
        }
        if was_entered && st.qs.open && st.active_surface != st.qs.surface {
            close_quick_settings(st);
        }
        if was_entered && st.ws_ov_open && st.active_surface != st.ws_ov_surface {
            st.ws_ov_closed_by_leave_at = Some(Instant::now());
            close_workspace_overview(st);
        }
        if was_entered
            && !st.menu_open
            && !st.spotlight.open
            && !st.qs.open
            && !st.ctx_menu_open
            && !st.ws_ov_open
            && st.selected_desktop_id.is_some()
            && (st.bg_surface.is_null() || st.active_surface != st.bg_surface)
        {
            st.selected_desktop_id = None;
            st.desktop_drag = None;
            destroy_focus_toplevel(st);
            render_and_commit_bg(st);
        }
        return;
    }
    let orig_ptr = st.orig_kbd_listener[2];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, kbd, serial, surface);
    }
}

pub(crate) unsafe extern "C" fn my_kbd_key(
    data: *mut c_void,
    kbd: *mut c_void,
    serial: u32,
    time_ms: u32,
    key: u32,
    state: u32,
) {
    let st = &mut *state_ptr();
    if st.ws_ov_open {
        let pressed = state == 1 || state == 2;
        let action = st.xkb.decode_key(key, pressed);
        match step_overview_selection(st.ws_ov_selected, action, st.ws_state.num_workspaces) {
            OverviewKeyOutcome::Close => close_workspace_overview(st),
            OverviewKeyOutcome::Select(next) => {
                if next != st.ws_ov_selected {
                    st.ws_ov_selected = next;
                    st.ws_ov_hover = OverviewHit::Backdrop;
                    render_and_commit_ws_overview(st);
                }
            }
            OverviewKeyOutcome::Activate(target_ws) => activate_overview_workspace(st, target_ws),
            OverviewKeyOutcome::NoOp => {}
        }
        return;
    }

    if st.ctx_menu_open {
        let pressed = state == 1 || state == 2;
        match st.xkb.decode_key(key, pressed) {
            MenuKeyAction::CloseMenu => {
                if st.ctx_sub_open {
                    close_ctx_submenu(st);
                } else {
                    close_desktop_ctx_menu(st);
                }
            }
            MenuKeyAction::MoveLeft => {
                if st.ctx_sub_open {
                    close_ctx_submenu(st);
                }
            }
            MenuKeyAction::MoveRight => {
                if let Some(row) = st.ctx_kbd_row {
                    if let Some(CtxAction::OpenWithSubmenu(path)) =
                        st.ctx_items.get(row).map(|i| i.action.clone())
                    {
                        open_ctx_submenu(st, row, &path);
                    }
                }
            }
            MenuKeyAction::MoveUp => {
                let len = st.ctx_items.len();
                if len > 0 {
                    let mut idx = st.ctx_kbd_row.unwrap_or(len);
                    for _ in 0..len {
                        idx = if idx == 0 { len - 1 } else { idx - 1 };
                        if st.ctx_items[idx].enabled {
                            st.ctx_kbd_row = Some(idx);
                            break;
                        }
                    }
                    st.ctx_hover_idx = CTX_HIT_NONE;
                    render_and_commit_desktop_ctx_menu(st);
                }
            }
            MenuKeyAction::MoveDown => {
                let len = st.ctx_items.len();
                if len > 0 {
                    let mut idx = match st.ctx_kbd_row {
                        Some(r) => (r + 1) % len,
                        None => 0,
                    };
                    for _ in 0..len {
                        if st.ctx_items[idx].enabled {
                            st.ctx_kbd_row = Some(idx);
                            break;
                        }
                        idx = (idx + 1) % len;
                    }
                    st.ctx_hover_idx = CTX_HIT_NONE;
                    render_and_commit_desktop_ctx_menu(st);
                }
            }
            MenuKeyAction::Confirm => {
                let target = st
                    .ctx_kbd_row
                    .or_else(|| st.ctx_items.iter().position(|i| i.enabled));
                if let Some(t) = target {
                    activate_desktop_ctx_item(st, t as i32);
                }
            }
            _ => {}
        }
        return;
    }

    if st.spotlight.open {
        handle_spotlight_key(st, key, state);
        return;
    }
    if st.qs.open {
        handle_qs_key(st, key, state);
        return;
    }

    if st.menu_open {
        let pressed = state == 1 || state == 2;
        let action = st.xkb.decode_key(key, pressed);
        match action {
            MenuKeyAction::CloseMenu => close_start_menu(st),
            MenuKeyAction::Backspace => {
                if st.menu_search_query.pop().is_some() {
                    st.menu_focus_pane = MenuFocusPane::Apps;
                    st.menu_hover_idx = -1;
                    st.menu_scroll = 0;
                    refresh_menu_entries(st);
                    st.menu_kbd_row = if st.menu_items.is_empty() { None } else { Some(0) };
                    render_and_commit_menu(st);
                }
            }
            MenuKeyAction::ClearSearch => {
                if !st.menu_search_query.is_empty() {
                    st.menu_search_query.clear();
                    st.menu_focus_pane = MenuFocusPane::Apps;
                    st.menu_hover_idx = -1;
                    st.menu_scroll = 0;
                    refresh_menu_entries(st);
                    st.menu_kbd_row = if st.menu_items.is_empty() { None } else { Some(0) };
                    render_and_commit_menu(st);
                }
            }
            MenuKeyAction::MoveUp
            | MenuKeyAction::MoveDown
            | MenuKeyAction::MoveLeft
            | MenuKeyAction::MoveRight
            | MenuKeyAction::TabSwitch
            | MenuKeyAction::PageUp
            | MenuKeyAction::PageDown
            | MenuKeyAction::Home
            | MenuKeyAction::End
            | MenuKeyAction::Confirm => {
                let outcome = apply_rollout_menu_nav(
                    &mut st.menu_focus_pane,
                    &mut st.menu_category,
                    &mut st.menu_scroll,
                    &mut st.menu_kbd_row,
                    st.menu_items.len(),
                    !st.menu_search_query.trim().is_empty(),
                    action,
                );
                match outcome {
                    MenuNavOutcome::NoOp => {}
                    MenuNavOutcome::Redraw => {
                        st.menu_hover_idx = -1;
                        render_and_commit_menu(st);
                    }
                    MenuNavOutcome::CategoryChanged(_) => {
                        st.menu_hover_idx = -1;
                        st.menu_search_query.clear();
                        refresh_menu_entries(st);
                        render_and_commit_menu(st);
                    }
                    MenuNavOutcome::ActivateApp(target_idx) => {
                        let selected = st.menu_items.get(target_idx).cloned();
                        close_start_menu(st);
                        if let Some(entry) = selected {
                            launch_menu_entry(&entry);
                        }
                    }
                    MenuNavOutcome::ActivateBesStore => {
                        close_start_menu(st);
                        spawn_detached("/usr/local/bin/bes-store", &[], None);
                    }
                    MenuNavOutcome::ActivateLock => {
                        close_start_menu(st);
                        spawn_detached("/usr/local/bin/bes-session-lock", &[], None);
                    }
                    MenuNavOutcome::ActivatePower => {
                        close_start_menu(st);
                        spawn_detached("/usr/local/bin/bes-power", &[], None);
                    }
                }
            }
            MenuKeyAction::InputChar(ch) => {
                if st.menu_search_query.chars().count() < 48 {
                    st.menu_search_query.push(ch);
                    st.menu_focus_pane = MenuFocusPane::Apps;
                    st.menu_hover_idx = -1;
                    st.menu_scroll = 0;
                    refresh_menu_entries(st);
                    st.menu_kbd_row = if st.menu_items.is_empty() { None } else { Some(0) };
                    render_and_commit_menu(st);
                }
            }
            MenuKeyAction::Delete | MenuKeyAction::Ignore => {}
        }
        return;
    }

    if let Some(sel_id) = st.selected_desktop_id.clone() {
        let pressed = state == 1 || state == 2;
        match st.xkb.decode_key(key, pressed) {
            MenuKeyAction::Delete => {
                refresh_desktop_items(st);
                if let Some(item) = st.desktop_items.iter().find(|it| it.id == sel_id).cloned() {
                    trash_desktop_item(st, &item);
                }
            }
            MenuKeyAction::Confirm => {
                refresh_desktop_items(st);
                if let Some(item) = st.desktop_items.iter().find(|it| it.id == sel_id).cloned() {
                    st.selected_desktop_id = None;
                    st.desktop_drag = None;
                    release_desktop_kbd_focus(st);
                    render_and_commit_bg(st);
                    activate_desktop_item(&item);
                }
            }
            MenuKeyAction::CloseMenu => {
                st.selected_desktop_id = None;
                st.desktop_drag = None;
                release_desktop_kbd_focus(st);
                render_and_commit_bg(st);
            }
            action @ (MenuKeyAction::MoveUp
            | MenuKeyAction::MoveDown
            | MenuKeyAction::MoveLeft
            | MenuKeyAction::MoveRight) => {
                refresh_desktop_items(st);
                if let Some(next_id) = step_desktop_selection(&st.desktop_items, &sel_id, action) {
                    if next_id != sel_id {
                        st.selected_desktop_id = Some(next_id);
                        render_and_commit_bg(st);
                    }
                }
            }
            _ => {}
        }
        return;
    }

    let orig_ptr = st.orig_kbd_listener[3];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32, u32, u32);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, kbd, serial, time_ms, key, state);
    }
}

pub(crate) unsafe extern "C" fn my_kbd_modifiers(
    data: *mut c_void,
    kbd: *mut c_void,
    serial: u32,
    mods_depressed: u32,
    mods_latched: u32,
    mods_locked: u32,
    group: u32,
) {
    let st = &mut *state_ptr();
    st.xkb
        .update_modifiers(mods_depressed, mods_latched, mods_locked, group);
    let orig_ptr = st.orig_kbd_listener[4];
    if !orig_ptr.is_null() {
        type Orig = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, u32, u32, u32, u32);
        let orig: Orig = *(&orig_ptr as *const *mut c_void as *const Orig);
        orig(data, kbd, serial, mods_depressed, mods_latched, mods_locked, group);
    }
}
