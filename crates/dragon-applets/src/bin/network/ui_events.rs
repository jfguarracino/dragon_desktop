//! Worker-thread event inbox polling and periodic refresh timer callbacks for `bes-network`.

use std::ffi::c_void;
use std::ptr::{addr_of, addr_of_mut};
use std::sync::atomic::Ordering;

use dragon_ui::gtk_sys::*;

use super::config::NetworkSnapshot;
use super::snapshot::is_virtual_network_mode;
use super::ui::{
    set_footer_status, worker_inbox, WorkerEvent, NET_UI, SCAN_IN_FLIGHT, TOGGLE_IN_FLIGHT,
};
use super::ui_actions::trigger_async_refresh;
use super::ui_dialog::open_new_network_dialog;
use super::ui_render::{apply_snapshot_to_ui, update_activity_banner};

pub unsafe extern "C" fn on_periodic_refresh(_data: *mut c_void) -> gboolean {
    let (should_poll, want_warmup_rescan) = {
        let Some(ref mut ui) = *addr_of_mut!(NET_UI) else {
            return 1;
        };
        let busy = ui.connect_dlg.is_some()
            || ui.connecting_ssid.is_some()
            || ui.toggling
            || SCAN_IN_FLIGHT.load(Ordering::Acquire)
            || TOGGLE_IN_FLIGHT.load(Ordering::Acquire);
        if busy {
            (false, false)
        } else if ui.warmup_scans_left > 0 && ui.snapshot.wifi_radio_on {
            ui.warmup_scans_left -= 1;
            (true, ui.snapshot.networks.is_empty())
        } else {
            (true, false)
        }
    };
    if should_poll {
        trigger_async_refresh(want_warmup_rescan, false);
    }
    1
}

pub unsafe extern "C" fn on_poll_worker_inbox(_data: *mut c_void) -> gboolean {
    let events: Vec<WorkerEvent> = worker_inbox()
        .lock()
        .map(|mut q| q.drain(..).collect())
        .unwrap_or_default();

    for ev in events {
        match ev {
            WorkerEvent::SnapshotReady {
                snap,
                scan_note,
                from_manual_scan,
                seq,
            } => handle_snapshot_ready(snap, scan_note, from_manual_scan, seq),
            WorkerEvent::ToggleFinished { want_on, err, snap } => {
                handle_toggle_finished(want_on, err, snap)
            }
            WorkerEvent::ConnectFinished {
                ssid,
                security,
                remember,
                result,
                reopen_on_saved_failure,
                snap,
                attempt_id,
            } => handle_connect_finished(
                ssid,
                security,
                remember,
                result,
                reopen_on_saved_failure,
                snap,
                attempt_id,
            ),
            WorkerEvent::DisconnectFinished { msg, snap } => {
                apply_snapshot_to_ui(snap);
                set_footer_status(&msg);
            }
            WorkerEvent::ForgetFinished { ssid, snap } => {
                apply_snapshot_to_ui(snap);
                set_footer_status(&format!("Forgot saved network '{}'.", ssid));
            }
        }
    }
    1
}

unsafe fn handle_snapshot_ready(
    snap: NetworkSnapshot,
    scan_note: Option<String>,
    from_manual_scan: bool,
    seq: u64,
) {
    let mut should_apply = false;
    if let Some(ref mut ui) = *addr_of_mut!(NET_UI) {
        ui.scanning = false;
        if seq >= ui.last_applied_seq {
            ui.last_applied_seq = seq;
            should_apply = true;
        }
    }
    if should_apply {
        apply_snapshot_to_ui(snap);
        if from_manual_scan {
            if let Some(note) = scan_note {
                set_footer_status(&note);
            } else if let Some(ref ui) = *addr_of!(NET_UI) {
                let n = ui.snapshot.networks.len();
                let msg = if n == 0 {
                    "Scan complete — no nearby Wi-Fi networks detected yet.".to_string()
                } else {
                    format!(
                        "Scan complete — found {} nearby Wi-Fi network{}.",
                        n,
                        if n == 1 { "" } else { "s" }
                    )
                };
                set_footer_status(&msg);
            }
        }
    } else if let Some(ref mut ui) = *addr_of_mut!(NET_UI) {
        gtk_button_set_label(ui.btn_scan, c"Scan Networks".as_ptr());
        gtk_widget_set_sensitive(
            ui.btn_scan,
            i32::from(ui.snapshot.wifi_radio_on && !ui.snapshot.ethernet_plugged_in),
        );
    }
}

unsafe fn handle_toggle_finished(want_on: bool, err: Option<String>, snap: NetworkSnapshot) {
    if let Some(ref mut ui) = *addr_of_mut!(NET_UI) {
        ui.toggling = false;
        ui.scanning = false;
        ui.warmup_scans_left = if want_on && err.is_none() { 2 } else { 0 };
    }
    apply_snapshot_to_ui(snap);
    if let Some(e) = err {
        set_footer_status(&format!("Could not enable Wi-Fi: {}", e));
    } else if want_on {
        let count = (*addr_of!(NET_UI))
            .as_ref()
            .map_or(0, |u| u.snapshot.networks.len());
        if count > 0 {
            set_footer_status(&format!(
                "Wi-Fi ON — found {} nearby network{}.",
                count,
                if count == 1 { "" } else { "s" }
            ));
        } else {
            set_footer_status("Wi-Fi ON — adapter warming up & scanning for networks...");
        }
    } else {
        set_footer_status("Wi-Fi turned OFF.");
    }
}

unsafe fn handle_connect_finished(
    ssid: String,
    security: String,
    remember: bool,
    result: Result<String, String>,
    reopen_on_saved_failure: bool,
    snap: NetworkSnapshot,
    attempt_id: u64,
) {
    let is_current = (*addr_of!(NET_UI))
        .as_ref()
        .is_some_and(|u| u.active_connect_attempt == attempt_id);
    if !is_current {
        return;
    }
    let is_virtual = is_virtual_network_mode();
    if let Some(ref mut ui) = *addr_of_mut!(NET_UI) {
        ui.connecting_ssid = None;
        update_activity_banner(ui);
        if is_virtual && result.is_ok() {
            ui.virtual_connected = Some((ssid.clone(), remember));
            if remember {
                ui.virtual_remembered.insert(ssid.clone());
            }
        }
    }
    apply_snapshot_to_ui(snap);
    match result {
        Ok(msg) => set_footer_status(&format!("✓ {}", msg)),
        Err(err) => {
            set_footer_status(&format!("Connection failed: {}", err));
            if reopen_on_saved_failure {
                open_new_network_dialog(
                    Some(ssid),
                    &security,
                    Some(&format!(
                        "Saved credentials failed ({}). Enter a new password or Cancel to pick another network.",
                        err
                    )),
                );
            }
        }
    }
}
