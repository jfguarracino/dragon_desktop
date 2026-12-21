//! Unit tests for `bes-network`.

use std::collections::HashSet;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use super::config::{NetworkConfig, NetworkSnapshot, WifiNetwork, CONNECTING_GUARD_MAX_AGE_SECS};
use super::connect::{
    build_nmcli_wifi_profile_args, build_nmcli_wifi_profile_args_with_security,
    classify_wifi_key_mgmt, friendly_nmcli_error, validate_wifi_interface, validate_wifi_ssid,
    WifiKeyMgmt,
};
use super::probe::{parse_ip_addr_output, parse_nmcli_wifi_scan, scan_sysfs_interfaces};
use super::radio::is_connecting_guard_active;
use super::ui_render::wifi_list_signature;

#[test]
fn test_default_network_config_wifi_off_ipv6_firewall_eth_priority() {
    let cfg = NetworkConfig::default();
    assert!(!cfg.wifi_enabled, "Wi-Fi must be OFF by default");
    assert!(cfg.eth_auto_disables_wifi, "Ethernet must auto-disable Wi-Fi");
    assert!(cfg.prefer_ipv6, "IPv6 must be preferred by default");
    assert!(cfg.firewall_enabled, "Firewall must be enabled by default");
    assert!(cfg.zero_telemetry, "Zero telemetry must be enabled by default");
}

#[test]
fn test_sysfs_scan_detects_ethernet_carrier_and_wifi() {
    let root = std::env::temp_dir().join(format!("bes_net_sysfs_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let eth0 = root.join("enp0s3");
    let wlan0 = root.join("wlan0");
    let lo = root.join("lo");
    let docker0 = root.join("docker0");
    fs::create_dir_all(&eth0).unwrap();
    fs::create_dir_all(wlan0.join("wireless")).unwrap();
    fs::create_dir_all(&lo).unwrap();
    fs::create_dir_all(&docker0).unwrap();

    fs::write(eth0.join("type"), "1\n").unwrap();
    fs::write(eth0.join("carrier"), "1\n").unwrap();
    fs::write(eth0.join("operstate"), "up\n").unwrap();
    fs::write(eth0.join("speed"), "1000\n").unwrap();

    let (eths, wifis) = scan_sysfs_interfaces(&root);
    assert_eq!(eths.len(), 1);
    assert_eq!(eths[0].name, "enp0s3");
    assert!(eths[0].carrier);
    assert_eq!(eths[0].speed_mbps, Some(1000));
    assert_eq!(wifis, vec!["wlan0".to_string()]);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn test_nmcli_profile_args_remember_vs_onetime_and_ipv6_default() {
    let rem = build_nmcli_wifi_profile_args("OfficeNet", Some("secret123"), true, Some("wlan0"));
    let add_rem = &rem[1];
    assert!(add_rem.windows(2).any(|w| w == ["con-name", "OfficeNet"]));
    assert!(add_rem.windows(2).any(|w| w == ["autoconnect", "yes"]));
    assert!(add_rem.windows(2).any(|w| w == ["ipv6.method", "auto"]));
    assert!(add_rem.windows(2).any(|w| w == ["ipv6.ip6-privacy", "2"]));
    assert!(add_rem.windows(2).any(|w| w == ["ipv6.may-fail", "yes"]));
    assert!(add_rem.windows(2).any(|w| w == ["connection.llmnr", "0"]));
    assert!(add_rem.windows(2).any(|w| w == ["connection.mdns", "0"]));

    let one = build_nmcli_wifi_profile_args("CafeWiFi", None, false, None);
    let add_one = &one[1];
    assert!(add_one.windows(2).any(|w| w == ["con-name", "besos-onetime-CafeWiFi"]));
    assert!(add_one.windows(2).any(|w| w == ["autoconnect", "no"]));
    assert!(add_one.windows(2).any(|w| w == ["ipv6.method", "auto"]));
    assert!(!add_one.iter().any(|a| a == "wifi-sec.psk"));
}

#[test]
fn test_parse_nmcli_wifi_scan_deduplicates_and_sorts() {
    let raw = " :CafeGuest::52\n\
               *:Home\\:5G:WPA2:80\n\
                :Home\\:5G:WPA2:40\n\
                :NewOffice:WPA2 WPA3:95\n";
    let mut rem = HashSet::new();
    rem.insert("Home:5G".to_string());
    let list = parse_nmcli_wifi_scan(raw, &rem, None);
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].ssid, "Home:5G");
    assert!(list[0].active);
    assert!(list[0].remembered);
    assert_eq!(list[1].ssid, "NewOffice");
    assert!(!list[1].remembered);
    assert_eq!(list[2].ssid, "CafeGuest");
    assert_eq!(list[2].security, "Open");
}

#[test]
fn test_parse_ip_addr_prefers_global_ipv6_over_link_local() {
    let raw = "2: enp0s3    inet 10.0.2.15/24 brd 10.0.2.255 scope global enp0s3\n\
               2: enp0s3    inet6 fe80::1234:5678/64 scope link\n\
               2: enp0s3    inet6 2001:db8:42::10/64 scope global dynamic\n";
    let (v6, v4) = parse_ip_addr_output(raw);
    assert_eq!(v6.as_deref(), Some("2001:db8:42::10"));
    assert_eq!(v4.as_deref(), Some("10.0.2.15"));
}

#[test]
fn test_classify_wifi_key_mgmt_supports_open_wpa2_wpa3_sae_and_wep() {
    assert_eq!(classify_wifi_key_mgmt(Some("Open"), false), WifiKeyMgmt::Open);
    assert_eq!(classify_wifi_key_mgmt(Some("WPA2"), false), WifiKeyMgmt::Open);
    assert_eq!(classify_wifi_key_mgmt(Some("WPA2"), true), WifiKeyMgmt::WpaPsk);
    assert_eq!(classify_wifi_key_mgmt(Some("WPA2 WPA3"), true), WifiKeyMgmt::WpaPsk);
    assert_eq!(classify_wifi_key_mgmt(Some("WPA3"), true), WifiKeyMgmt::Sae);
    assert_eq!(classify_wifi_key_mgmt(Some("SAE"), true), WifiKeyMgmt::Sae);
    assert_eq!(classify_wifi_key_mgmt(Some("WEP"), true), WifiKeyMgmt::Wep);
}

#[test]
fn test_nmcli_profile_args_with_security_save_flags_sae_and_timeout() {
    let cmds_sae = build_nmcli_wifi_profile_args_with_security(
        "Studio6E",
        Some("supersecret"),
        Some("WPA3"),
        true,
        Some("wlan0"),
    );
    let add_sae = &cmds_sae[1];
    let up_sae = &cmds_sae[2];
    assert!(add_sae.windows(2).any(|w| w == ["save", "yes"]));
    assert!(add_sae.windows(2).any(|w| w == ["wifi-sec.key-mgmt", "sae"]));
    assert!(add_sae.windows(2).any(|w| w == ["wifi-sec.psk-flags", "0"]));
    assert!(add_sae.windows(2).any(|w| w == ["connection.permissions", ""]));
    assert!(up_sae.windows(2).any(|w| w == ["--wait", "25"]));

    let cmds_once = build_nmcli_wifi_profile_args_with_security(
        "AirportWifi",
        Some("guestpass"),
        Some("WPA2"),
        false,
        Some("wlan0"),
    );
    let add_once = &cmds_once[1];
    assert!(add_once.windows(2).any(|w| w == ["con-name", "besos-onetime-AirportWifi"]));
    assert!(add_once.windows(2).any(|w| w == ["save", "no"]));
    assert!(add_once.windows(2).any(|w| w == ["autoconnect", "no"]));
    assert!(add_once.windows(2).any(|w| w == ["wifi-sec.key-mgmt", "wpa-psk"]));
    assert!(add_once.windows(2).any(|w| w == ["wifi-sec.psk-flags", "0"]));
}

#[test]
fn test_friendly_nmcli_error_translates_common_failures() {
    let wrong = friendly_nmcli_error(
        "HomeNet",
        "Error: Connection activation failed: Secrets were required, but not provided.",
    );
    assert!(wrong.contains("Wrong password") && wrong.contains("HomeNet"));

    let timeout = friendly_nmcli_error("HomeNet", "Error: Timeout 25 sec expired.");
    assert!(timeout.contains("Timed out") && timeout.contains("HomeNet"));

    let missing = friendly_nmcli_error("GhostNet", "Error: No network with SSID 'GhostNet' found.");
    assert!(missing.contains("out of range") && missing.contains("GhostNet"));

    let crashed = friendly_nmcli_error(
        "HomeNet",
        "Error: Message recipient disconnected from message bus without replying.",
    );
    assert!(crashed.contains("NetworkManager service restarted"));
}

#[test]
fn test_connecting_guard_active_fresh_stale_and_missing() {
    let p = std::env::temp_dir().join(format!("bes_net_guard_{}", std::process::id()));
    let _ = fs::remove_file(&p);
    assert!(!is_connecting_guard_active(&p));

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    fs::write(&p, format!("{}\n123:1\nbesos-onetime-Test\n", now)).unwrap();
    assert!(is_connecting_guard_active(&p));

    let stale = now.saturating_sub(CONNECTING_GUARD_MAX_AGE_SECS + 10);
    fs::write(&p, format!("{}\n123:1\nbesos-onetime-Test\n", stale)).unwrap();
    assert!(!is_connecting_guard_active(&p));

    let _ = fs::remove_file(&p);
}

#[test]
fn test_wifi_list_signature_detects_state_changes_and_stays_stable() {
    let snap = NetworkSnapshot {
        ethernet_ifaces: Vec::new(),
        ethernet_plugged_in: false,
        wifi_hardware_present: true,
        wifi_iface: Some("wlan0".into()),
        wifi_radio_on: true,
        active_wifi_ssid: None,
        active_wifi_one_time: false,
        wifi_ipv6: None,
        wifi_ipv4: None,
        ipv6_preferred: true,
        firewall_active: true,
        zero_telemetry_active: true,
        networks: vec![WifiNetwork {
            ssid: "HomeNet".into(),
            security: "WPA2".into(),
            signal: 80,
            active: false,
            remembered: false,
            one_time: false,
        }],
        remembered_ssids: Vec::new(),
    };
    let s1 = wifi_list_signature(&snap, None, false, false);
    let s2 = wifi_list_signature(&snap, None, false, false);
    assert_eq!(s1, s2, "identical state must produce identical signature to avoid UI rebuild");

    let s_conn = wifi_list_signature(&snap, Some("HomeNet"), false, false);
    let s_scan = wifi_list_signature(&snap, None, true, false);
    assert_ne!(s1, s_conn);
    assert_ne!(s1, s_scan);
}

#[test]
fn test_wifi_ssid_and_interface_validation() {
    assert_eq!(validate_wifi_ssid("MyHomeWiFi").unwrap(), "MyHomeWiFi");
    assert!(validate_wifi_ssid("").is_err());
    assert!(validate_wifi_ssid("Bad\nSSID").is_err());
    assert!(validate_wifi_ssid("Bad\0SSID").is_err());
    assert!(validate_wifi_ssid(&"A".repeat(33)).is_err());

    assert_eq!(validate_wifi_interface("wlan0").unwrap(), "wlan0");
    assert_eq!(validate_wifi_interface("wlp2s0").unwrap(), "wlp2s0");
    assert!(validate_wifi_interface("").is_err());
    assert!(validate_wifi_interface("-wlan0").is_err());
    assert!(validate_wifi_interface("../eth0").is_err());
    assert!(validate_wifi_interface("wlan0;id").is_err());
}
