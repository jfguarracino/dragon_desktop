//! GTK3 signal callbacks and live color-temperature synchronization for `bes-redshift`.

use std::cell::Cell;
use std::ffi::{c_void, CStr};

use dragon_ui::gtk_sys::*;
use dragon_common::color_temp::KELVIN_NEUTRAL;

use crate::config::{
    intensity_to_kelvin, save_config, should_filter_be_active, warmth_descriptor, RedshiftConfig,
};
use crate::engine::{apply_color_temperature_kelvin, apply_hardware_filter, sync_scheduler_daemon};

#[derive(Clone, Copy)]
pub struct RedshiftUiState {
    pub switch_enabled: *mut c_void,
    pub scale_intensity: *mut c_void,
    pub label_intensity: *mut c_void,
    pub radio_off: *mut c_void,
    pub radio_always: *mut c_void,
    pub radio_fixed: *mut c_void,
    pub radio_system: *mut c_void,
    pub entry_start: *mut c_void,
    pub entry_end: *mut c_void,
    pub box_fixed_times: *mut c_void,
    pub label_status: *mut c_void,
}

thread_local! {
    static RS_UI: Cell<Option<RedshiftUiState>> = const { Cell::new(None) };
    static SYNCING: Cell<bool> = const { Cell::new(false) };
}

pub fn set_ui_state(state: RedshiftUiState) {
    RS_UI.set(Some(state));
}

unsafe fn read_entry_or_default(entry: *mut c_void, fallback: &str) -> String {
    let ptr = gtk_entry_get_text(entry);
    if ptr.is_null() {
        return fallback.to_string();
    }
    let s = CStr::from_ptr(ptr).to_string_lossy().trim().to_string();
    if s.is_empty() { fallback.to_string() } else { s }
}

unsafe fn read_ui_config(ui: &RedshiftUiState) -> RedshiftConfig {
    let is_off = gtk_toggle_button_get_active(ui.radio_off) != 0;
    let enabled = !is_off && (gtk_switch_get_active(ui.switch_enabled) != 0);
    let intensity = (gtk_range_get_value(ui.scale_intensity).round() as u32).min(100);

    let mode = if is_off || !enabled {
        "off"
    } else if gtk_toggle_button_get_active(ui.radio_always) != 0 {
        "always"
    } else if gtk_toggle_button_get_active(ui.radio_fixed) != 0 {
        "fixed"
    } else if gtk_toggle_button_get_active(ui.radio_system) != 0 {
        "system_time"
    } else {
        "always"
    }
    .to_string();

    RedshiftConfig {
        enabled,
        intensity,
        temperature: intensity_to_kelvin(intensity),
        mode,
        start_time: read_entry_or_default(ui.entry_start, "20:00"),
        end_time: read_entry_or_default(ui.entry_end, "07:00"),
    }
}

unsafe fn set_status_text(ui: &RedshiftUiState, text: &str) {
    gtk_label_set_text(ui.label_status, cstr(text).as_ptr());
}

pub unsafe extern "C" fn on_scale_changed(_scale: *mut c_void, _data: *mut c_void) {
    let Some(ui) = RS_UI.get() else { return };
    let val = (gtk_range_get_value(ui.scale_intensity).round() as u32).min(100);
    let kelvin = intensity_to_kelvin(val);
    let text = format!("{}% ({}K — {})", val, kelvin, warmth_descriptor(val));
    gtk_label_set_text(ui.label_intensity, cstr(&text).as_ptr());
    if SYNCING.get() {
        return;
    }
    let cfg = read_ui_config(&ui);
    if cfg.enabled && cfg.mode != "off" {
        let _ = apply_color_temperature_kelvin(kelvin);
        set_status_text(&ui, &format!("Live blue-light filter active: {}K ({}%)", kelvin, val));
    }
}

pub unsafe extern "C" fn on_rs_mode_toggled(btn: *mut c_void, _data: *mut c_void) {
    // Radio groups emit `toggled` for both the deactivated and activated buttons; act on the active one.
    if gtk_toggle_button_get_active(btn) == 0 || SYNCING.get() {
        return;
    }
    let Some(ui) = RS_UI.get() else { return };

    SYNCING.set(true);
    let is_off = gtk_toggle_button_get_active(ui.radio_off) != 0;
    let is_fixed = gtk_toggle_button_get_active(ui.radio_fixed) != 0;
    if is_off {
        gtk_switch_set_active(ui.switch_enabled, 0);
        gtk_widget_set_sensitive(ui.scale_intensity, 0);
        gtk_widget_set_sensitive(ui.box_fixed_times, 0);
    } else {
        gtk_switch_set_active(ui.switch_enabled, 1);
        gtk_widget_set_sensitive(ui.scale_intensity, 1);
        gtk_widget_set_sensitive(ui.box_fixed_times, if is_fixed { 1 } else { 0 });
    }
    SYNCING.set(false);

    let cfg = read_ui_config(&ui);
    if !cfg.enabled || cfg.mode == "off" {
        let _ = apply_color_temperature_kelvin(KELVIN_NEUTRAL);
        set_status_text(&ui, "Night light is OFF (6500K neutral).");
    } else if should_filter_be_active(&cfg) {
        let k = intensity_to_kelvin(cfg.intensity);
        let _ = apply_color_temperature_kelvin(k);
        set_status_text(&ui, &format!("Blue-light filter active: {}K ({}%)", k, cfg.intensity));
    } else {
        let _ = apply_color_temperature_kelvin(KELVIN_NEUTRAL);
        let k = intensity_to_kelvin(cfg.intensity);
        set_status_text(
            &ui,
            &format!("Schedule armed (daytime now — click Preview to test {}K).", k),
        );
    }
}

pub unsafe extern "C" fn on_switch_state_set(
    _sw: *mut c_void,
    state: gboolean,
    _data: *mut c_void,
) -> gboolean {
    if SYNCING.get() {
        return 0;
    }
    let Some(ui) = RS_UI.get() else { return 0 };

    SYNCING.set(true);
    let is_active = state != 0;
    if is_active {
        if gtk_toggle_button_get_active(ui.radio_off) != 0 {
            gtk_toggle_button_set_active(ui.radio_always, 1);
        }
        let is_fixed = gtk_toggle_button_get_active(ui.radio_fixed) != 0;
        gtk_widget_set_sensitive(ui.scale_intensity, 1);
        gtk_widget_set_sensitive(ui.box_fixed_times, if is_fixed { 1 } else { 0 });
    } else {
        gtk_toggle_button_set_active(ui.radio_off, 1);
        gtk_widget_set_sensitive(ui.scale_intensity, 0);
        gtk_widget_set_sensitive(ui.box_fixed_times, 0);
    }
    SYNCING.set(false);

    if is_active {
        let val = (gtk_range_get_value(ui.scale_intensity).round() as u32).min(100);
        let k = intensity_to_kelvin(val);
        let _ = apply_color_temperature_kelvin(k);
        set_status_text(&ui, &format!("Blue-light filter active: {}K ({}%)", k, val));
    } else {
        let _ = apply_color_temperature_kelvin(KELVIN_NEUTRAL);
        set_status_text(&ui, "Night light is OFF (6500K neutral).");
    }
    // Return FALSE (0) so GTK updates the switch visual state normally.
    0
}

pub unsafe extern "C" fn on_rs_save_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let Some(ui) = RS_UI.get() else { return };
    let cfg = read_ui_config(&ui);
    if save_config(&cfg).is_ok() {
        apply_hardware_filter(&cfg);
        sync_scheduler_daemon(&cfg);
        let k = intensity_to_kelvin(cfg.intensity);
        if cfg.mode == "off" || !cfg.enabled {
            set_status_text(&ui, "✓ Night light is OFF (6500K). Settings saved!");
        } else if should_filter_be_active(&cfg) {
            set_status_text(&ui, &format!("✓ Active at {}K ({}%) — settings saved!", k, cfg.intensity));
        } else {
            set_status_text(&ui, &format!("✓ Schedule saved ({}K when active).", k));
        }
    }
}

pub unsafe extern "C" fn on_rs_apply_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let Some(ui) = RS_UI.get() else { return };
    let cfg = read_ui_config(&ui);
    if cfg.mode == "off" || !cfg.enabled {
        let _ = apply_color_temperature_kelvin(KELVIN_NEUTRAL);
        set_status_text(&ui, "✓ Display color reset to neutral (6500K)");
    } else {
        let k = intensity_to_kelvin(cfg.intensity);
        let _ = apply_color_temperature_kelvin(k);
        if should_filter_be_active(&cfg) {
            set_status_text(&ui, &format!("✓ Blue-light filter applied live: {}K ({}%)", k, cfg.intensity));
        } else {
            set_status_text(
                &ui,
                &format!("✓ Previewing {}K ({}%) live (schedule outside night hours)", k, cfg.intensity),
            );
        }
    }
}
