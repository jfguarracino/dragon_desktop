//! Centered Dragon Spotlight Wayland subsurface lifecycle, WM trigger sync, and input handlers.

use crate::config::is_live_iso;
#[cfg(not(test))]
use crate::ctx_menu_hook::close_desktop_ctx_menu;
#[cfg(not(test))]
use crate::desktop_bg::reload_config_state;
use crate::panel_sync::{commit_panel_parent, panel_screen_origin};
#[cfg(not(test))]
use crate::quick_settings::hook::close_quick_settings;
use crate::render::render_spotlight_surface;
#[cfg(not(test))]
use crate::spotlight::parse_spotlight_trigger_seq;
use crate::spotlight::{
    apply_spotlight_key, compute_spotlight_origin, hit_test_spotlight, SpotlightHit,
    SpotlightNavOutcome, SPOTLIGHT_H, SPOTLIGHT_MAX_ROWS, SPOTLIGHT_W,
};
#[cfg(not(test))]
use crate::start_menu_hook::close_start_menu;
use crate::start_menu_hook::{
    create_focus_toplevel, destroy_focus_toplevel, launch_menu_entry,
};
use crate::state::{InternalCairoGuard, ShellHookState, BES_REAL_MARSHAL_FLAGS};
#[cfg(not(test))]
use crate::wl_call::create_panel_subsurface;
use crate::wl_call::{
    acquire_double_shm, apply_saved_cursor, flush_wl_display, mf2, surface_apply_regions,
    surface_attach_damage_commit, surface_detach_and_commit,
};
#[cfg(not(test))]
use crate::ws_overview_hook::close_workspace_overview;
use dragon_common::menu_catalog::{MenuCatalogContext, MenuCategory};
#[cfg(not(test))]
use dragon_common::window_layout::spotlight_trigger_path;
use std::ffi::c_void;

pub(crate) unsafe fn refresh_spotlight_entries(st: &mut ShellHookState) {
    st.spotlight.items = st.menu_cache.filter_entries(
        &MenuCatalogContext::live_default(),
        is_live_iso(),
        MenuCategory::AllApplications,
        &st.spotlight.query,
    );
    let max_scroll = st.spotlight.items.len().saturating_sub(SPOTLIGHT_MAX_ROWS);
    if st.spotlight.scroll > max_scroll {
        st.spotlight.scroll = max_scroll;
    }
    let vis = st
        .spotlight
        .items
        .len()
        .saturating_sub(st.spotlight.scroll)
        .min(SPOTLIGHT_MAX_ROWS);
    if vis == 0 {
        st.spotlight.selected_row = 0;
    } else if st.spotlight.selected_row >= vis {
        st.spotlight.selected_row = vis - 1;
    }
}

pub(crate) unsafe fn render_and_commit_spotlight(st: &mut ShellHookState) {
    if !st.spotlight.open
        || st.spotlight.surface.is_null()
        || st.spotlight.subsurface.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
    {
        return;
    }
    let Some((buf_proxy, map, stride)) = acquire_double_shm(
        &st.wl,
        st.bes_shm,
        &mut st.spotlight.shm,
        &mut st.spotlight.buf_idx,
        SPOTLIGHT_W,
        SPOTLIGHT_H,
    ) else {
        return;
    };

    let _cairo_guard = InternalCairoGuard::enter();
    let theme = st.ensure_theme().clone();
    let icon_color = st.icon_color;
    let origin = compute_spotlight_origin(st.desktop_w, st.desktop_h);
    render_spotlight_surface(
        &st.api,
        &mut st.wp_api,
        map,
        stride,
        &theme,
        icon_color,
        &st.spotlight.query,
        &st.spotlight.items,
        st.spotlight.scroll,
        st.spotlight.selected_row,
        st.spotlight.hover,
        origin,
    );

    let (px, py) = panel_screen_origin(st);
    let (screen_x, screen_y) = origin;
    mf2(
        st.spotlight.subsurface,
        1, /* set_position */
        std::ptr::null(),
        1,
        0,
        screen_x - px,
        screen_y - py,
    );
    surface_apply_regions(st, st.spotlight.surface, None, Some((0, 0, SPOTLIGHT_W, SPOTLIGHT_H)));
    surface_attach_damage_commit(st, st.spotlight.surface, buf_proxy, SPOTLIGHT_W, SPOTLIGHT_H);
    commit_panel_parent(st);
}

pub(crate) unsafe fn close_spotlight(st: &mut ShellHookState) {
    if !st.spotlight.open {
        return;
    }
    st.spotlight.open = false;
    st.spotlight.hover = SpotlightHit::None;
    st.spotlight.scroll_accum = 0;
    destroy_focus_toplevel(st);
    if !st.spotlight.surface.is_null() {
        surface_detach_and_commit(st, st.spotlight.surface);
        commit_panel_parent(st);
    }
    flush_wl_display(st);
}

#[cfg(not(test))]
pub(crate) unsafe fn toggle_spotlight(st: &mut ShellHookState) {
    if st.menu_open {
        close_start_menu(st);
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
    if st.spotlight.open {
        close_spotlight(st);
        return;
    }

    reload_config_state(st);
    if st.spotlight.surface.is_null() {
        let Some((surf, sub)) = create_panel_subsurface(st) else {
            return;
        };
        st.spotlight.surface = surf;
        st.spotlight.subsurface = sub;
    }

    st.spotlight.open = true;
    st.spotlight.query.clear();
    st.spotlight.scroll = 0;
    st.spotlight.scroll_accum = 0;
    st.spotlight.selected_row = 0;
    st.spotlight.hover = SpotlightHit::None;
    refresh_spotlight_entries(st);
    render_and_commit_spotlight(st);
    create_focus_toplevel(st);
    flush_wl_display(st);
}

#[cfg(not(test))]
pub(crate) unsafe fn sync_spotlight_trigger_from_wm(st: &mut ShellHookState) -> bool {
    let Ok(raw) = std::fs::read_to_string(spotlight_trigger_path()) else {
        return false;
    };
    let seq = parse_spotlight_trigger_seq(&raw);
    if seq == 0 || seq == st.spotlight.last_trigger_seq {
        return false;
    }
    st.spotlight.last_trigger_seq = seq;

    let bounce_from_leave = !st.spotlight.open
        && st
            .spotlight
            .closed_by_leave_at
            .is_some_and(|t| t.elapsed().as_millis() < 80);
    st.spotlight.closed_by_leave_at = None;
    if bounce_from_leave {
        return false;
    }
    toggle_spotlight(st);
    true
}

#[inline]
unsafe fn spotlight_hit_for_cursor(st: &ShellHookState) -> SpotlightHit {
    let vis = st
        .spotlight
        .items
        .len()
        .saturating_sub(st.spotlight.scroll)
        .min(SPOTLIGHT_MAX_ROWS);
    hit_test_spotlight(vis, !st.spotlight.query.is_empty(), st.cur_x, st.cur_y)
}

pub(crate) unsafe fn handle_spotlight_key(st: &mut ShellHookState, key: u32, state: u32) {
    let pressed = state == 1 || state == 2;
    let action = st.xkb.decode_key(key, pressed);
    let outcome = apply_spotlight_key(
        &mut st.spotlight.query,
        &mut st.spotlight.scroll,
        &mut st.spotlight.selected_row,
        st.spotlight.items.len(),
        action,
    );
    match outcome {
        SpotlightNavOutcome::NoOp => {}
        SpotlightNavOutcome::Close => close_spotlight(st),
        SpotlightNavOutcome::Redraw => {
            st.spotlight.hover = SpotlightHit::None;
            render_and_commit_spotlight(st);
        }
        SpotlightNavOutcome::QueryChanged => {
            st.spotlight.hover = SpotlightHit::None;
            refresh_spotlight_entries(st);
            render_and_commit_spotlight(st);
        }
        SpotlightNavOutcome::Activate(idx) => {
            let selected = st.spotlight.items.get(idx).cloned();
            close_spotlight(st);
            if let Some(entry) = selected {
                launch_menu_entry(&entry);
            }
        }
    }
}

pub(crate) unsafe fn handle_spotlight_enter(
    st: &mut ShellHookState,
    pointer: *mut c_void,
    serial: u32,
) {
    st.spotlight.hover = spotlight_hit_for_cursor(st);
    render_and_commit_spotlight(st);
    apply_saved_cursor(st, pointer, serial);
}

pub(crate) unsafe fn handle_spotlight_leave(st: &mut ShellHookState) {
    st.spotlight.hover = SpotlightHit::None;
    if st.spotlight.open {
        render_and_commit_spotlight(st);
    }
}

pub(crate) unsafe fn handle_spotlight_motion(st: &mut ShellHookState) {
    let nh = spotlight_hit_for_cursor(st);
    if nh != st.spotlight.hover {
        st.spotlight.hover = nh;
        render_and_commit_spotlight(st);
    }
}

pub(crate) unsafe fn handle_spotlight_button(st: &mut ShellHookState, button: u32, state: u32) {
    if state != 1 {
        return;
    }
    if button == 0x111 {
        close_spotlight(st);
        return;
    }
    if button != 0x110 {
        return;
    }
    match spotlight_hit_for_cursor(st) {
        SpotlightHit::Row(r) => {
            let idx = st.spotlight.scroll + r;
            let selected = st.spotlight.items.get(idx).cloned();
            close_spotlight(st);
            if let Some(entry) = selected {
                launch_menu_entry(&entry);
            }
        }
        SpotlightHit::Clear => {
            st.spotlight.query.clear();
            st.spotlight.scroll = 0;
            st.spotlight.selected_row = 0;
            refresh_spotlight_entries(st);
            render_and_commit_spotlight(st);
        }
        SpotlightHit::Input => {
            if st.focus_surface.is_null() {
                create_focus_toplevel(st);
            }
            render_and_commit_spotlight(st);
        }
        SpotlightHit::None => {}
    }
}

pub(crate) unsafe fn handle_spotlight_axis(st: &mut ShellHookState, axis: u32, value: i32) {
    if axis != 0 {
        return;
    }
    st.spotlight.scroll_accum += value;
    let max_scroll = st.spotlight.items.len().saturating_sub(SPOTLIGHT_MAX_ROWS);
    let mut changed = false;
    while st.spotlight.scroll_accum >= 2048 {
        st.spotlight.scroll_accum -= 2048;
        if st.spotlight.scroll < max_scroll {
            st.spotlight.scroll += 1;
            changed = true;
        }
    }
    while st.spotlight.scroll_accum <= -2048 {
        st.spotlight.scroll_accum += 2048;
        if st.spotlight.scroll > 0 {
            st.spotlight.scroll -= 1;
            changed = true;
        }
    }
    if changed {
        st.spotlight.hover = spotlight_hit_for_cursor(st);
        render_and_commit_spotlight(st);
    }
}
