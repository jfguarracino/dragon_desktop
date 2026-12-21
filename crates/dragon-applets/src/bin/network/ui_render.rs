//! Wi-Fi list signature computation, list rebuilding, and snapshot-to-GTK state rendering.

use std::ffi::c_void;
use std::ptr::addr_of_mut;

use dragon_ui::gtk_sys::*;

use super::config::{NetworkSnapshot, WifiNetwork};
use super::snapshot::virtual_sample_networks;
use super::ui::{make_button, pack_label, set_label, NetworkUiState, NET_UI};
use super::ui_actions::{on_network_action_clicked, on_network_forget_clicked};

/// Computes a deterministic signature of the rendered Wi-Fi network list so GTK rows are only
/// rebuilt when state or network entries actually change (preventing mid-click flicker).
pub fn wifi_list_signature(
    snap: &NetworkSnapshot,
    connecting_ssid: Option<&str>,
    scanning: bool,
    toggling: bool,
) -> String {
    let mut sig = format!(
        "e={}|r={}|h={}|s={}|t={}|c={}|",
        snap.ethernet_plugged_in as u8,
        snap.wifi_radio_on as u8,
        snap.wifi_hardware_present as u8,
        scanning as u8,
        toggling as u8,
        connecting_ssid.unwrap_or("")
    );
    for n in &snap.networks {
        sig.push_str(&format!(
            "{}:{}:{}:{}:{}:{};",
            n.ssid, n.security, n.signal, n.active as u8, n.remembered as u8, n.one_time as u8
        ));
    }
    sig
}

pub unsafe fn update_activity_banner(ui: &NetworkUiState) {
    if ui.activity_box.is_null() {
        return;
    }
    if let Some(ref ssid) = ui.connecting_ssid {
        set_label(
            ui.lbl_activity,
            &format!(
                "Connecting to '{}' (up to 25s) — click Cancel or pick another network...",
                ssid
            ),
        );
        gtk_widget_set_visible(ui.activity_box, 1);
    } else {
        gtk_widget_set_visible(ui.activity_box, 0);
    }
}

pub unsafe fn rebuild_wifi_list(ui: &mut NetworkUiState) {
    let sig = wifi_list_signature(
        &ui.snapshot,
        ui.connecting_ssid.as_deref(),
        ui.scanning,
        ui.toggling,
    );
    if sig == ui.last_list_sig {
        return;
    }
    ui.last_list_sig = sig;

    for row in ui.list_rows.drain(..) {
        gtk_widget_destroy(row);
    }
    ui.row_networks.clear();

    let empty_notice: Option<String> = if ui.snapshot.ethernet_plugged_in {
        let eth_name = ui
            .snapshot
            .ethernet_ifaces
            .iter()
            .find(|e| e.carrier)
            .map(|e| e.name.as_str())
            .unwrap_or("Ethernet");
        Some(format!(
            "Ethernet cable plugged in ({}) — Wi-Fi is automatically shut down.\nUnplug the Ethernet cable to use wireless networking.",
            eth_name
        ))
    } else if ui.toggling {
        Some("Updating Wi-Fi radio state...".into())
    } else if !ui.snapshot.wifi_radio_on {
        Some(
            "Wi-Fi is OFF by default for privacy and battery savings.\nTurn on the Wi-Fi switch above to scan and connect to networks.".into(),
        )
    } else if !ui.snapshot.wifi_hardware_present {
        Some(
            "No Wi-Fi hardware adapter detected on this system.\nSupported drivers: Intel (iwlwifi), Realtek (rtlwifi/rtw88/rtw89), Atheros, Broadcom & MediaTek.".into(),
        )
    } else if ui.snapshot.networks.is_empty() {
        Some(if ui.scanning {
            "Scanning for nearby Wi-Fi networks...".into()
        } else {
            "No nearby Wi-Fi networks found yet. Click 'Scan Networks' or 'Join Hidden / New Network...'.".into()
        })
    } else {
        None
    };

    if let Some(msg) = empty_notice {
        let lbl = pack_label(ui.list_box_networks, &msg, None, true, 0.0, 6);
        ui.list_rows.push(lbl);
    } else {
        ui.row_networks = ui.snapshot.networks.clone();
        for (idx, net) in ui.row_networks.iter().enumerate() {
            let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
            gtk_box_pack_start(ui.list_box_networks, row, 0, 0, 3);

            let info_col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
            gtk_box_pack_start(row, info_col, 1, 1, 0);

            let is_connecting_this = ui.connecting_ssid.as_deref() == Some(net.ssid.as_str());
            let badge = if is_connecting_this {
                " [Connecting...]"
            } else if net.active && net.one_time {
                " [Connected · One-Time]"
            } else if net.active {
                " [Connected]"
            } else if net.remembered {
                " [Remembered]"
            } else {
                " [New]"
            };
            pack_label(info_col, &format!("{}{}", net.ssid, badge), None, false, 0.0, 0);
            pack_label(
                info_col,
                &format!("Signal: {}%  ·  Security: {}", net.signal, net.security),
                Some("header-sub"),
                false,
                0.0,
                0,
            );

            if net.remembered && !net.active && !is_connecting_this {
                let btn_forget = make_button(
                    "Forget",
                    "secondary-btn",
                    on_network_forget_clicked,
                    idx as *mut c_void,
                );
                gtk_box_pack_end(row, btn_forget, 0, 0, 0);
            }

            let action_txt = if is_connecting_this {
                "Connecting..."
            } else if net.active {
                "Disconnect"
            } else {
                "Connect"
            };
            let cls = if is_connecting_this || net.active || net.remembered {
                "secondary-btn"
            } else {
                "accent-btn"
            };
            let btn_act = make_button(action_txt, cls, on_network_action_clicked, idx as *mut c_void);
            if is_connecting_this {
                gtk_widget_set_sensitive(btn_act, 0);
            }
            gtk_box_pack_end(row, btn_act, 0, 0, 0);
            ui.list_rows.push(row);
        }
    }

    gtk_widget_show_all(ui.list_box_networks);
}

fn apply_virtual_overrides(ui: &NetworkUiState, snap: &mut NetworkSnapshot) {
    let Ok(vmode) = std::env::var("BESOS_VIRTUAL_NETWORK") else {
        return;
    };
    if vmode != "wifi_off_no_eth" && vmode != "wifi_on_scan" {
        return;
    }
    snap.wifi_radio_on = !snap.ethernet_plugged_in && ui.virtual_wifi_on;
    if !snap.wifi_radio_on {
        snap.networks.clear();
        snap.active_wifi_ssid = None;
        return;
    }
    let mut nets = virtual_sample_networks();
    for n in &mut nets {
        n.remembered = ui.virtual_remembered.contains(&n.ssid);
        if let Some((ref c_ssid, c_rem)) = ui.virtual_connected {
            if &n.ssid == c_ssid {
                n.active = true;
                n.one_time = !c_rem;
                n.remembered = c_rem;
            }
        }
    }
    if let Some((ref c_ssid, c_rem)) = ui.virtual_connected {
        if !nets.iter().any(|n| &n.ssid == c_ssid) {
            nets.insert(
                0,
                WifiNetwork {
                    ssid: c_ssid.clone(),
                    security: "WPA2".into(),
                    signal: 88,
                    active: true,
                    remembered: c_rem,
                    one_time: !c_rem,
                },
            );
        }
        snap.active_wifi_ssid = Some(c_ssid.clone());
        snap.active_wifi_one_time = !c_rem;
        snap.wifi_ipv6 = Some("2001:db8:bes0::99".into());
        snap.wifi_ipv4 = Some("192.168.1.42".into());
    }
    snap.networks = nets;
}

pub unsafe fn apply_snapshot_to_ui(mut snap: NetworkSnapshot) {
    let Some(ref mut ui) = *addr_of_mut!(NET_UI) else {
        return;
    };
    apply_virtual_overrides(ui, &mut snap);
    ui.snapshot = snap;

    ui.syncing = true;
    gtk_switch_set_active(ui.switch_wifi, i32::from(ui.snapshot.wifi_radio_on));
    gtk_widget_set_sensitive(
        ui.switch_wifi,
        i32::from(!ui.snapshot.ethernet_plugged_in && !ui.toggling),
    );
    gtk_button_set_label(
        ui.btn_scan,
        if ui.scanning {
            c"Scanning...".as_ptr()
        } else {
            c"Scan Networks".as_ptr()
        },
    );
    gtk_widget_set_sensitive(
        ui.btn_scan,
        i32::from(
            ui.snapshot.wifi_radio_on
                && !ui.snapshot.ethernet_plugged_in
                && !ui.scanning
                && !ui.toggling,
        ),
    );
    gtk_widget_set_sensitive(
        ui.btn_join_new,
        i32::from(ui.snapshot.wifi_radio_on && !ui.snapshot.ethernet_plugged_in && !ui.toggling),
    );
    ui.syncing = false;

    let wifi_sub = if ui.snapshot.ethernet_plugged_in {
        "Shut down automatically — Ethernet cable is plugged in".to_string()
    } else if ui.toggling {
        "Updating Wi-Fi radio...".to_string()
    } else if !ui.snapshot.wifi_radio_on {
        "OFF (Default — toggle switch to enable Wi-Fi)".to_string()
    } else if let Some(ref c_ssid) = ui.connecting_ssid {
        format!("ON — Connecting to {}...", c_ssid)
    } else if let Some(ref ssid) = ui.snapshot.active_wifi_ssid {
        if ui.snapshot.active_wifi_one_time {
            format!("ON — Connected to {} (One-Time Session)", ssid)
        } else {
            format!("ON — Connected to {}", ssid)
        }
    } else {
        "ON — Ready to scan & connect".to_string()
    };
    set_label(ui.lbl_wifi_sub, &wifi_sub);

    let eth_line = if let Some(eth) = ui.snapshot.ethernet_ifaces.iter().find(|e| e.carrier) {
        let spd = eth
            .speed_mbps
            .map(|m| format!(" · {} Mb/s", m))
            .unwrap_or_default();
        format!("Ethernet ({}): Connected{} · Auto-disables Wi-Fi", eth.name, spd)
    } else if let Some(eth) = ui.snapshot.ethernet_ifaces.first() {
        format!("Ethernet ({}): Unplugged · Wi-Fi shuts down on plug-in", eth.name)
    } else {
        "Ethernet: No wired port detected · Auto Wi-Fi shutdown armed".to_string()
    };
    set_label(ui.lbl_eth_status, &eth_line);

    let active_v6 = ui
        .snapshot
        .ethernet_ifaces
        .iter()
        .find_map(|e| e.ipv6.as_deref())
        .or(ui.snapshot.wifi_ipv6.as_deref());
    let active_v4 = ui
        .snapshot
        .ethernet_ifaces
        .iter()
        .find_map(|e| e.ipv4.as_deref())
        .or(ui.snapshot.wifi_ipv4.as_deref());
    let ipv6_line = match (active_v6, active_v4) {
        (Some(v6), Some(v4)) => format!("IPv6 (Default): {}  ·  IPv4: {}", v6, v4),
        (Some(v6), None) => format!("IPv6 (Default): {}", v6),
        (None, Some(v4)) => format!("IPv6: Preferred (RFC 4941)  ·  IPv4: {}", v4),
        (None, None) => "IPv6: Enabled by default (SLAAC/DHCPv6 + RFC 4941 Privacy)".to_string(),
    };
    set_label(ui.lbl_ipv6_status, &ipv6_line);

    let fw_state = if ui.snapshot.firewall_active {
        "Active (nftables drop)"
    } else {
        "Configured (nftables drop)"
    };
    let tel_state = if ui.snapshot.zero_telemetry_active {
        "Zero telemetry (probes off · MAC randomized)"
    } else {
        "Policy 01 offline-first active"
    };
    set_label(
        ui.lbl_security_status,
        &format!("Firewall: {}  ·  {}", fw_state, tel_state),
    );

    update_activity_banner(ui);
    rebuild_wifi_list(ui);
}
