//! Quick Settings Popover Wayland subsurface lifecycle, smooth slider drag, and input handlers.

use super::actions::{
    apply_brightness_pct, apply_volume_pct, disable_wifi_radio, enable_wifi_and_open_settings,
    launch_appearance_settings, launch_audio_applet, launch_bluetooth_applet, launch_lock_screen,
    launch_network_applet, launch_power_dialog, read_night_light_active, toggle_bluetooth_radio,
    toggle_dark_mode, toggle_glass_mode, toggle_night_light, toggle_volume_mute,
};
use super::render::render_quick_settings_surface;
use super::{
    compute_quick_settings_origin, hit_test_quick_settings, slider_x_to_pct, QsHit, QsSlider, QS_H,
    QS_W,
};
use crate::config::compute_panel_dimensions_full;
use crate::ctx_menu_hook::close_desktop_ctx_menu;
use crate::desktop_bg::reload_config_state;
use crate::panel_autohide::{
    autohide_on_overlay_closed, autohide_pin_open, panel_is_hidden_strip,
};
use crate::panel_sync::{
    commit_panel_parent, is_panel_auto_docked, panel_screen_origin, render_and_commit_panel_fast,
};
use crate::spotlight_hook::close_spotlight;
use crate::start_menu_hook::{close_start_menu, create_focus_toplevel, destroy_focus_toplevel};
use crate::state::{InternalCairoGuard, ShellHookState, BES_REAL_MARSHAL_FLAGS};
use crate::status::{refresh_system_live_status, NET_WIFI, NET_WIRED};
use crate::wl_call::{
    acquire_double_shm, apply_saved_cursor, create_panel_subsurface, flush_wl_display, mf2,
    surface_apply_regions, surface_attach_damage_commit, surface_detach_and_commit,
};
use crate::ws_overview_hook::close_workspace_overview;
use crate::xdg_kbd::MenuKeyAction;
use dragon_common::brightness::get_current_brightness;
use std::ffi::c_void;

pub(crate) unsafe fn render_and_commit_quick_settings(st: &mut ShellHookState) {
    if !st.qs.open
        || st.qs.surface.is_null()
        || st.qs.subsurface.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
    {
        return;
    }
    let Some((buf_proxy, map, stride)) = acquire_double_shm(
        &st.wl,
        st.bes_shm,
        &mut st.qs.shm,
        &mut st.qs.buf_idx,
        QS_W,
        QS_H,
    ) else {
        return;
    };

    let docked = is_panel_auto_docked(st);
    let shown = !panel_is_hidden_strip(st);
    let dim = compute_panel_dimensions_full(
        &st.taskbar,
        st.desktop_w,
        st.desktop_h,
        shown,
        false,
        st.pinned_apps.len(),
        st.taskbar_windows.len(),
        docked,
    );
    let origin = compute_quick_settings_origin(&st.taskbar, dim, st.desktop_w, st.desktop_h);
    st.qs.screen_origin = origin;

    let _cairo_guard = InternalCairoGuard::enter();
    let theme = st.ensure_theme().clone();
    render_quick_settings_surface(
        &st.api,
        &st.wp_api,
        map,
        stride,
        &theme,
        st.status,
        st.qs.night_light_on,
        st.qs.brightness_pct,
        st.qs.hover,
        origin,
    );

    let (px, py) = panel_screen_origin(st);
    mf2(
        st.qs.subsurface,
        1, /* set_position */
        std::ptr::null(),
        1,
        0,
        origin.0 - px,
        origin.1 - py,
    );
    surface_apply_regions(st, st.qs.surface, None, Some((0, 0, QS_W, QS_H)));
    surface_attach_damage_commit(st, st.qs.surface, buf_proxy, QS_W, QS_H);
    commit_panel_parent(st);
}

pub(crate) unsafe fn close_quick_settings(st: &mut ShellHookState) {
    if !st.qs.open {
        return;
    }
    st.qs.open = false;
    st.qs.hover = QsHit::None;
    st.qs.dragging_slider = None;
    st.qs.scroll_accum = 0;
    destroy_focus_toplevel(st);
    if !st.qs.surface.is_null() {
        surface_detach_and_commit(st, st.qs.surface);
    }
    autohide_on_overlay_closed(st);
    render_and_commit_panel_fast(st);
    flush_wl_display(st);
}

pub(crate) unsafe fn toggle_quick_settings(st: &mut ShellHookState) {
    if st.menu_open {
        close_start_menu(st);
    }
    if st.spotlight.open {
        close_spotlight(st);
    }
    if st.ctx_menu_open {
        close_desktop_ctx_menu(st);
    }
    if st.ws_ov_open {
        close_workspace_overview(st);
    }
    if st.qs.open {
        close_quick_settings(st);
        return;
    }

    reload_config_state(st);
    st.status = refresh_system_live_status();
    st.qs.night_light_on = read_night_light_active();
    st.qs.brightness_pct = get_current_brightness().pct as i32;

    if st.qs.surface.is_null() {
        let Some((surf, sub)) = create_panel_subsurface(st) else {
            return;
        };
        st.qs.surface = surf;
        st.qs.subsurface = sub;
    }

    autohide_pin_open(st);
    st.qs.open = true;
    st.qs.hover = QsHit::None;
    st.qs.dragging_slider = None;
    st.qs.scroll_accum = 0;
    render_and_commit_quick_settings(st);
    render_and_commit_panel_fast(st);
    create_focus_toplevel(st);
    flush_wl_display(st);
}

unsafe fn apply_slider_at_cursor(st: &mut ShellHookState, slider: QsSlider) {
    match slider {
        QsSlider::Volume => {
            let pct = slider_x_to_pct(st.cur_x, 0, 100);
            if pct != st.status.vol_pct || (pct > 0 && st.status.vol_muted) {
                st.status.vol_pct = pct;
                st.status.vol_muted = pct == 0;
                apply_volume_pct(pct);
                render_and_commit_quick_settings(st);
                render_and_commit_panel_fast(st);
            }
        }
        QsSlider::Brightness => {
            let pct = slider_x_to_pct(st.cur_x, 10, 100);
            if pct != st.qs.brightness_pct {
                st.qs.brightness_pct = apply_brightness_pct(pct);
                render_and_commit_quick_settings(st);
            }
        }
    }
}

pub(crate) unsafe fn handle_qs_key(st: &mut ShellHookState, key: u32, state: u32) {
    let pressed = state == 1 || state == 2;
    if matches!(st.xkb.decode_key(key, pressed), MenuKeyAction::CloseMenu) {
        close_quick_settings(st);
    }
}

pub(crate) unsafe fn handle_qs_enter(st: &mut ShellHookState, pointer: *mut c_void, serial: u32) {
    st.qs.hover = hit_test_quick_settings(st.cur_x, st.cur_y);
    render_and_commit_quick_settings(st);
    apply_saved_cursor(st, pointer, serial);
}

pub(crate) unsafe fn handle_qs_leave(st: &mut ShellHookState) {
    st.qs.hover = QsHit::None;
    st.qs.dragging_slider = None;
    if st.qs.open {
        render_and_commit_quick_settings(st);
    }
}

pub(crate) unsafe fn handle_qs_motion(st: &mut ShellHookState) {
    if let Some(slider) = st.qs.dragging_slider {
        apply_slider_at_cursor(st, slider);
        return;
    }
    let nh = hit_test_quick_settings(st.cur_x, st.cur_y);
    if nh != st.qs.hover {
        st.qs.hover = nh;
        render_and_commit_quick_settings(st);
    }
}

pub(crate) unsafe fn handle_qs_button(st: &mut ShellHookState, button: u32, state: u32) {
    if state == 0 {
        st.qs.dragging_slider = None;
        return;
    }
    if state != 1 {
        return;
    }
    let hit = hit_test_quick_settings(st.cur_x, st.cur_y);
    if button == 0x111 {
        // Right-click opens full settings applet for network/bluetooth/audio controls.
        match hit {
            QsHit::ToggleWifi => {
                close_quick_settings(st);
                launch_network_applet();
            }
            QsHit::ToggleBluetooth => {
                close_quick_settings(st);
                launch_bluetooth_applet();
            }
            QsHit::VolMute | QsHit::VolSlider => {
                close_quick_settings(st);
                launch_audio_applet();
            }
            _ => close_quick_settings(st),
        }
        return;
    }
    if button != 0x110 {
        return;
    }

    match hit {
        QsHit::ToggleGlass => toggle_glass_mode(),
        QsHit::ToggleWifi => {
            if st.status.net_kind == NET_WIRED {
                close_quick_settings(st);
                launch_network_applet();
            } else if st.status.net_kind == NET_WIFI {
                disable_wifi_radio();
                st.status.net_kind = 0;
                st.status.wifi_radio_on = false;
                render_and_commit_quick_settings(st);
                render_and_commit_panel_fast(st);
            } else if st.status.wifi_radio_on {
                close_quick_settings(st);
                launch_network_applet();
            } else {
                st.status.wifi_radio_on = true;
                close_quick_settings(st);
                enable_wifi_and_open_settings();
            }
        }
        QsHit::ToggleBluetooth => {
            let was_on = st.status.bt_on;
            toggle_bluetooth_radio(was_on);
            st.status.bt_on = !was_on;
            if !st.status.bt_on {
                st.status.bt_connected = false;
            }
            render_and_commit_quick_settings(st);
            render_and_commit_panel_fast(st);
        }
        QsHit::ToggleNightLight => {
            st.qs.night_light_on = !st.qs.night_light_on;
            toggle_night_light(st.qs.night_light_on);
            render_and_commit_quick_settings(st);
        }
        QsHit::ToggleDarkMode => toggle_dark_mode(),
        QsHit::VolMute => {
            let was_muted = st.status.vol_muted;
            toggle_volume_mute(st.status.vol_pct, was_muted);
            st.status.vol_muted = !was_muted;
            render_and_commit_quick_settings(st);
            render_and_commit_panel_fast(st);
        }
        QsHit::VolSlider => {
            st.qs.dragging_slider = Some(QsSlider::Volume);
            apply_slider_at_cursor(st, QsSlider::Volume);
        }
        QsHit::BrightSlider => {
            st.qs.dragging_slider = Some(QsSlider::Brightness);
            apply_slider_at_cursor(st, QsSlider::Brightness);
        }
        QsHit::OpenSettings => {
            close_quick_settings(st);
            launch_appearance_settings();
        }
        QsHit::LockScreen => {
            close_quick_settings(st);
            launch_lock_screen();
        }
        QsHit::PowerMenu => {
            close_quick_settings(st);
            launch_power_dialog();
        }
        QsHit::None => {}
    }
}

pub(crate) unsafe fn handle_qs_axis(st: &mut ShellHookState, axis: u32, value: i32) {
    if axis != 0 {
        return;
    }
    let hit = hit_test_quick_settings(st.cur_x, st.cur_y);
    let slider = match hit {
        QsHit::VolSlider | QsHit::VolMute => QsSlider::Volume,
        QsHit::BrightSlider => QsSlider::Brightness,
        _ => return,
    };
    st.qs.scroll_accum += value;
    let mut delta = 0i32;
    while st.qs.scroll_accum >= 1024 {
        st.qs.scroll_accum -= 1024;
        delta -= 5;
    }
    while st.qs.scroll_accum <= -1024 {
        st.qs.scroll_accum += 1024;
        delta += 5;
    }
    if delta == 0 {
        return;
    }
    match slider {
        QsSlider::Volume => {
            let next = (st.status.vol_pct + delta).clamp(0, 100);
            st.status.vol_pct = next;
            st.status.vol_muted = next == 0;
            apply_volume_pct(next);
            render_and_commit_quick_settings(st);
            render_and_commit_panel_fast(st);
        }
        QsSlider::Brightness => {
            let next = (st.qs.brightness_pct + delta).clamp(10, 100);
            st.qs.brightness_pct = apply_brightness_pct(next);
            render_and_commit_quick_settings(st);
        }
    }
}
