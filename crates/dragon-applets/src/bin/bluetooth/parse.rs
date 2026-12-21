//! BlueZ `bluetoothctl` output parsers, device classification, sorting, and command builders.

use std::collections::HashSet;

use super::config::{BluetoothDevice, MAX_UNNAMED_BLE_DEVICES};

/// Strips ANSI terminal escape codes and carriage returns emitted by `bluetoothctl`.
pub fn strip_ansi_codes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if matches!(chars.peek(), Some('[')) {
                chars.next();
                for nc in chars.by_ref() {
                    if ('@'..='~').contains(&nc) {
                        break;
                    }
                }
            }
        } else if c != '\r' && (!c.is_control() || c == '\n' || c == '\t') {
            out.push(c);
        }
    }
    out
}

/// Validates a canonical `AA:BB:CC:DD:EE:FF` Bluetooth MAC address.
pub fn is_valid_mac(mac: &str) -> bool {
    let parts: Vec<&str> = mac.split(':').collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Parses `bluetoothctl devices` output into unique `(MAC, Name)` pairs.
pub fn parse_bluetoothctl_devices(raw: &str) -> Vec<(String, String)> {
    let clean = strip_ansi_codes(raw);
    let mut seen = HashSet::new();
    let mut devices = Vec::new();

    for line in clean.lines() {
        let trimmed = line.trim();
        let Some(idx) = trimmed.find("Device ") else {
            continue;
        };
        let rest = trimmed[idx + "Device ".len()..].trim();
        let mut parts = rest.splitn(2, char::is_whitespace);
        let Some(mac_raw) = parts.next() else {
            continue;
        };
        let mac = mac_raw.trim().to_ascii_uppercase();
        if !is_valid_mac(&mac) || !seen.insert(mac.clone()) {
            continue;
        }
        let name = parts
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&mac)
            .to_string();
        devices.push((mac, name));
    }
    devices
}

fn classify_icon_kind(icon: &str) -> (&'static str, bool) {
    match icon {
        "audio-card" | "audio-speakers" => ("Speaker / Audio", true),
        "audio-headphones" | "audio-headset" => ("Headphones / Headset", true),
        "input-keyboard" => ("Keyboard", false),
        "input-mouse" => ("Mouse", false),
        "input-gaming" => ("Game Controller", false),
        "input-tablet" => ("Drawing Tablet", false),
        "phone" => ("Phone", false),
        "computer" => ("Computer", false),
        "camera-photo" | "camera-video" => ("Camera", false),
        "printer" => ("Printer", false),
        "network-wireless" => ("Network Device", false),
        _ => ("Bluetooth Device", false),
    }
}

/// Parses a BlueZ integer/hex-annotated field like `RSSI: 0xffffffca (-54)` or `RSSI: -54`.
fn parse_bluez_signed_int(val: &str) -> Option<i32> {
    if let (Some(l), Some(r)) = (val.rfind('('), val.rfind(')')) {
        if r > l + 1 {
            if let Ok(n) = val[l + 1..r].trim().parse::<i32>() {
                return Some(n);
            }
        }
    }
    val.split_whitespace()
        .next()
        .and_then(|s| s.trim().parse::<i32>().ok())
}

/// Parses `bluetoothctl info <MAC>` output into a rich `BluetoothDevice` record.
pub fn parse_bluetoothctl_info(mac: &str, fallback_name: &str, raw: &str) -> BluetoothDevice {
    let clean = strip_ansi_codes(raw);
    let mut name: Option<String> = None;
    let mut alias: Option<String> = None;
    let mut icon_kind = String::new();
    let mut paired = false;
    let mut trusted = false;
    let mut connected = false;
    let mut rssi: Option<i32> = None;
    let mut battery_pct: Option<u8> = None;
    let mut has_audio_uuid = false;

    for line in clean.lines() {
        let Some((k, v_raw)) = line.trim().split_once(':') else {
            continue;
        };
        let val = v_raw.trim();
        match k.trim() {
            "Name" if !val.is_empty() => name = Some(val.to_string()),
            "Alias" if !val.is_empty() => alias = Some(val.to_string()),
            "Icon" => icon_kind = val.to_string(),
            "Paired" => paired = val.eq_ignore_ascii_case("yes"),
            "Trusted" => trusted = val.eq_ignore_ascii_case("yes"),
            "Connected" => connected = val.eq_ignore_ascii_case("yes"),
            "RSSI" => rssi = parse_bluez_signed_int(val),
            "Battery Percentage" => {
                if let Some(n) = parse_bluez_signed_int(val).filter(|n| (0..=100).contains(n)) {
                    battery_pct = Some(n as u8);
                }
            }
            "UUID" => {
                let lower = val.to_ascii_lowercase();
                if [
                    "audio sink",
                    "0000110b",
                    "00001108",
                    "0000111e",
                    "headset",
                    "handsfree",
                ]
                .iter()
                .any(|tok| lower.contains(tok))
                {
                    has_audio_uuid = true;
                }
            }
            _ => {}
        }
    }

    let (mut dev_type, mut is_audio) = classify_icon_kind(&icon_kind);
    if has_audio_uuid {
        is_audio = true;
        if dev_type == "Bluetooth Device" {
            dev_type = "Speaker / Audio";
        }
    }

    let display_name = alias
        .or(name)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_name.to_string());

    BluetoothDevice {
        mac: mac.to_ascii_uppercase(),
        name: display_name,
        device_type: dev_type.to_string(),
        icon_kind,
        paired,
        trusted,
        connected,
        rssi,
        battery_pct,
        is_audio,
    }
}

/// Returns true when a device only exposes its raw MAC address (`AA-BB-CC-DD-EE-FF`) as its name.
pub fn is_unnamed_mac_device(dev: &BluetoothDevice) -> bool {
    dev.name.replace('-', ":").eq_ignore_ascii_case(&dev.mac)
}

/// Sorts discovered Bluetooth devices: Connected -> Paired -> Named Nearby (Audio first) -> unnamed BLE.
pub fn sort_bluetooth_devices(devices: &mut Vec<BluetoothDevice>) {
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.paired.cmp(&a.paired))
            .then_with(|| is_unnamed_mac_device(a).cmp(&is_unnamed_mac_device(b)))
            .then_with(|| b.is_audio.cmp(&a.is_audio))
            .then_with(|| b.rssi.unwrap_or(-120).cmp(&a.rssi.unwrap_or(-120)))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    let mut unnamed_kept = 0usize;
    devices.retain(|d| {
        if d.connected || d.paired || !is_unnamed_mac_device(d) {
            true
        } else if unnamed_kept < MAX_UNNAMED_BLE_DEVICES {
            unnamed_kept += 1;
            true
        } else {
            false
        }
    });
}

/// Computes the PipeWire/PulseAudio BlueZ sink prefix for a MAC address (`bluez_output.AA_BB_...`).
pub fn format_bluez_sink_prefix(mac: &str) -> String {
    format!("bluez_output.{}", mac.to_ascii_uppercase().replace(':', "_"))
}

/// Builds the ordered `bluetoothctl` command sequence for connecting to a device.
#[cfg_attr(not(test), allow(dead_code))]
pub fn build_connect_commands(mac: &str, already_paired: bool) -> Vec<String> {
    let mut cmds = vec![
        "power on".to_string(),
        "pairable on".to_string(),
        "agent NoInputNoOutput".to_string(),
        "default-agent".to_string(),
    ];
    if !already_paired {
        cmds.push(format!("pair {}", mac));
    }
    cmds.push(format!("trust {}", mac));
    cmds.push(format!("connect {}", mac));
    cmds
}
