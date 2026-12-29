//! Rollout Start Menu Wayland subsurface lifecycle, invisible keyboard-focus xdg_toplevel, and clicks.

use crate::config::{
    compute_panel_dimensions_full, is_live_iso, BES_MODE_DOCK, BES_POS_BOTTOM, BES_POS_LEFT,
    BES_POS_TOP,
};
use crate::ctx_menu_hook::close_desktop_ctx_menu;
use crate::desktop_bg::{reload_config_state, render_and_commit_bg};
use crate::menu::{
    hit_test_rollout_menu, MenuFocusPane, HIT_CAT_BASE, HIT_LOCK_SCREEN, HIT_OPEN_BES_STORE,
    HIT_POWER, HIT_SEARCH_BOX, HIT_SEARCH_CLEAR, MAX_VISIBLE_ROWS, MENU_H, MENU_W,
};
use crate::panel_autohide::{autohide_on_overlay_closed, autohide_pin_open};
use crate::panel_sync::{
    is_panel_auto_docked, panel_screen_origin, render_and_commit_panel_fast,
};
use crate::quick_settings::hook::close_quick_settings;
use crate::render::render_rollout_menu_surface;
use crate::spotlight_hook::close_spotlight;
use crate::state::{state_ptr, InternalCairoGuard, ShellHookState, BES_REAL_MARSHAL_FLAGS};
use crate::wl_call::{
    acquire_double_shm, create_panel_subsurface, ensure_shm_buf, flush_wl_display, mf0, mf1, mf2,
    proxy_ver, surface_apply_regions, surface_attach_damage_commit, surface_detach_and_commit,
};
use crate::ws_overview_hook::close_workspace_overview;
use crate::xdg_kbd::{XDG_SURFACE_INTERFACE, XDG_TOPLEVEL_INTERFACE};
use dragon_common::menu_catalog::{MenuAppEntry, MenuCatalogContext, MenuCategory};
use dragon_common::process::spawn_detached;
use std::ffi::c_void;

pub(crate) unsafe fn refresh_menu_entries(st: &mut ShellHookState) {
    st.menu_items = st.menu_cache.filter_entries(
        &MenuCatalogContext::live_default(),
        is_live_iso(),
        st.menu_category,
        &st.menu_search_query,
    );
    let max_scroll = st.menu_items.len().saturating_sub(MAX_VISIBLE_ROWS);
    if st.menu_scroll > max_scroll {
        st.menu_scroll = max_scroll;
    }
    if let Some(row) = st.menu_kbd_row {
        let vis = st.menu_items.len().saturating_sub(st.menu_scroll).min(MAX_VISIBLE_ROWS);
        st.menu_kbd_row = if vis == 0 { None } else { Some(row.min(vis - 1)) };
    }
}

pub(crate) unsafe fn launch_menu_entry(entry: &MenuAppEntry) {
    let arg_refs: Vec<&str> = entry.args.iter().map(String::as_str).collect();
    spawn_detached(&entry.command, &arg_refs, None);
}

pub(crate) unsafe fn render_and_commit_menu(st: &mut ShellHookState) {
    if !st.menu_open || st.menu_surface.is_null() || BES_REAL_MARSHAL_FLAGS.is_null() {
        return;
    }
    let Some((buf_proxy, map, stride)) = acquire_double_shm(
        &st.wl,
        st.bes_shm,
        &mut st.menu_shm,
        &mut st.menu_buf_idx,
        MENU_W,
        MENU_H,
    ) else {
        return;
    };

    let _cairo_guard = InternalCairoGuard::enter();
    let theme = st.ensure_theme().clone();
    let icon_color = st.icon_color;
    let (px, py) = panel_screen_origin(st);
    let menu_origin = (px + st.menu_x_pos, py + st.menu_y_pos);
    render_rollout_menu_surface(
        &st.api,
        &mut st.wp_api,
        map,
        stride,
        &theme,
        icon_color,
        st.taskbar.position,
        st.menu_roll_progress,
        st.menu_hover_idx,
        st.menu_category,
        &st.menu_search_query,
        &st.menu_items,
        st.menu_scroll,
        st.menu_kbd_row,
        st.menu_focus_pane,
        st.menu_search_focused || st.focus_has_kbd_enter,
        menu_origin,
    );

    surface_attach_damage_commit(st, st.menu_surface, buf_proxy, MENU_W, MENU_H);
}

pub(crate) unsafe extern "C" fn on_xdg_wm_base_ping(
    _data: *mut c_void,
    wm_base: *mut c_void,
    serial: u32,
) {
    if !wm_base.is_null() && !BES_REAL_MARSHAL_FLAGS.is_null() {
        mf1(wm_base, 3 /* pong */, std::ptr::null(), 1, 0, serial);
    }
}

unsafe extern "C" fn on_focus_xdg_surface_configure(
    _data: *mut c_void,
    xdg_surface: *mut c_void,
    serial: u32,
) {
    let st = &mut *state_ptr();
    if xdg_surface.is_null() || BES_REAL_MARSHAL_FLAGS.is_null() {
        return;
    }
    mf1(xdg_surface, 4 /* ack_configure */, std::ptr::null(), 1, 0, serial);
    if (!st.menu_open
        && !st.spotlight.open
        && !st.qs.open
        && !st.ctx_menu_open
        && !st.ws_ov_open
        && st.selected_desktop_id.is_none())
        || st.focus_surface.is_null()
        || xdg_surface != st.focus_xdg_surface
    {
        return;
    }

    if !ensure_shm_buf(&st.wl, st.bes_shm, &mut st.focus_shm, 1, 1)
        || st.focus_shm.buffer.is_null()
    {
        return;
    }
    if !st.focus_shm.map.is_null() {
        std::ptr::write_bytes(st.focus_shm.map, 0, 4);
    }
    let buf_proxy = st.focus_shm.buffer;
    surface_apply_regions(st, st.focus_surface, None, Some((0, 0, 0, 0)));
    surface_attach_damage_commit(st, st.focus_surface, buf_proxy, 1, 1);
}

unsafe extern "C" fn on_focus_xdg_toplevel_configure(
    _data: *mut c_void,
    _toplevel: *mut c_void,
    _w: i32,
    _h: i32,
    _states: *mut c_void,
) {}

unsafe extern "C" fn on_focus_xdg_toplevel_close(_data: *mut c_void, _toplevel: *mut c_void) {
    let st = &mut *state_ptr();
    if st.menu_open {
        close_start_menu(st);
    }
    if st.spotlight.open {
        close_spotlight(st);
    }
    if st.qs.open {
        close_quick_settings(st);
    }
    if st.ctx_menu_open {
        close_desktop_ctx_menu(st);
    }
    if st.ws_ov_open {
        close_workspace_overview(st);
    }
    if !st.menu_open
        && !st.spotlight.open
        && !st.qs.open
        && !st.ctx_menu_open
        && !st.ws_ov_open
        && st.selected_desktop_id.is_some()
    {
        st.selected_desktop_id = None;
        st.desktop_drag = None;
        destroy_focus_toplevel(st);
        render_and_commit_bg(st);
    }
}

pub(crate) unsafe fn create_focus_toplevel(st: &mut ShellHookState) {
    destroy_focus_toplevel(st);
    if st.bes_xdg_wm_base.is_null()
        || st.bes_compositor.is_null()
        || st.bes_shm.is_null()
        || st.wl.iface_surface.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
    {
        return;
    }

    let surf = mf1(
        st.bes_compositor,
        0, /* create_surface */
        st.wl.iface_surface,
        proxy_ver(st, st.bes_compositor).min(4),
        0,
        std::ptr::null::<c_void>(),
    );
    if surf.is_null() {
        return;
    }
    surface_apply_regions(st, surf, None, Some((0, 0, 0, 0)));

    let xdg_surf = mf2(
        st.bes_xdg_wm_base,
        2, /* get_xdg_surface */
        &XDG_SURFACE_INTERFACE as *const _ as *const c_void,
        1,
        0,
        std::ptr::null::<c_void>(),
        surf,
    );
    if xdg_surf.is_null() {
        mf0(surf, 0 /* destroy */, std::ptr::null(), proxy_ver(st, surf), 1);
        return;
    }

    st.xdg_surf_listener[0] = on_focus_xdg_surface_configure as *mut c_void;
    if let Some(add) = st.wl.add_listener {
        add(xdg_surf, st.xdg_surf_listener.as_mut_ptr(), std::ptr::null_mut());
    }

    let xdg_top = mf1(
        xdg_surf,
        1, /* get_toplevel */
        &XDG_TOPLEVEL_INTERFACE as *const _ as *const c_void,
        1,
        0,
        std::ptr::null::<c_void>(),
    );
    if xdg_top.is_null() {
        mf0(xdg_surf, 0 /* destroy */, std::ptr::null(), 1, 1);
        mf0(surf, 0 /* destroy */, std::ptr::null(), proxy_ver(st, surf), 1);
        return;
    }

    st.xdg_top_listener[0] = on_focus_xdg_toplevel_configure as *mut c_void;
    st.xdg_top_listener[1] = on_focus_xdg_toplevel_close as *mut c_void;
    if let Some(add) = st.wl.add_listener {
        add(xdg_top, st.xdg_top_listener.as_mut_ptr(), std::ptr::null_mut());
    }

    mf1(xdg_top, 2 /* set_title */, std::ptr::null(), 1, 0, c"BesOS Menu Focus".as_ptr());
    mf1(xdg_top, 3 /* set_app_id */, std::ptr::null(), 1, 0, c"besos-menu-focus".as_ptr());
    let sver = proxy_ver(st, surf);
    mf0(surf, 6 /* commit */, std::ptr::null(), sver, 0);

    st.focus_surface = surf;
    st.focus_xdg_surface = xdg_surf;
    st.focus_xdg_toplevel = xdg_top;
    st.focus_has_kbd_enter = false;
}

pub(crate) unsafe fn destroy_focus_toplevel(st: &mut ShellHookState) {
    st.focus_has_kbd_enter = false;
    if !st.focus_xdg_toplevel.is_null() {
        if !BES_REAL_MARSHAL_FLAGS.is_null() {
            mf0(st.focus_xdg_toplevel, 0 /* destroy */, std::ptr::null(), 1, 1);
        } else if let Some(d) = st.wl.proxy_destroy {
            d(st.focus_xdg_toplevel);
        }
        st.focus_xdg_toplevel = std::ptr::null_mut();
    }
    if !st.focus_xdg_surface.is_null() {
        if !BES_REAL_MARSHAL_FLAGS.is_null() {
            mf0(st.focus_xdg_surface, 0 /* destroy */, std::ptr::null(), 1, 1);
        } else if let Some(d) = st.wl.proxy_destroy {
            d(st.focus_xdg_surface);
        }
        st.focus_xdg_surface = std::ptr::null_mut();
    }
    if !st.focus_surface.is_null() {
        if !BES_REAL_MARSHAL_FLAGS.is_null() {
            let sver = proxy_ver(st, st.focus_surface);
            mf0(st.focus_surface, 0 /* destroy */, std::ptr::null(), sver, 1);
        } else if let Some(d) = st.wl.proxy_destroy {
            d(st.focus_surface);
        }
        st.focus_surface = std::ptr::null_mut();
    }
}

pub(crate) unsafe fn close_start_menu(st: &mut ShellHookState) {
    if !st.menu_open {
        return;
    }
    st.menu_open = false;
    st.menu_hover_idx = -1;
    st.menu_search_focused = false;
    st.menu_kbd_row = None;
    st.menu_focus_pane = MenuFocusPane::Apps;
    destroy_focus_toplevel(st);
    surface_detach_and_commit(st, st.menu_surface);
    autohide_on_overlay_closed(st);
    render_and_commit_panel_fast(st);
    flush_wl_display(st);
}

pub(crate) unsafe fn toggle_rollout_start_menu(st: &mut ShellHookState) {
    if st.spotlight.open {
        close_spotlight(st);
    }
    if st.qs.open {
        close_quick_settings(st);
    }
    if st.ctx_menu_open {
        close_desktop_ctx_menu(st);
    }
    if st.ws_ov_open {
        close_workspace_overview(st);
    }
    if st.menu_open {
        close_start_menu(st);
        return;
    }

    if st.menu_surface.is_null() {
        let Some((surf, sub)) = create_panel_subsurface(st) else {
            spawn_detached("/usr/local/bin/bes-start-menu", &[], None);
            return;
        };
        st.menu_surface = surf;
        st.menu_subsurface = sub;
    }

    autohide_pin_open(st);
    let dim = compute_panel_dimensions_full(
        &st.taskbar,
        st.desktop_w,
        st.desktop_h,
        true,
        true,
        st.pinned_apps.len(),
        st.taskbar_windows.len(),
        is_panel_auto_docked(st),
    );
    match st.taskbar.position {
        BES_POS_BOTTOM => {
            st.menu_x_pos = dim.px.max(8);
            st.menu_y_pos = -(MENU_H + 8);
        }
        BES_POS_TOP => {
            st.menu_x_pos = dim.px.max(8);
            st.menu_y_pos = dim.ph + 8;
        }
        BES_POS_LEFT => {
            st.menu_x_pos = dim.pw + 8;
            st.menu_y_pos = dim.py.max(8);
        }
        _ => {
            st.menu_x_pos = -(MENU_W + 8);
            st.menu_y_pos = dim.py.max(8);
        }
    }

    mf2(st.menu_subsurface, 1 /* set_position */, std::ptr::null(), 1, 0, st.menu_x_pos, st.menu_y_pos);

    st.menu_open = true;
    st.menu_category = MenuCategory::AllApplications;
    st.menu_search_query.clear();
    st.menu_scroll = 0;
    st.menu_scroll_accum = 0;
    st.menu_focus_pane = MenuFocusPane::Apps;
    st.menu_hover_idx = -1;
    st.menu_search_focused = true;
    refresh_menu_entries(st);
    st.menu_kbd_row = if st.menu_items.is_empty() { None } else { Some(0) };
    // Render and commit full Start Menu on Frame 1 before creating the focus toplevel so
    // pixels hit Weston immediately in a single composite pass even with many open windows.
    st.menu_roll_progress = 1.0;
    render_and_commit_menu(st);
    render_and_commit_panel_fast(st);
    create_focus_toplevel(st);
    flush_wl_display(st);
}

pub(crate) unsafe fn trigger_start_menu_toggle(st: &mut ShellHookState) {
    reload_config_state(st);
    if st.taskbar.mode == BES_MODE_DOCK {
        close_start_menu(st);
        spawn_detached("/usr/local/bin/bes-start-menu", &["--mode", "dock", "--toggle"], None);
    } else {
        toggle_rollout_start_menu(st);
    }
}

pub(crate) unsafe fn handle_rollout_menu_click(st: &mut ShellHookState, hit: i32) {
    if hit >= 0 && hit < MAX_VISIBLE_ROWS as i32 {
        let target_idx = st.menu_scroll + hit as usize;
        let selected = st.menu_items.get(target_idx).cloned();
        close_start_menu(st);
        if let Some(entry) = selected {
            launch_menu_entry(&entry);
        }
        return;
    }

    if (HIT_CAT_BASE..HIT_CAT_BASE + MenuCategory::ALL.len() as i32).contains(&hit) {
        let cat_idx = (hit - HIT_CAT_BASE) as usize;
        if let Some(cat) = MenuCategory::from_index(cat_idx) {
            st.menu_category = cat;
            st.menu_search_query.clear();
            st.menu_scroll = 0;
            st.menu_focus_pane = MenuFocusPane::Apps;
            refresh_menu_entries(st);
            st.menu_kbd_row = if st.menu_items.is_empty() { None } else { Some(0) };
            render_and_commit_menu(st);
        }
        return;
    }

    if hit == HIT_SEARCH_BOX {
        st.menu_search_focused = true;
        st.menu_focus_pane = MenuFocusPane::Apps;
        if st.focus_surface.is_null() {
            create_focus_toplevel(st);
        }
        render_and_commit_menu(st);
        return;
    }

    if hit == HIT_SEARCH_CLEAR {
        st.menu_search_query.clear();
        st.menu_scroll = 0;
        st.menu_focus_pane = MenuFocusPane::Apps;
        st.menu_search_focused = true;
        refresh_menu_entries(st);
        st.menu_kbd_row = if st.menu_items.is_empty() { None } else { Some(0) };
        render_and_commit_menu(st);
        return;
    }

    if hit == HIT_OPEN_BES_STORE {
        close_start_menu(st);
        spawn_detached("/usr/local/bin/bes-store", &[], None);
    } else if hit == HIT_LOCK_SCREEN {
        close_start_menu(st);
        spawn_detached("/usr/local/bin/bes-session-lock", &[], None);
    } else if hit == HIT_POWER {
        close_start_menu(st);
        spawn_detached("/usr/local/bin/bes-power", &[], None);
    }
}

#[inline]
pub(crate) unsafe fn rollout_hit_for_cursor(st: &ShellHookState) -> i32 {
    let vis = st.menu_items.len().saturating_sub(st.menu_scroll).min(MAX_VISIBLE_ROWS);
    hit_test_rollout_menu(
        st.menu_category,
        !st.menu_search_query.is_empty(),
        vis,
        st.cur_x,
        st.cur_y,
    )
}
