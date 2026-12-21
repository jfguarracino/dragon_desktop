//! Real-time network snapshot collection, non-destructive Wi-Fi scanning, and virtual test mode.

use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use super::config::{EthernetInterface, NetworkSnapshot, WifiNetwork, ONETIME_PREFIX};
use super::probe::{
    is_firewall_active, is_ipv6_default_enabled, is_zero_telemetry_configured,
    parse_nmcli_wifi_scan, query_interface_ips, query_wifi_radio_enabled, scan_sysfs_interfaces,
};
use super::radio::{
    ensure_network_manager_running, query_active_wifi_connection, query_remembered_wifi_ssids,
    read_tracked_onetime_ssid, shut_down_wifi_hardware,
};

pub fn is_virtual_network_mode() -> bool {
    std::env::var("BESOS_VIRTUAL_NETWORK").is_ok_and(|v| !v.is_empty())
}

pub fn virtual_sample_networks() -> Vec<WifiNetwork> {
    vec![
        WifiNetwork {
            ssid: "BesOS-Studio-5G".into(),
            security: "WPA2 WPA3".into(),
            signal: 92,
            active: false,
            remembered: false,
            one_time: false,
        },
        WifiNetwork {
            ssid: "HomeFiber_5G".into(),
            security: "WPA2".into(),
            signal: 78,
            active: false,
            remembered: true,
            one_time: false,
        },
        WifiNetwork {
            ssid: "CafeGuest".into(),
            security: "Open".into(),
            signal: 54,
            active: false,
            remembered: false,
            one_time: false,
        },
    ]
}

fn virtual_snapshot(mode: &str) -> Option<NetworkSnapshot> {
    let (eth_carrier, wifi_on, networks) = match mode {
        "eth_plugged" => (true, false, Vec::new()),
        "wifi_on_scan" => (false, true, virtual_sample_networks()),
        "wifi_off_no_eth" => (false, false, Vec::new()),
        _ => return None,
    };
    Some(NetworkSnapshot {
        ethernet_ifaces: vec![EthernetInterface {
            name: "enp0s3".into(),
            carrier: eth_carrier,
            speed_mbps: eth_carrier.then_some(1000),
            ipv6: eth_carrier.then(|| "2001:db8:bes0::42".into()),
            ipv4: eth_carrier.then(|| "10.0.2.15".into()),
        }],
        ethernet_plugged_in: eth_carrier,
        wifi_hardware_present: true,
        wifi_iface: Some("wlan0".into()),
        wifi_radio_on: wifi_on,
        active_wifi_ssid: None,
        active_wifi_one_time: false,
        wifi_ipv6: None,
        wifi_ipv4: None,
        ipv6_preferred: true,
        firewall_active: true,
        zero_telemetry_active: true,
        networks,
        remembered_ssids: vec!["HomeFiber_5G".into()],
    })
}

/// Non-destructive Wi-Fi scanner: triggers a best-effort rescan without letting NetworkManager's
/// 30-second scan cooldown wipe out already-discovered APs, then reads `--rescan no`.
fn scan_wifi_networks(
    wifi_iface: Option<&str>,
    rescan: bool,
    remembered_set: &HashSet<String>,
    active_wifi_ssid: Option<&str>,
    active_wifi_one_time: bool,
) -> (Vec<WifiNetwork>, Option<String>) {
    let mut scan_note: Option<String> = None;

    if rescan {
        let mut r_args = vec!["dev", "wifi", "rescan"];
        if let Some(iface) = wifi_iface.filter(|s| !s.is_empty()) {
            r_args.extend(["ifname", iface]);
        }
        if let Ok(out) = Command::new("nmcli")
            .args(&r_args)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
        {
            if out.status.success() {
                // Give wpa_supplicant a short window to populate newly received beacons
                thread::sleep(Duration::from_millis(750));
            } else {
                let err = String::from_utf8_lossy(&out.stderr).to_ascii_lowercase();
                if err.contains("not allowed")
                    || err.contains("immediately")
                    || err.contains("already in progress")
                {
                    scan_note = Some(
                        "Showing latest scan results (adapter recently scanned).".to_string(),
                    );
                }
            }
        }
    }

    let mut list_args = vec![
        "-t",
        "-f",
        "IN-USE,SSID,SECURITY,SIGNAL",
        "dev",
        "wifi",
        "list",
        "--rescan",
        "no",
    ];
    if let Some(iface) = wifi_iface.filter(|s| !s.is_empty()) {
        list_args.extend(["ifname", iface]);
    }

    let mut networks = Command::new("nmcli")
        .args(&list_args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map(|o| {
            let onetime_ref = active_wifi_one_time.then_some(active_wifi_ssid).flatten();
            parse_nmcli_wifi_scan(&String::from_utf8_lossy(&o.stdout), remembered_set, onetime_ref)
        })
        .unwrap_or_default();

    // Ensure an actively connected network (e.g., hidden SSID) always appears at top of the list
    if let Some(active_ssid) = active_wifi_ssid {
        if !networks.iter().any(|n| n.ssid == active_ssid) {
            networks.insert(
                0,
                WifiNetwork {
                    ssid: active_ssid.to_string(),
                    security: "WPA2".to_string(),
                    signal: 100,
                    active: true,
                    remembered: !active_wifi_one_time && remembered_set.contains(active_ssid),
                    one_time: active_wifi_one_time,
                },
            );
        }
    }

    (networks, scan_note)
}

/// Collects a full real-time `NetworkSnapshot` along with an optional scan note.
pub fn collect_network_snapshot_with_note(rescan: bool) -> (NetworkSnapshot, Option<String>) {
    if let Ok(vmode) = std::env::var("BESOS_VIRTUAL_NETWORK") {
        if let Some(snap) = virtual_snapshot(&vmode) {
            return (snap, None);
        }
    }

    let _ = ensure_network_manager_running();

    let (mut eths, wifis) = scan_sysfs_interfaces(Path::new("/sys/class/net"));
    for eth in &mut eths {
        if eth.carrier {
            let (v6, v4) = query_interface_ips(&eth.name);
            eth.ipv6 = v6;
            eth.ipv4 = v4;
        }
    }
    let ethernet_plugged_in = eths.iter().any(|e| e.carrier);
    let wifi_iface = wifis.into_iter().next();
    let wifi_hardware_present = wifi_iface.is_some();

    if ethernet_plugged_in && query_wifi_radio_enabled() {
        shut_down_wifi_hardware();
    }

    let wifi_radio_on = !ethernet_plugged_in && query_wifi_radio_enabled();
    let remembered_set = query_remembered_wifi_ssids();
    let mut remembered_ssids: Vec<String> = remembered_set.iter().cloned().collect();
    remembered_ssids.sort();

    let active_conn = query_active_wifi_connection();
    let tracked_onetime = read_tracked_onetime_ssid();
    let active_wifi_one_time = active_conn.as_ref().is_some_and(|(name, ssid)| {
        name.starts_with(ONETIME_PREFIX) || tracked_onetime.as_deref() == Some(ssid.as_str())
    });
    let active_wifi_ssid = active_conn.map(|(_, ssid)| ssid);

    let (wifi_ipv6, wifi_ipv4) = match wifi_iface.as_deref() {
        Some(w) if wifi_radio_on && active_wifi_ssid.is_some() => query_interface_ips(w),
        _ => (None, None),
    };

    let (networks, scan_note) = if wifi_radio_on && wifi_hardware_present {
        scan_wifi_networks(
            wifi_iface.as_deref(),
            rescan,
            &remembered_set,
            active_wifi_ssid.as_deref(),
            active_wifi_one_time,
        )
    } else {
        (Vec::new(), None)
    };

    (
        NetworkSnapshot {
            ethernet_ifaces: eths,
            ethernet_plugged_in,
            wifi_hardware_present,
            wifi_iface,
            wifi_radio_on,
            active_wifi_ssid,
            active_wifi_one_time,
            wifi_ipv6,
            wifi_ipv4,
            ipv6_preferred: is_ipv6_default_enabled(),
            firewall_active: is_firewall_active(),
            zero_telemetry_active: is_zero_telemetry_configured(),
            networks,
            remembered_ssids,
        },
        scan_note,
    )
}

pub fn collect_network_snapshot(rescan: bool) -> NetworkSnapshot {
    collect_network_snapshot_with_note(rescan).0
}
