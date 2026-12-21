//! `Alt+Tab` Window Switcher HUD Wayland subsurface lifecycle and WM state sync.

#[cfg(not(test))]
use crate::ctx_menu_hook::close_desktop_ctx_menu;
use crate::panel_sync::{commit_panel_parent, panel_screen_origin};
#[cfg(not(test))]
use crate::quick_settings::hook::close_quick_settings;
#[cfg(not(test))]
use crate::spotlight_hook::close_spotlight;
#[cfg(not(test))]
use crate::start_menu_hook::close_start_menu;
use crate::state::{InternalCairoGuard, ShellHookState, BES_REAL_MARSHAL_FLAGS};
#[cfg(not(test))]
use crate::wl_call::{create_panel_subsurface, surface_detach_and_commit};
use crate::wl_call::{
    acquire_double_shm, mf2, surface_apply_regions, surface_attach_damage_commit,
};
use crate::workspaces::{
    compute_switcher_layout, hit_test_switcher, render_window_switcher_surface,
};
#[cfg(not(test))]
use crate::ws_overview_hook::{close_workspace_overview, hide_workspace_osd};
#[cfg(not(test))]
use dragon_common::window_layout::load_switcher_state;

#[cfg(not(test))]
unsafe fn ensure_ws_sw_surface(st: &mut ShellHookState) -> bool {
    if !st.ws_sw_surface.is_null() && !st.ws_sw_subsurface.is_null() {
        return true;
    }
    let Some((surf, sub)) = create_panel_subsurface(st) else {
        return false;
    };
    st.ws_sw_surface = surf;
    st.ws_sw_subsurface = sub;
    true
}

pub(crate) unsafe fn render_and_commit_ws_switcher(st: &mut ShellHookState) {
    if !st.ws_sw_active
        || st.ws_sw_state.windows.is_empty()
        || st.ws_sw_surface.is_null()
        || st.ws_sw_subsurface.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
    {
        return;
    }
    let layout = compute_switcher_layout(&st.ws_sw_state, st.desktop_w.max(640));
    let Some((buf_proxy, map, stride)) = acquire_double_shm(
        &st.wl,
        st.bes_shm,
        &mut st.ws_sw_shm,
        &mut st.ws_sw_buf_idx,
        layout.width,
        layout.height,
    ) else {
        return;
    };

    let _cairo_guard = InternalCairoGuard::enter();
    let theme = st.ensure_theme().clone();
    render_window_switcher_surface(
        &st.api,
        &mut st.wp_api,
        map,
        stride,
        &layout,
        &theme,
        &st.ws_sw_state,
        st.ws_sw_hover_dsurf,
    );

    let (px, py) = panel_screen_origin(st);
    let screen_x = (st.desktop_w - layout.width) / 2;
    let screen_y = ((st.desktop_h - layout.height) / 2).max(24);
    mf2(st.ws_sw_subsurface, 1 /* set_position */, std::ptr::null(), 1, 0, screen_x - px, screen_y - py);
    surface_apply_regions(st, st.ws_sw_surface, None, Some((0, 0, layout.width, layout.height)));
    surface_attach_damage_commit(st, st.ws_sw_surface, buf_proxy, layout.width, layout.height);
    commit_panel_parent(st);
}

#[cfg(not(test))]
unsafe fn hide_window_switcher(st: &mut ShellHookState) {
    if !st.ws_sw_active {
        return;
    }
    st.ws_sw_active = false;
    st.ws_sw_hover_dsurf = 0;
    st.ws_sw_scroll_accum = 0;
    if !st.ws_sw_surface.is_null() && !BES_REAL_MARSHAL_FLAGS.is_null() {
        surface_detach_and_commit(st, st.ws_sw_surface);
        commit_panel_parent(st);
    }
}

#[cfg(not(test))]
pub(crate) unsafe fn sync_switcher_state_from_wm(st: &mut ShellHookState) -> bool {
    let Some(snap) = load_switcher_state() else {
        return false;
    };
    let changed = snap.seq != st.ws_sw_last_seq
        || snap.active != st.ws_sw_active
        || snap.selected_index != st.ws_sw_state.selected_index
        || snap.windows != st.ws_sw_state.windows;
    if !changed {
        return false;
    }
    st.ws_sw_last_seq = snap.seq;
    st.ws_sw_state = snap;

    if st.ws_sw_state.active && !st.ws_sw_state.windows.is_empty() {
        if st.ws_ov_open {
            close_workspace_overview(st);
        }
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
        hide_workspace_osd(st);
        if ensure_ws_sw_surface(st) {
            st.ws_sw_active = true;
            render_and_commit_ws_switcher(st);
        }
    } else {
        hide_window_switcher(st);
    }
    true
}

#[inline]
pub(crate) unsafe fn switcher_hit_for_cursor(st: &ShellHookState) -> usize {
    if !st.ws_sw_active || st.ws_sw_state.windows.is_empty() {
        return 0;
    }
    let layout = compute_switcher_layout(&st.ws_sw_state, st.desktop_w.max(640));
    hit_test_switcher(&layout, st.cur_x as f64, st.cur_y as f64).unwrap_or(0)
}
