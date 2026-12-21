//! GTK signal callbacks, 15-second safe revert banner, brightness controls, and hotplug timer for Display Settings.

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;
use dragon_common::brightness::{
    apply_screen_brightness, get_current_brightness, step_screen_brightness,
};

use crate::display::*;

use super::state::{
    apply_brightness_labels, rebuild_monitor_widgets, set_status_text,
    update_display_controls_from_state, DISPLAY_UI, REVERT_TIMEOUT_SECS,
};

unsafe fn step_brightness_ui(delta: i32) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        let info = step_screen_brightness(delta);
        apply_brightness_labels(s, &info, true);
        set_status_text(
            s,
            &format!(
                "Screen brightness set to {}% ({}).",
                info.pct,
                info.backend.display_label()
            ),
        );
    }
}

pub(crate) unsafe extern "C" fn on_brightness_slider_changed(
    range: *mut c_void,
    _data: *mut c_void,
) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        if s.is_syncing {
            return;
        }
        let val = gtk_range_get_value(range).round().clamp(10.0, 100.0) as u32;
        if val == s.last_brightness_pct {
            return;
        }
        let info = apply_screen_brightness(val);
        apply_brightness_labels(s, &info, false);
        set_status_text(
            s,
            &format!(
                "Screen brightness set to {}% ({}).",
                info.pct,
                info.backend.display_label()
            ),
        );
    }
}

pub(crate) unsafe extern "C" fn on_brightness_dec_clicked(_btn: *mut c_void, _data: *mut c_void) {
    step_brightness_ui(-10);
}

pub(crate) unsafe extern "C" fn on_brightness_inc_clicked(_btn: *mut c_void, _data: *mut c_void) {
    step_brightness_ui(10);
}

/// 1-second timer handling hardware brightness sync, 15s safe revert countdown, and 2s hotplug watcher.
pub(crate) unsafe extern "C" fn on_display_poll_timer(_data: *mut c_void) -> gboolean {
    let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) else {
        return 0;
    };

    let info = get_current_brightness();
    if info.pct != s.last_brightness_pct {
        apply_brightness_labels(s, &info, true);
    }

    if s.revert_countdown_secs > 0 {
        s.revert_countdown_secs -= 1;
        if s.revert_countdown_secs == 0 {
            revert_to_previous_display_config();
            return 1;
        }
        let prompt = format!(
            "Keep these display settings? Automatically reverting in {}s...",
            s.revert_countdown_secs
        );
        gtk_label_set_text(s.lbl_revert_prompt, cstr(&prompt).as_ptr());
    }

    // Automatic hotplug watcher every 2 seconds (never clobbers edits unless connectors changed).
    s.poll_tick = s.poll_tick.wrapping_add(1);
    if s.poll_tick % 2 == 0 && s.revert_countdown_secs == 0 {
        let fresh = detect_system_displays_with_reprobe(false);
        let fresh_names: Vec<String> = fresh.displays.iter().map(|d| d.name.clone()).collect();
        if fresh_names != s.last_connected_names {
            let prev_selected = s
                .display_config
                .displays
                .get(s.selected_display_idx)
                .map(|d| d.name.clone());
            s.last_connected_names = fresh_names;
            s.display_config = fresh.clone();
            s.last_applied_config = fresh;
            s.has_pending_changes = false;
            s.selected_display_idx = prev_selected
                .and_then(|n| s.display_config.displays.iter().position(|d| d.name == n))
                .unwrap_or(0);
            rebuild_monitor_widgets();
            update_display_controls_from_state();
            let count = s.display_config.displays.iter().filter(|d| d.connected).count();
            set_status_text(
                s,
                &format!("Display change detected: {count} connected display(s)."),
            );
        }
    }

    1
}

pub(crate) unsafe extern "C" fn on_display_window_destroy(_w: *mut c_void, _d: *mut c_void) {
    DISPLAY_UI = None;
    gtk_main_quit();
}

pub(super) unsafe extern "C" fn on_click_monitor_card(
    _widget: *mut c_void,
    _event: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    let idx = data as usize;
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        if idx < s.display_config.displays.len() {
            s.selected_display_idx = idx;
            update_display_controls_from_state();
        }
    }
    0
}

pub(crate) unsafe extern "C" fn on_display_mode_changed(_widget: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        if s.is_syncing {
            return;
        }
        let idx = gtk_combo_box_get_active(s.combo_disp_mode);
        s.display_config.mode = if idx == 1 {
            DisplayLayoutMode::Mirrored
        } else {
            DisplayLayoutMode::Expanded
        };
        s.has_pending_changes = true;
        recalculate_positions(&mut s.display_config);
        update_display_controls_from_state();
        set_status_text(
            s,
            &format!(
                "Multi-display mode: {}. Click 'Apply Display Settings' to apply live.",
                s.display_config.mode.display_name()
            ),
        );
    }
}

pub(crate) unsafe extern "C" fn on_select_display_changed(_widget: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        if s.is_syncing {
            return;
        }
        let idx = gtk_combo_box_get_active(s.combo_select_display);
        if idx >= 0 && (idx as usize) < s.display_config.displays.len() {
            s.selected_display_idx = idx as usize;
            update_display_controls_from_state();
        }
    }
}

pub(crate) unsafe extern "C" fn on_toggle_display_active(
    _widget: *mut c_void,
    state: gboolean,
    _data: *mut c_void,
) -> gboolean {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        if s.is_syncing {
            return 0;
        }
        let active = state != 0;
        let idx = s.selected_display_idx;
        let enabled_count = s.display_config.displays.iter().filter(|d| d.enabled).count();
        if !active && enabled_count <= 1 {
            update_display_controls_from_state();
            set_status_text(s, "At least one display must remain active.");
            return 1;
        }
        if let Some(d) = s.display_config.displays.get_mut(idx) {
            d.enabled = active;
            if !active && d.is_primary {
                d.is_primary = false;
                if let Some(next) = s.display_config.displays.iter_mut().find(|disp| disp.enabled) {
                    next.is_primary = true;
                    s.display_config.primary = next.name.clone();
                }
            }
        }
        s.has_pending_changes = true;
        recalculate_positions(&mut s.display_config);
        update_display_controls_from_state();
        set_status_text(
            s,
            "Display active state updated. Click 'Apply Display Settings' to apply live.",
        );
    }
    0
}

pub(crate) unsafe extern "C" fn on_click_make_primary(_widget: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        let Some(target_name) = s
            .display_config
            .displays
            .get(s.selected_display_idx)
            .map(|d| d.name.clone())
        else {
            return;
        };
        for d in &mut s.display_config.displays {
            d.is_primary = d.name == target_name;
            if d.is_primary {
                d.enabled = true;
            }
        }
        s.display_config.primary = target_name.clone();
        s.has_pending_changes = true;
        recalculate_positions(&mut s.display_config);
        rebuild_monitor_widgets();
        update_display_controls_from_state();
        set_status_text(
            s,
            &format!(
                "Primary display set to '{target_name}'. Click 'Apply Display Settings' to apply live."
            ),
        );
    }
}

pub(crate) unsafe extern "C" fn on_change_resolution(_widget: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        if s.is_syncing {
            return;
        }
        let idx = gtk_combo_box_get_active(s.combo_disp_res);
        if idx >= 0 && (idx as usize) < s.current_res_options.len() {
            let (w, h) = s.current_res_options[idx as usize];
            let sel_idx = s.selected_display_idx;
            if let Some(d) = s.display_config.displays.get_mut(sel_idx) {
                d.resolution = (w, h);
                let rates = refresh_rates_for_resolution(d, w, h);
                if !rates.contains(&d.refresh_rate) {
                    if let Some(&first_rate) = rates.first() {
                        d.refresh_rate = first_rate;
                    }
                }
            }
            s.has_pending_changes = true;
            recalculate_positions(&mut s.display_config);
            update_display_controls_from_state();
            set_status_text(
                s,
                &format!("Resolution set to {w} × {h}. Click 'Apply Display Settings' to apply live."),
            );
        }
    }
}

pub(crate) unsafe extern "C" fn on_change_refresh_rate(_widget: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        if s.is_syncing {
            return;
        }
        let idx = gtk_combo_box_get_active(s.combo_disp_rate);
        if idx >= 0 && (idx as usize) < s.current_rate_options.len() {
            let rate = s.current_rate_options[idx as usize];
            let sel_idx = s.selected_display_idx;
            if let Some(d) = s.display_config.displays.get_mut(sel_idx) {
                d.refresh_rate = rate;
            }
            s.has_pending_changes = true;
            update_display_controls_from_state();
            set_status_text(
                s,
                &format!("Refresh rate set to {rate} Hz. Click 'Apply Display Settings' to apply live."),
            );
        }
    }
}

pub(crate) unsafe extern "C" fn on_change_rotation(_widget: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        if s.is_syncing {
            return;
        }
        let rot = match gtk_combo_box_get_active(s.combo_disp_rot) {
            1 => DisplayRotation::Clockwise90,
            2 => DisplayRotation::Inverted180,
            3 => DisplayRotation::CounterClockwise270,
            _ => DisplayRotation::Normal,
        };
        let sel_idx = s.selected_display_idx;
        if let Some(d) = s.display_config.displays.get_mut(sel_idx) {
            d.rotation = rot;
        }
        s.has_pending_changes = true;
        recalculate_positions(&mut s.display_config);
        update_display_controls_from_state();
        set_status_text(
            s,
            &format!(
                "Rotation set to {}. Click 'Apply Display Settings' to apply live.",
                rot.display_name()
            ),
        );
    }
}

pub(crate) unsafe extern "C" fn on_change_scale(_widget: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        if s.is_syncing {
            return;
        }
        let idx = gtk_combo_box_get_active(s.combo_disp_scale);
        if idx >= 0 && (idx as usize) < STANDARD_SCALES.len() {
            let (scale_val, _) = STANDARD_SCALES[idx as usize];
            let sel_idx = s.selected_display_idx;
            if let Some(d) = s.display_config.displays.get_mut(sel_idx) {
                d.scale = scale_val;
            }
            s.has_pending_changes = true;
            recalculate_positions(&mut s.display_config);
            update_display_controls_from_state();
            set_status_text(
                s,
                &format!(
                    "UI scale set to {:.0}%. Click 'Apply Display Settings' to apply live.",
                    scale_val * 100.0
                ),
            );
        }
    }
}

pub(crate) unsafe extern "C" fn on_click_apply_displays(_widget: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        let changed_visual = s.display_config != s.last_applied_config;
        match apply_display_config_detailed(&s.display_config) {
            Ok(detail) => {
                s.has_pending_changes = false;
                let live_after = detect_system_displays_with_reprobe(false);
                if !live_after.displays.is_empty() {
                    let prev_sel = s
                        .display_config
                        .displays
                        .get(s.selected_display_idx)
                        .map(|d| d.name.clone());
                    s.display_config = live_after;
                    s.last_connected_names = s
                        .display_config
                        .displays
                        .iter()
                        .map(|d| d.name.clone())
                        .collect();
                    s.selected_display_idx = prev_sel
                        .and_then(|n| s.display_config.displays.iter().position(|d| d.name == n))
                        .unwrap_or(0);
                    rebuild_monitor_widgets();
                    update_display_controls_from_state();
                }

                set_status_text(s, &format!("✓ {detail}"));

                if changed_visual {
                    s.revert_countdown_secs = REVERT_TIMEOUT_SECS;
                    let prompt = format!(
                        "Keep these display settings? Automatically reverting in {}s...",
                        s.revert_countdown_secs
                    );
                    gtk_label_set_text(s.lbl_revert_prompt, cstr(&prompt).as_ptr());
                    gtk_widget_show_all(s.box_revert_bar);
                } else {
                    s.last_applied_config = s.display_config.clone();
                }
            }
            Err(e) => {
                set_status_text(s, &format!("⚠ Failed to apply display settings: {e}"));
            }
        }
    }
}

pub(crate) unsafe extern "C" fn on_click_keep_changes(_widget: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        s.revert_countdown_secs = 0;
        s.last_applied_config = s.display_config.clone();
        gtk_widget_hide(s.box_revert_bar);
        set_status_text(s, "✓ Display settings kept and saved.");
    }
}

pub(crate) unsafe extern "C" fn on_click_revert_changes(_widget: *mut c_void, _data: *mut c_void) {
    revert_to_previous_display_config();
}

unsafe fn revert_to_previous_display_config() {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        s.revert_countdown_secs = 0;
        gtk_widget_hide(s.box_revert_bar);
        let prev = s.last_applied_config.clone();
        let _ = apply_display_config_detailed(&prev);
        s.display_config = prev;
        s.has_pending_changes = false;
        rebuild_monitor_widgets();
        update_display_controls_from_state();
        set_status_text(s, "↺ Reverted to previous display configuration.");
    }
}

pub(crate) unsafe extern "C" fn on_click_detect_displays(_widget: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        let prev_sel = s
            .display_config
            .displays
            .get(s.selected_display_idx)
            .map(|d| d.name.clone());
        let fresh = detect_system_displays_with_reprobe(true);
        s.display_config = fresh.clone();
        s.last_applied_config = fresh;
        s.last_connected_names = s
            .display_config
            .displays
            .iter()
            .map(|d| d.name.clone())
            .collect();
        s.has_pending_changes = false;
        s.revert_countdown_secs = 0;
        gtk_widget_hide(s.box_revert_bar);
        s.selected_display_idx = prev_sel
            .and_then(|n| s.display_config.displays.iter().position(|d| d.name == n))
            .unwrap_or(0);

        rebuild_monitor_widgets();
        update_display_controls_from_state();

        let count = s.display_config.displays.iter().filter(|d| d.connected).count();
        let names = s
            .display_config
            .displays
            .iter()
            .map(|d| d.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        set_status_text(s, &format!("✓ Detected {count} connected display(s): {names}."));
    }
}
