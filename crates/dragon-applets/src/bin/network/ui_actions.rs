//! GTK3 user-action callbacks and background worker dispatch for `bes-network`.

use std::ffi::c_void;
use std::ptr::{addr_of, addr_of_mut};
use std::sync::atomic::Ordering;
use std::thread;

use dragon_ui::gtk_sys::*;

use super::config::{load_config, save_config};
use super::connect::{connect_wifi_network_with_security, disconnect_wifi, forget_wifi_network};
use super::radio::{enable_wifi_hardware, shut_down_wifi_hardware, BACKEND_CONNECT_GEN};
use super::snapshot::{
    collect_network_snapshot, collect_network_snapshot_with_note, is_virtual_network_mode,
};
use super::ui::{
    push_worker_event, set_footer_status, set_label, WorkerEvent, CONNECT_ATTEMPT_SEQ, NET_UI,
    SCAN_IN_FLIGHT, SNAP_SEQ, TOGGLE_IN_FLIGHT,
};
use super::ui_dialog::open_new_network_dialog;
use super::ui_render::{rebuild_wifi_list, update_activity_banner};

/// Starts a non-blocking background Wi-Fi connection attempt (superseding any prior attempt).
pub unsafe fn start_async_connect(
    ssid: String,
    password: Option<String>,
    security: String,
    remember: bool,
    reopen_on_saved_failure: bool,
) {
    let (wifi_iface, attempt_id) = {
        let Some(ref mut ui) = *addr_of_mut!(NET_UI) else {
            return;
        };
        let attempt_id = CONNECT_ATTEMPT_SEQ.fetch_add(1, Ordering::AcqRel) + 1;
        ui.active_connect_attempt = attempt_id;
        ui.connecting_ssid = Some(ssid.clone());
        update_activity_banner(ui);
        rebuild_wifi_list(ui);
        (ui.snapshot.wifi_iface.clone(), attempt_id)
    };

    let mode_lbl = if remember { "remembered" } else { "one-time" };
    set_footer_status(&format!("Connecting to '{}' ({})...", ssid, mode_lbl));

    thread::spawn(move || {
        let result = connect_wifi_network_with_security(
            &ssid,
            password.as_deref(),
            Some(security.as_str()),
            remember,
            wifi_iface.as_deref(),
        );
        let snap = collect_network_snapshot(false);
        push_worker_event(WorkerEvent::ConnectFinished {
            ssid,
            security,
            remember,
            result,
            reopen_on_saved_failure,
            snap,
            attempt_id,
        });
    });
}

pub unsafe fn trigger_async_refresh(rescan: bool, from_manual_scan: bool) {
    if SCAN_IN_FLIGHT.swap(true, Ordering::AcqRel) {
        return;
    }
    if let Some(ref mut ui) = *addr_of_mut!(NET_UI) {
        if rescan || from_manual_scan {
            ui.scanning = true;
            gtk_button_set_label(ui.btn_scan, c"Scanning...".as_ptr());
            gtk_widget_set_sensitive(ui.btn_scan, 0);
            rebuild_wifi_list(ui);
        }
    }
    let seq = SNAP_SEQ.fetch_add(1, Ordering::AcqRel) + 1;
    thread::spawn(move || {
        let (snap, scan_note) = collect_network_snapshot_with_note(rescan);
        SCAN_IN_FLIGHT.store(false, Ordering::Release);
        push_worker_event(WorkerEvent::SnapshotReady {
            snap,
            scan_note,
            from_manual_scan,
            seq,
        });
    });
}

pub unsafe extern "C" fn on_cancel_connect_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let (iface, cancelled_ssid, is_virtual) = {
        let Some(ref mut ui) = *addr_of_mut!(NET_UI) else {
            return;
        };
        let Some(ssid) = ui.connecting_ssid.take() else {
            return;
        };
        ui.active_connect_attempt = CONNECT_ATTEMPT_SEQ.fetch_add(1, Ordering::AcqRel) + 1;
        BACKEND_CONNECT_GEN.fetch_add(1, Ordering::AcqRel);
        update_activity_banner(ui);
        rebuild_wifi_list(ui);
        (ui.snapshot.wifi_iface.clone(), ssid, is_virtual_network_mode())
    };
    set_footer_status(&format!(
        "Cancelled connecting to '{}' — select another network anytime.",
        cancelled_ssid
    ));
    if !is_virtual {
        thread::spawn(move || {
            disconnect_wifi(iface.as_deref());
            let (snap, note) = collect_network_snapshot_with_note(false);
            let seq = SNAP_SEQ.fetch_add(1, Ordering::AcqRel) + 1;
            push_worker_event(WorkerEvent::SnapshotReady {
                snap,
                scan_note: note,
                from_manual_scan: false,
                seq,
            });
        });
    }
}

pub unsafe extern "C" fn on_network_action_clicked(_btn: *mut c_void, data: *mut c_void) {
    let idx = data as usize;
    let Some(net) = (*addr_of!(NET_UI))
        .as_ref()
        .and_then(|ui| ui.row_networks.get(idx).cloned())
    else {
        return;
    };

    if net.active {
        let is_virtual = is_virtual_network_mode();
        let iface = {
            let Some(ref mut ui) = *addr_of_mut!(NET_UI) else {
                return;
            };
            if is_virtual {
                ui.virtual_connected = None;
            }
            ui.snapshot.wifi_iface.clone()
        };
        let msg = if net.one_time {
            format!("Disconnected from '{}' (one-time network forgotten).", net.ssid)
        } else {
            format!("Disconnected from '{}'.", net.ssid)
        };
        set_footer_status(&format!("Disconnecting from '{}'...", net.ssid));
        thread::spawn(move || {
            if !is_virtual {
                disconnect_wifi(iface.as_deref());
            }
            let snap = collect_network_snapshot(false);
            push_worker_event(WorkerEvent::DisconnectFinished { msg, snap });
        });
        return;
    }

    // Clicking another network while a connect is in flight cancels the prior attempt immediately
    let cancel_iface = if let Some(ref mut ui) = *addr_of_mut!(NET_UI) {
        if ui.connecting_ssid.as_deref() == Some(net.ssid.as_str()) {
            return;
        }
        if ui.connecting_ssid.is_some() {
            ui.connecting_ssid = None;
            ui.active_connect_attempt = CONNECT_ATTEMPT_SEQ.fetch_add(1, Ordering::AcqRel) + 1;
            BACKEND_CONNECT_GEN.fetch_add(1, Ordering::AcqRel);
            update_activity_banner(ui);
            rebuild_wifi_list(ui);
            (!is_virtual_network_mode()).then(|| ui.snapshot.wifi_iface.clone())
        } else {
            None
        }
    } else {
        None
    };

    if net.remembered {
        start_async_connect(net.ssid, None, net.security, true, true);
    } else {
        if let Some(iface) = cancel_iface {
            thread::spawn(move || disconnect_wifi(iface.as_deref()));
        }
        open_new_network_dialog(Some(net.ssid), &net.security, None);
    }
}

pub unsafe extern "C" fn on_network_forget_clicked(_btn: *mut c_void, data: *mut c_void) {
    let idx = data as usize;
    let Some(ssid) = (*addr_of!(NET_UI))
        .as_ref()
        .and_then(|ui| ui.row_networks.get(idx).map(|n| n.ssid.clone()))
    else {
        return;
    };
    let is_virtual = is_virtual_network_mode();
    if is_virtual {
        if let Some(ref mut ui) = *addr_of_mut!(NET_UI) {
            ui.virtual_remembered.remove(&ssid);
            if ui.virtual_connected.as_ref().is_some_and(|(s, _)| s == &ssid) {
                ui.virtual_connected = None;
            }
        }
    }
    set_footer_status(&format!("Forgetting saved network '{}'...", ssid));
    thread::spawn(move || {
        if !is_virtual {
            let _ = forget_wifi_network(&ssid);
        }
        let snap = collect_network_snapshot(false);
        push_worker_event(WorkerEvent::ForgetFinished { ssid, snap });
    });
}

pub unsafe extern "C" fn on_wifi_switch_state_set(
    _sw: *mut c_void,
    state: gboolean,
    _data: *mut c_void,
) -> gboolean {
    let Some(ref mut ui) = *addr_of_mut!(NET_UI) else {
        return 0;
    };
    if ui.syncing {
        return 0;
    }

    let want_on = state != 0;
    let is_virtual = is_virtual_network_mode();

    if want_on && ui.snapshot.ethernet_plugged_in {
        ui.syncing = true;
        gtk_switch_set_active(ui.switch_wifi, 0);
        ui.syncing = false;
        if !is_virtual {
            thread::spawn(shut_down_wifi_hardware);
        }
        set_footer_status("Ethernet cable is plugged in — unplug Ethernet to enable Wi-Fi.");
        return 1;
    }

    if TOGGLE_IN_FLIGHT.swap(true, Ordering::AcqRel) {
        return 1;
    }

    // Persist intent before touching hardware so the background daemon never races the toggle
    let mut cfg = load_config();
    cfg.wifi_enabled = want_on;
    let _ = save_config(&cfg);

    ui.toggling = true;
    gtk_widget_set_sensitive(ui.switch_wifi, 0);
    gtk_widget_set_sensitive(ui.btn_scan, 0);
    gtk_widget_set_sensitive(ui.btn_join_new, 0);

    if want_on {
        if is_virtual {
            ui.virtual_wifi_on = true;
        }
        set_label(ui.lbl_wifi_sub, "Turning Wi-Fi ON and scanning...");
        set_footer_status("Enabling Wi-Fi radio and scanning nearby networks...");
        rebuild_wifi_list(ui);
        thread::spawn(move || {
            let err = (!is_virtual).then(|| enable_wifi_hardware().err()).flatten();
            if err.is_some() {
                let mut rollback = load_config();
                rollback.wifi_enabled = false;
                let _ = save_config(&rollback);
            }
            let snap = collect_network_snapshot(err.is_none());
            TOGGLE_IN_FLIGHT.store(false, Ordering::Release);
            push_worker_event(WorkerEvent::ToggleFinished { want_on: true, err, snap });
        });
    } else {
        if is_virtual {
            ui.virtual_wifi_on = false;
            ui.virtual_connected = None;
        }
        ui.connecting_ssid = None;
        ui.active_connect_attempt = CONNECT_ATTEMPT_SEQ.fetch_add(1, Ordering::AcqRel) + 1;
        update_activity_banner(ui);
        set_label(ui.lbl_wifi_sub, "Turning Wi-Fi OFF...");
        set_footer_status("Shutting down Wi-Fi radio...");
        rebuild_wifi_list(ui);
        thread::spawn(move || {
            if !is_virtual {
                shut_down_wifi_hardware();
            }
            let snap = collect_network_snapshot(false);
            TOGGLE_IN_FLIGHT.store(false, Ordering::Release);
            push_worker_event(WorkerEvent::ToggleFinished {
                want_on: false,
                err: None,
                snap,
            });
        });
    }
    0
}

pub unsafe extern "C" fn on_scan_clicked(_btn: *mut c_void, _data: *mut c_void) {
    set_footer_status("Scanning nearby Wi-Fi networks...");
    trigger_async_refresh(true, true);
}

pub unsafe extern "C" fn on_join_new_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let blocked = (*addr_of!(NET_UI))
        .as_ref()
        .is_none_or(|ui| ui.snapshot.ethernet_plugged_in || !ui.snapshot.wifi_radio_on);
    if blocked {
        set_footer_status("Enable Wi-Fi first (with Ethernet unplugged) to join a new Wi-Fi network.");
        return;
    }
    open_new_network_dialog(None, "WPA2/WPA3", None);
}
