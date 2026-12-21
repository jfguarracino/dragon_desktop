//! Wi-Fi profile generation, input validation, connection, disconnection, and forget actions.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use super::config::{ONETIME_PREFIX, ONETIME_TRACK_FILE};
use super::probe::{query_wifi_radio_enabled, run_quiet, scan_sysfs_interfaces};
use super::radio::{
    enable_wifi_hardware, ensure_network_manager_running, purge_ephemeral_onetime_profiles,
    query_active_wifi_connection, query_remembered_wifi_ssids, shut_down_wifi_hardware,
    ConnectingGuard, BACKEND_CONNECT_GEN,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiKeyMgmt {
    Open,
    WpaPsk,
    Sae,
    Wep,
}

/// Selects the appropriate NetworkManager `wifi-sec.key-mgmt` mode from scanned AP security flags.
pub fn classify_wifi_key_mgmt(security: Option<&str>, has_password: bool) -> WifiKeyMgmt {
    if !has_password {
        return WifiKeyMgmt::Open;
    }
    let sec = security.unwrap_or("").to_ascii_uppercase();
    if (sec.contains("WPA3") || sec.contains("SAE"))
        && !sec.contains("WPA2")
        && !sec.contains("WPA1")
    {
        return WifiKeyMgmt::Sae;
    }
    if sec.contains("WEP") && !sec.contains("WPA") {
        return WifiKeyMgmt::Wep;
    }
    WifiKeyMgmt::WpaPsk
}

/// Translates raw `nmcli` error output into concise, user-friendly feedback.
pub fn friendly_nmcli_error(ssid: &str, raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("secrets were required")
        || lower.contains("no secrets")
        || lower.contains("invalid psk")
        || lower.contains("802-11-wireless-security.psk")
    {
        return format!("Wrong password or authentication failed for '{}'.", ssid);
    }
    if lower.contains("timeout") || lower.contains("timed out") {
        return format!(
            "Timed out connecting to '{}' — check password or signal strength.",
            ssid
        );
    }
    if lower.contains("no network with ssid") || lower.contains("not found") {
        return format!("Network '{}' is out of range or hidden.", ssid);
    }
    if lower.contains("networkmanager is not running")
        || lower.contains("message recipient disconnected")
    {
        return "NetworkManager service restarted — please click Connect again.".to_string();
    }
    let cleaned = raw.trim().trim_start_matches("Error:").trim();
    if cleaned.is_empty() {
        format!("Could not connect to '{}'.", ssid)
    } else {
        cleaned.to_string()
    }
}

/// Constructs deterministic `nmcli` arguments to connect to a Wi-Fi network with:
/// - IPv6 by default (`ipv6.method auto`, `ipv6.may-fail yes`, RFC 4941 `ipv6.ip6-privacy 2`,
///   `ipv6.addr-gen-mode stable-privacy`)
/// - Zero telemetry (`connection.llmnr 0`, `connection.mdns 0`) & `wifi.powersave 2`
/// - System-owned secrets (`wifi-sec.psk-flags 0`, `connection.permissions ""`) so headless/live
///   sessions without a desktop keyring daemon never hang waiting for a secret agent
/// - Remember (`autoconnect yes`, `save yes`) OR One-Time (`autoconnect no`, `save no`, volatile).
pub fn build_nmcli_wifi_profile_args_with_security(
    ssid: &str,
    password: Option<&str>,
    security: Option<&str>,
    remember: bool,
    wifi_iface: Option<&str>,
) -> Vec<Vec<String>> {
    let conn_name = if remember {
        ssid.to_string()
    } else {
        format!("{}{}", ONETIME_PREFIX, ssid)
    };
    let flag = if remember { "yes" } else { "no" };

    let del_cmd = vec![
        "connection".into(),
        "delete".into(),
        "id".into(),
        conn_name.clone(),
    ];

    let mut add_cmd: Vec<String> = [
        "connection", "add",
        "type", "wifi",
        "con-name", &conn_name,
        "ssid", ssid,
        "autoconnect", flag,
        "save", flag,
        "connection.permissions", "",
        "ipv6.method", "auto",
        "ipv6.may-fail", "yes",
        "ipv6.ip6-privacy", "2",
        "ipv6.addr-gen-mode", "stable-privacy",
        "wifi.powersave", "2",
        "connection.llmnr", "0",
        "connection.mdns", "0",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();

    if let Some(iface) = wifi_iface.filter(|s| !s.is_empty()) {
        add_cmd.extend(["ifname".into(), iface.to_string()]);
    }
    if let Some(pw) = password.filter(|p| !p.is_empty()) {
        match classify_wifi_key_mgmt(security, true) {
            WifiKeyMgmt::Sae => add_cmd.extend([
                "wifi-sec.key-mgmt".into(),
                "sae".into(),
                "wifi-sec.psk".into(),
                pw.to_string(),
                "wifi-sec.psk-flags".into(),
                "0".into(),
            ]),
            WifiKeyMgmt::Wep => add_cmd.extend([
                "wifi-sec.key-mgmt".into(),
                "none".into(),
                "wifi-sec.wep-key0".into(),
                pw.to_string(),
                "wifi-sec.wep-key-type".into(),
                "1".into(),
            ]),
            WifiKeyMgmt::WpaPsk | WifiKeyMgmt::Open => add_cmd.extend([
                "wifi-sec.key-mgmt".into(),
                "wpa-psk".into(),
                "wifi-sec.psk".into(),
                pw.to_string(),
                "wifi-sec.psk-flags".into(),
                "0".into(),
            ]),
        }
    }

    let up_cmd = vec![
        "--wait".into(),
        "25".into(),
        "connection".into(),
        "up".into(),
        "id".into(),
        conn_name,
    ];

    vec![del_cmd, add_cmd, up_cmd]
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn build_nmcli_wifi_profile_args(
    ssid: &str,
    password: Option<&str>,
    remember: bool,
    wifi_iface: Option<&str>,
) -> Vec<Vec<String>> {
    build_nmcli_wifi_profile_args_with_security(ssid, password, None, remember, wifi_iface)
}

/// Validates a Wi-Fi SSID against IEEE 802.11 length and control-character limits.
pub fn validate_wifi_ssid(ssid: &str) -> Result<String, String> {
    let clean = ssid.trim();
    if clean.is_empty() {
        return Err("Please enter a network name (SSID).".to_string());
    }
    if clean.len() > 32 {
        return Err("Network name (SSID) exceeds 32-byte limit.".to_string());
    }
    if clean.chars().any(|c| c.is_control()) {
        return Err("Network name (SSID) contains invalid control characters.".to_string());
    }
    Ok(clean.to_string())
}

/// Validates a network interface name (e.g. `wlan0`, `wlp2s0`) against path traversal or flag injection.
pub fn validate_wifi_interface(iface: &str) -> Result<String, String> {
    let clean = iface.trim();
    if clean.is_empty()
        || clean.len() > 32
        || clean.starts_with('-')
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
    {
        return Err(format!("Invalid wireless interface name '{}'.", iface));
    }
    Ok(clean.to_string())
}

fn run_nmcli_checked(args: &[String]) -> Result<std::process::Output, String> {
    Command::new("nmcli")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Failed to invoke nmcli: {e}"))
}

/// Connects to a Wi-Fi network, honoring Ethernet priority, IPv6-by-default, and
/// "Connect and Remember" vs "Connect This One Time".
pub fn connect_wifi_network_with_security(
    ssid: &str,
    password: Option<&str>,
    security: Option<&str>,
    remember: bool,
    wifi_iface: Option<&str>,
) -> Result<String, String> {
    let clean_ssid_owned = validate_wifi_ssid(ssid)?;
    let clean_ssid = clean_ssid_owned.as_str();
    if let Some(pw) = password {
        if pw.chars().any(|c| matches!(c, '\0' | '\n' | '\r')) {
            return Err("Wi-Fi passphrase contains invalid control characters.".to_string());
        }
    }

    // Deterministic virtual hardware mode for automated UI & CLI verification
    if std::env::var("BESOS_VIRTUAL_NETWORK").is_ok_and(|v| !v.is_empty()) {
        if password == Some("slowpass") {
            thread::sleep(Duration::from_secs(3));
            return Err(format!(
                "Connection to '{}' timed out (no reply from access point).",
                clean_ssid
            ));
        }
        if password == Some("wrongpass") {
            return Err(format!(
                "Wrong password or authentication failed for '{}'.",
                clean_ssid
            ));
        }
        let mode_txt = if remember {
            "Remembered · IPv6 preferred"
        } else {
            "This One Time — will be forgotten on disconnect"
        };
        return Ok(format!("Connected to '{}' ({})", clean_ssid, mode_txt));
    }

    let (eths, wifis) = scan_sysfs_interfaces(Path::new("/sys/class/net"));
    if eths.iter().any(|e| e.carrier) {
        shut_down_wifi_hardware();
        return Err("Ethernet cable is plugged in — Wi-Fi is shut down automatically.".to_string());
    }
    if !ensure_network_manager_running() {
        return Err("NetworkManager service is unavailable.".to_string());
    }

    let eff_iface = match wifi_iface.filter(|s| !s.trim().is_empty()) {
        Some(raw_iface) => Some(validate_wifi_interface(raw_iface)?),
        None => wifis.into_iter().next(),
    };

    let conn_name = if remember {
        clean_ssid.to_string()
    } else {
        format!("{}{}", ONETIME_PREFIX, clean_ssid)
    };
    let my_gen = BACKEND_CONNECT_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    let _guard = ConnectingGuard::acquire(&conn_name, my_gen);

    if !query_wifi_radio_enabled() {
        let _ = enable_wifi_hardware();
    }
    if let Some(ref iface) = eff_iface {
        run_quiet("nmcli", &["device", "set", iface, "managed", "yes"]);
    }

    // Cleanly disconnect any currently active/stuck Wi-Fi connection before switching networks
    if query_active_wifi_connection().is_some() {
        if let Some(ref iface) = eff_iface {
            run_quiet("nmcli", &["device", "disconnect", iface]);
            thread::sleep(Duration::from_millis(250));
        }
    }

    // Bring up already-remembered profile directly when no new password is supplied
    let remembered_set = query_remembered_wifi_ssids();
    if remember && password.is_none_or(str::is_empty) && remembered_set.contains(clean_ssid) {
        let up = run_nmcli_checked(&[
            "--wait".into(),
            "20".into(),
            "connection".into(),
            "up".into(),
            "id".into(),
            clean_ssid.into(),
        ])?;
        if up.status.success() {
            return Ok(format!(
                "Connected to '{}' (Remembered · IPv6 preferred)",
                clean_ssid
            ));
        }
        return Err(friendly_nmcli_error(
            clean_ssid,
            &String::from_utf8_lossy(&up.stderr),
        ));
    }

    purge_ephemeral_onetime_profiles(false);

    let cmds = build_nmcli_wifi_profile_args_with_security(
        clean_ssid,
        password,
        security,
        remember,
        eff_iface.as_deref(),
    );
    let _ = Command::new("nmcli")
        .args(&cmds[0])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    let add_out = run_nmcli_checked(&cmds[1])?;
    if !add_out.status.success() {
        let _ = ensure_network_manager_running();
        return Err(friendly_nmcli_error(
            clean_ssid,
            &String::from_utf8_lossy(&add_out.stderr),
        ));
    }

    let up_out = run_nmcli_checked(&cmds[2])?;
    if up_out.status.success() {
        if !remember {
            let _ = fs::write(ONETIME_TRACK_FILE, format!("{}\n", clean_ssid));
            Ok(format!(
                "Connected to '{}' (This One Time — will be forgotten on disconnect)",
                clean_ssid
            ))
        } else {
            Ok(format!(
                "Connected to '{}' (Remembered · IPv6 preferred)",
                clean_ssid
            ))
        }
    } else {
        // Delete failed newly created profile immediately so NM never loops on a bad password
        // or wrongly marks a failed connection as [Remembered].
        let _ = Command::new("nmcli")
            .args(&cmds[0])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        // Only disconnect if no newer connection attempt has superseded this one
        if BACKEND_CONNECT_GEN.load(Ordering::Acquire) == my_gen {
            if let Some(ref iface) = eff_iface {
                run_quiet("nmcli", &["device", "disconnect", iface]);
            }
        }
        Err(friendly_nmcli_error(
            clean_ssid,
            &String::from_utf8_lossy(&up_out.stderr),
        ))
    }
}

pub fn connect_wifi_network(
    ssid: &str,
    password: Option<&str>,
    remember: bool,
    wifi_iface: Option<&str>,
) -> Result<String, String> {
    connect_wifi_network_with_security(ssid, password, None, remember, wifi_iface)
}

pub fn disconnect_wifi(wifi_iface: Option<&str>) {
    if let Some(raw_iface) = wifi_iface {
        if let Ok(iface) = validate_wifi_interface(raw_iface) {
            run_quiet("nmcli", &["device", "disconnect", &iface]);
        }
    } else if let Some((name, _)) = query_active_wifi_connection() {
        run_quiet("nmcli", &["connection", "down", "id", &name]);
    }
    purge_ephemeral_onetime_profiles(false);
}

pub fn forget_wifi_network(ssid: &str) -> bool {
    let Ok(clean_ssid) = validate_wifi_ssid(ssid) else {
        return false;
    };
    let onetime = format!("{}{}", ONETIME_PREFIX, clean_ssid);
    run_quiet("nmcli", &["connection", "delete", "id", &onetime]);
    run_quiet("nmcli", &["connection", "delete", "id", &clean_ssid])
}
