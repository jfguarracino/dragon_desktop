//! GTK3 signal callbacks and periodic 1.5s BlueZ polling timer for `bes-bluetooth`.

use std::ffi::c_void;
use std::ptr::addr_of_mut;
use std::sync::Arc;
use std::time::Instant;

use dragon_ui::gtk_sys::*;

use super::config::sync_tray_state;
use super::control::{
    connect_bluetooth_device, default_virtual_devices, disable_bluetooth,
    disconnect_bluetooth_device, enable_bluetooth, remove_bluetooth_device,
};
use super::parse::sort_bluetooth_devices;
use super::ui::{
    is_scanning_active, refresh_hardware_state, set_footer_status, start_active_scan,
    stop_active_scan, trigger_device_poll, WorkerOutcome, BT_UI,
};
use super::ui_render::update_gui_from_state;

pub unsafe extern "C" fn on_bt_window_destroy(_w: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut ui) = *addr_of_mut!(BT_UI) {
        stop_active_scan(ui);
    }
    gtk_main_quit();
}

pub unsafe extern "C" fn on_switch_state_set(
    _switch: *mut c_void,
    state: gboolean,
    _data: *mut c_void,
) -> gboolean {
    let Some(ref mut ui) = *addr_of_mut!(BT_UI) else {
        return 0;
    };
    if ui.is_syncing {
        return 0;
    }

    let want_on = state != 0;
    if want_on {
        if ui.is_virtual {
            ui.virtual_enabled = true;
            if ui.devices.is_empty() {
                ui.devices = default_virtual_devices();
            }
            let conn_cnt = ui.devices.iter().filter(|d| d.connected).count() as u32;
            refresh_hardware_state(ui);
            sync_tray_state(true, conn_cnt);
            start_active_scan(ui);
            update_gui_from_state();
            set_footer_status("Bluetooth ON — Scanning for nearby devices (tray icon active).");
        } else {
            let res = enable_bluetooth();
            refresh_hardware_state(ui);
            match res {
                Ok(()) => {
                    start_active_scan(ui);
                    trigger_device_poll(ui);
                    update_gui_from_state();
                    set_footer_status(
                        "Bluetooth ON — Scanning for nearby devices (tray icon active).",
                    );
                }
                Err(e) => {
                    update_gui_from_state();
                    set_footer_status(&format!("Could not enable Bluetooth: {}", e));
                }
            }
        }
    } else {
        stop_active_scan(ui);
        if ui.is_virtual {
            ui.virtual_enabled = false;
            for d in &mut ui.devices {
                d.connected = false;
            }
            refresh_hardware_state(ui);
            sync_tray_state(false, 0);
            update_gui_from_state();
            set_footer_status("Bluetooth OFF — Radio disabled & tray icon hidden.");
        } else {
            let res = disable_bluetooth();
            ui.devices.clear();
            refresh_hardware_state(ui);
            match res {
                Ok(()) => {
                    update_gui_from_state();
                    set_footer_status("Bluetooth OFF — Radio disabled & tray icon hidden.");
                }
                Err(e) => {
                    update_gui_from_state();
                    set_footer_status(&format!("Could not disable Bluetooth: {}", e));
                }
            }
        }
    }
    0
}

pub unsafe extern "C" fn on_scan_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let Some(ref mut ui) = *addr_of_mut!(BT_UI) else {
        return;
    };
    if !ui.state.enabled {
        set_footer_status("Turn on Bluetooth first to scan for nearby devices.");
        return;
    }

    if is_scanning_active(ui) {
        stop_active_scan(ui);
        update_gui_from_state();
        set_footer_status("Device scan stopped.");
    } else {
        start_active_scan(ui);
        trigger_device_poll(ui);
        update_gui_from_state();
        set_footer_status("Scanning for nearby speakers, headphones & devices (30s)...");
    }
}

pub unsafe extern "C" fn on_refresh_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let Some(ref mut ui) = *addr_of_mut!(BT_UI) else {
        return;
    };
    refresh_hardware_state(ui);
    if ui.state.enabled {
        trigger_device_poll(ui);
    }
    update_gui_from_state();
    set_footer_status("Refreshed Bluetooth hardware and device list.");
}

pub unsafe extern "C" fn on_device_action_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    let idx = user_data as usize;
    let Some(ref mut ui) = *addr_of_mut!(BT_UI) else {
        return;
    };
    if ui.action_busy || idx >= ui.devices.len() {
        return;
    }

    let dev = ui.devices[idx].clone();
    if ui.is_virtual {
        if dev.connected {
            ui.devices[idx].connected = false;
            set_footer_status(&format!("Disconnected from {}.", dev.name));
        } else {
            ui.devices[idx].paired = true;
            ui.devices[idx].trusted = true;
            ui.devices[idx].connected = true;
            if ui.devices[idx].is_audio && ui.devices[idx].battery_pct.is_none() {
                ui.devices[idx].battery_pct = Some(90);
            }
            set_footer_status(&format!(
                "Connected to {} ({}).",
                dev.name,
                if dev.is_audio {
                    "Audio output active"
                } else {
                    "Ready"
                }
            ));
        }
        sort_bluetooth_devices(&mut ui.devices);
        let conn_cnt = ui.devices.iter().filter(|d| d.connected).count() as u32;
        sync_tray_state(ui.state.enabled, conn_cnt);
        update_gui_from_state();
        return;
    }

    // Pause active inquiry scan before connecting so BR/EDR audio speakers connect reliably
    if !dev.connected {
        stop_active_scan(ui);
    }

    ui.action_busy = true;
    set_footer_status(&format!(
        "{} {}...",
        if dev.connected {
            "Disconnecting"
        } else {
            "Connecting to"
        },
        dev.name
    ));
    update_gui_from_state();

    let result_slot = Arc::clone(&ui.action_result);
    std::thread::spawn(move || {
        let outcome = if dev.connected {
            disconnect_bluetooth_device(&dev.mac, &dev.name)
        } else {
            connect_bluetooth_device(&dev.mac, &dev.name, dev.paired, dev.is_audio)
        };
        let msg = outcome.unwrap_or_else(|e| e);
        if let Ok(mut guard) = result_slot.lock() {
            *guard = Some(WorkerOutcome {
                message: msg,
                refresh_now: true,
            });
        }
    });
}

pub unsafe extern "C" fn on_device_forget_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    let idx = user_data as usize;
    let Some(ref mut ui) = *addr_of_mut!(BT_UI) else {
        return;
    };
    if ui.action_busy || idx >= ui.devices.len() {
        return;
    }

    let dev = ui.devices[idx].clone();
    if ui.is_virtual {
        ui.devices.remove(idx);
        let conn_cnt = ui.devices.iter().filter(|d| d.connected).count() as u32;
        sync_tray_state(ui.state.enabled, conn_cnt);
        update_gui_from_state();
        set_footer_status(&format!("Forgot {}.", dev.name));
        return;
    }

    ui.action_busy = true;
    set_footer_status(&format!("Forgetting {}...", dev.name));
    update_gui_from_state();

    let result_slot = Arc::clone(&ui.action_result);
    std::thread::spawn(move || {
        let msg = remove_bluetooth_device(&dev.mac, &dev.name).unwrap_or_else(|e| e);
        if let Ok(mut guard) = result_slot.lock() {
            *guard = Some(WorkerOutcome {
                message: msg,
                refresh_now: true,
            });
        }
    });
}

/// Periodic GTK timer (every 1.5s) draining async scan/connect results and refreshing devices.
pub unsafe extern "C" fn on_poll_timer(_data: *mut c_void) -> gboolean {
    let Some(ref mut ui) = *addr_of_mut!(BT_UI) else {
        return 0;
    };

    let mut changed = false;

    if let Some(ref sess) = ui.scan_session {
        if sess.is_expired() {
            stop_active_scan(ui);
            changed = true;
            set_footer_status(
                "Discovery scan complete. Click 'Scan Nearby Devices' to search again.",
            );
        }
    }
    if ui.virtual_scanning_until.is_some_and(|u| Instant::now() >= u) {
        ui.virtual_scanning_until = None;
        changed = true;
    }

    let action_done = ui.action_result.lock().ok().and_then(|mut g| g.take());
    if let Some(done) = action_done {
        ui.action_busy = false;
        set_footer_status(&done.message);
        if done.refresh_now {
            trigger_device_poll(ui);
        }
        changed = true;
    }

    let polled_devices = ui.poll_result.lock().ok().and_then(|mut g| g.take());
    if let Some(devs) = polled_devices {
        let old_conn = ui.devices.iter().filter(|d| d.connected).count();
        let new_conn = devs.iter().filter(|d| d.connected).count();
        if devs != ui.devices {
            ui.devices = devs;
            changed = true;
        }
        if new_conn != old_conn {
            sync_tray_state(ui.state.enabled, new_conn as u32);
        }
    }

    if ui.state.enabled && !ui.is_virtual && !ui.action_busy {
        trigger_device_poll(ui);
    }

    if changed {
        update_gui_from_state();
    }
    1
}
