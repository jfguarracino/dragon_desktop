//! GTK3 device list rendering and hardware/firmware status synchronization for `bes-bluetooth`.

use std::ffi::c_void;
use std::ptr::addr_of_mut;

use dragon_ui::gtk_sys::*;

use super::hardware::{is_audio_bluetooth_stack_ready, is_bluez_daemon_running};
use super::ui::{
    is_scanning_active, make_button, pack_label, set_label, BluetoothUiState, BT_UI,
};
use super::ui_callbacks::{on_device_action_clicked, on_device_forget_clicked};

unsafe fn rebuild_device_list(ui: &mut BluetoothUiState) {
    for row in ui.list_rows.drain(..) {
        gtk_widget_destroy(row);
    }

    let empty_notice: Option<&str> = if !ui.state.enabled {
        Some("Bluetooth is OFF by default for privacy and battery savings.\nTurn on the Bluetooth switch above to discover speakers, headphones, and nearby devices.")
    } else if !ui.state.hardware_present {
        Some("No Bluetooth controller detected on this system.\nInsert a USB Bluetooth adapter or check that your wireless chip is enabled in firmware.")
    } else if ui.devices.is_empty() {
        Some(if is_scanning_active(ui) {
            "Scanning for nearby Bluetooth devices...\nMake sure your Bluetooth speaker, headphones, or peripheral is powered on and in pairing mode."
        } else {
            "No Bluetooth devices found yet.\nPut your device in pairing mode and click 'Scan Nearby Devices'."
        })
    } else {
        None
    };

    if let Some(msg) = empty_notice {
        let lbl = pack_label(ui.list_box_devices, msg, None, true, 0.0, 6);
        ui.list_rows.push(lbl);
    } else {
        for (idx, dev) in ui.devices.iter().enumerate() {
            let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
            gtk_box_pack_start(ui.list_box_devices, row, 0, 0, 4);

            let info_col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
            gtk_box_pack_start(row, info_col, 1, 1, 0);

            pack_label(
                info_col,
                &format!("{}  {}", dev.name, dev.status_badge()),
                None,
                false,
                0.0,
                0,
            );
            let mut meta = format!("{}  ·  {}", dev.device_type, dev.mac);
            if let Some(sig) = dev.signal_label() {
                meta.push_str(&format!("  ·  Signal: {}", sig));
            }
            pack_label(info_col, &meta, Some("header-sub"), false, 0.0, 0);

            if dev.paired && !dev.connected {
                let btn_forget = make_button(
                    "Forget",
                    "secondary-btn",
                    on_device_forget_clicked,
                    idx as *mut c_void,
                );
                gtk_widget_set_valign(btn_forget, GTK_ALIGN_CENTER);
                gtk_widget_set_sensitive(btn_forget, i32::from(!ui.action_busy));
                gtk_box_pack_end(row, btn_forget, 0, 0, 0);
            }

            let (action_txt, cls) = if dev.connected {
                ("Disconnect", "secondary-btn")
            } else {
                ("Connect", "accent-btn")
            };
            let btn_act =
                make_button(action_txt, cls, on_device_action_clicked, idx as *mut c_void);
            gtk_widget_set_valign(btn_act, GTK_ALIGN_CENTER);
            gtk_widget_set_sensitive(btn_act, i32::from(!ui.action_busy));
            gtk_box_pack_end(row, btn_act, 0, 0, 0);
            ui.list_rows.push(row);
        }
    }

    gtk_widget_show_all(ui.list_box_devices);
}

pub unsafe fn update_gui_from_state() {
    let Some(ref mut ui) = *addr_of_mut!(BT_UI) else {
        return;
    };

    let is_on = ui.state.enabled;
    let scanning = is_scanning_active(ui);
    let connected_cnt = ui.devices.iter().filter(|d| d.connected).count();

    ui.is_syncing = true;
    gtk_switch_set_active(ui.switch_toggle, i32::from(is_on));
    gtk_widget_set_sensitive(
        ui.btn_scan,
        i32::from(is_on && ui.state.hardware_present && !ui.action_busy),
    );
    gtk_widget_set_sensitive(ui.btn_refresh, i32::from(is_on && !ui.action_busy));
    gtk_button_set_label(
        ui.btn_scan,
        if scanning {
            c"Stop Scan".as_ptr()
        } else {
            c"Scan Nearby Devices".as_ptr()
        },
    );
    ui.is_syncing = false;

    let radio_sub = if !is_on {
        "OFF (Default — toggle switch to enable & discover devices)".to_string()
    } else if !ui.state.hardware_present {
        "ON — No physical Bluetooth adapter detected".to_string()
    } else if scanning {
        if connected_cnt > 0 {
            format!(
                "ON — {} connected · Scanning for nearby devices...",
                connected_cnt
            )
        } else {
            "ON — Scanning for nearby speakers & devices...".to_string()
        }
    } else if connected_cnt > 0 {
        format!(
            "ON — {} device{} connected · Tray icon active",
            connected_cnt,
            if connected_cnt == 1 { "" } else { "s" }
        )
    } else {
        "ON — Ready to connect · Tray icon active".to_string()
    };
    set_label(ui.lbl_radio_sub, &radio_sub);

    let hw_line = if let Some(a) = ui.state.adapters.first() {
        let mac = a.address.as_deref().unwrap_or("Unavailable");
        let rf_state = if a.hard_blocked {
            "Hardware kill-switch ON"
        } else if a.soft_blocked {
            "Radio OFF (rfkill blocked)"
        } else {
            "Radio Active"
        };
        format!("Adapter: {} ({})  ·  {}  ·  {}", a.name, mac, a.bus, rf_state)
    } else {
        "Adapter: No physical Bluetooth controller detected".to_string()
    };
    set_label(ui.lbl_diag_hw, &hw_line);

    let fw_line = if ui.state.firmware_info.detected {
        let vendors = if ui.state.firmware_info.vendors.is_empty() {
            "Generic".to_string()
        } else {
            ui.state.firmware_info.vendors.join(", ")
        };
        let drv = if ui.state.firmware_info.loaded_driver_modules.is_empty() {
            "none".to_string()
        } else {
            ui.state.firmware_info.loaded_driver_modules.join(", ")
        };
        format!(
            "Firmware: {} ({} files)  ·  Drivers: {}",
            vendors, ui.state.firmware_info.firmware_files_count, drv
        )
    } else {
        "Firmware: No vendor Bluetooth firmware blobs detected".to_string()
    };
    set_label(ui.lbl_diag_fw, &fw_line);

    let bluez_txt = if is_bluez_daemon_running() {
        "Active"
    } else {
        "Standby"
    };
    let audio_txt = if is_audio_bluetooth_stack_ready() {
        "PipeWire A2DP Ready"
    } else {
        "Audio Stack Standby"
    };
    set_label(
        ui.lbl_diag_stack,
        &format!("Backend: BlueZ {}  ·  Speaker Audio: {}", bluez_txt, audio_txt),
    );

    rebuild_device_list(ui);
}
