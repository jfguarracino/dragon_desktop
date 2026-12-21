//! GTK3 signal callbacks and live 1s polling handler for `bes-audio`.

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;

use super::actions::{
    play_test_chime_async, set_card_profile, set_default_input_device, set_default_input_port,
    set_default_output_device, set_default_output_port, set_input_mute, set_input_volume,
    set_output_mute, set_output_volume, step_input_volume, step_output_volume,
};
use super::backend::{collect_audio_snapshot, sync_config_from_snapshot};
use super::config::{load_config, save_config, VOLUME_OVERDRIVE_MAX, VOLUME_SAFE_MAX};
use super::ui::gui_mut;
use super::ui_sync::refresh_ui_from_snapshot;

pub unsafe extern "C" fn on_audio_window_destroy(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        ui.window_open = false;
    }
    gtk_main_quit();
}

pub unsafe extern "C" fn on_refresh_clicked(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        ui.snapshot = collect_audio_snapshot();
        sync_config_from_snapshot(&ui.snapshot);
        refresh_ui_from_snapshot(ui, true);
    }
}

pub unsafe extern "C" fn on_test_sound_clicked(_w: *mut c_void, _d: *mut c_void) {
    play_test_chime_async();
}

pub unsafe extern "C" fn on_out_scale_changed(scale: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let val = gtk_range_get_value(scale).round().max(0.0) as u32;
    let max_pct = if ui.snapshot.allow_overdrive {
        VOLUME_OVERDRIVE_MAX
    } else {
        VOLUME_SAFE_MAX
    };
    ui.snapshot = set_output_volume(val, max_pct);
    refresh_ui_from_snapshot(ui, false);
}

pub unsafe extern "C" fn on_out_step_down(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    ui.snapshot = step_output_volume(-5);
    refresh_ui_from_snapshot(ui, false);
}

pub unsafe extern "C" fn on_out_step_up(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    ui.snapshot = step_output_volume(5);
    refresh_ui_from_snapshot(ui, false);
}

pub unsafe extern "C" fn on_out_mute_clicked(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    ui.snapshot = set_output_mute(None);
    refresh_ui_from_snapshot(ui, false);
}

pub unsafe extern "C" fn on_overdrive_toggled(chk: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let enabled = gtk_toggle_button_get_active(chk) != 0;
    let mut cfg = load_config();
    cfg.allow_overdrive = enabled;
    let _ = save_config(&cfg);
    ui.snapshot.allow_overdrive = enabled;
    if !enabled && ui.snapshot.default_output_volume > VOLUME_SAFE_MAX {
        ui.snapshot = set_output_volume(VOLUME_SAFE_MAX, VOLUME_SAFE_MAX);
    }
    refresh_ui_from_snapshot(ui, false);
}

pub unsafe extern "C" fn on_out_dev_changed(combo: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let idx = gtk_combo_box_get_active(combo);
    if idx >= 0 {
        if let Some(name) = ui.out_ui.dev_names.get(idx as usize).cloned() {
            ui.snapshot = set_default_output_device(&name);
            refresh_ui_from_snapshot(ui, true);
        }
    }
}

pub unsafe extern "C" fn on_out_port_changed(combo: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let idx = gtk_combo_box_get_active(combo);
    if idx >= 0 {
        if let (Some(dev), Some(port)) = (
            ui.snapshot.default_output().map(|d| d.name.clone()),
            ui.out_ui.port_names.get(idx as usize).cloned(),
        ) {
            ui.snapshot = set_default_output_port(&dev, &port);
            refresh_ui_from_snapshot(ui, false);
        }
    }
}

pub unsafe extern "C" fn on_in_scale_changed(scale: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let val = gtk_range_get_value(scale).round().clamp(0.0, 100.0) as u32;
    ui.snapshot = set_input_volume(val);
    refresh_ui_from_snapshot(ui, false);
}

pub unsafe extern "C" fn on_in_step_down(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    ui.snapshot = step_input_volume(-5);
    refresh_ui_from_snapshot(ui, false);
}

pub unsafe extern "C" fn on_in_step_up(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    ui.snapshot = step_input_volume(5);
    refresh_ui_from_snapshot(ui, false);
}

pub unsafe extern "C" fn on_in_mute_clicked(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    ui.snapshot = set_input_mute(None);
    refresh_ui_from_snapshot(ui, false);
}

pub unsafe extern "C" fn on_in_dev_changed(combo: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let idx = gtk_combo_box_get_active(combo);
    if idx >= 0 {
        if let Some(name) = ui.in_ui.dev_names.get(idx as usize).cloned() {
            ui.snapshot = set_default_input_device(&name);
            refresh_ui_from_snapshot(ui, true);
        }
    }
}

pub unsafe extern "C" fn on_in_port_changed(combo: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let idx = gtk_combo_box_get_active(combo);
    if idx >= 0 {
        if let (Some(dev), Some(port)) = (
            ui.snapshot.default_input().map(|d| d.name.clone()),
            ui.in_ui.port_names.get(idx as usize).cloned(),
        ) {
            ui.snapshot = set_default_input_port(&dev, &port);
            refresh_ui_from_snapshot(ui, false);
        }
    }
}

pub unsafe extern "C" fn on_card_profile_changed(combo: *mut c_void, data: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let card_idx = data as usize;
    let prof_idx = gtk_combo_box_get_active(combo);
    if prof_idx < 0 {
        return;
    }
    if let Some(entry) = ui.card_combos.get(card_idx) {
        if let Some(prof_name) = entry.profile_names.get(prof_idx as usize).cloned() {
            let card_name = entry.card_name.clone();
            ui.snapshot = set_card_profile(&card_name, &prof_name);
            refresh_ui_from_snapshot(ui, true);
        }
    }
}

pub unsafe extern "C" fn on_poll_timer(_data: *mut c_void) -> gboolean {
    let Some(ui) = gui_mut() else { return 0 };
    if !ui.window_open {
        return 0;
    }
    let fresh = collect_audio_snapshot();
    if fresh.default_output_volume != ui.snapshot.default_output_volume
        || fresh.default_output_muted != ui.snapshot.default_output_muted
        || fresh.default_input_volume != ui.snapshot.default_input_volume
        || fresh.default_input_muted != ui.snapshot.default_input_muted
        || fresh.outputs != ui.snapshot.outputs
        || fresh.inputs != ui.snapshot.inputs
        || fresh.cards != ui.snapshot.cards
    {
        ui.snapshot = fresh;
        sync_config_from_snapshot(&ui.snapshot);
        refresh_ui_from_snapshot(ui, false);
    }
    1
}
