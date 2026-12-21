//! Kernel sysfs readers for battery/charging and network connectivity status.

use std::fs;
use std::path::{Path, PathBuf};

/// Electrical charging / AC supply state reported by power sysfs nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargingState {
    Charging,
    Discharging,
    Full,
    AcOnly,
}

/// Battery charge level and AC/charging state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerStatus {
    pub battery_percent: Option<u8>,
    pub charging: ChargingState,
    pub ac_online: bool,
}

impl PowerStatus {
    /// Formats a compact human-readable status label for taskbars and status pills.
    pub fn format_label(&self) -> String {
        match (self.battery_percent, self.charging) {
            (Some(pct), ChargingState::Charging) => format!("⚡ {pct}% Charging"),
            (Some(pct), ChargingState::Full) => format!("🔌 {pct}% Full"),
            (Some(pct), ChargingState::Discharging) => format!("🔋 {pct}%"),
            (Some(pct), ChargingState::AcOnly) => format!("🔌 {pct}%"),
            (None, _) if self.ac_online => "🔌 AC".to_string(),
            (None, _) => "🔌 AC Power".to_string(),
        }
    }

    /// Formats a shorter compact badge for narrow taskbar/dock layouts.
    pub fn format_compact(&self) -> String {
        match (self.battery_percent, self.charging) {
            (Some(pct), ChargingState::Charging) => format!("⚡{pct}%"),
            (Some(pct), ChargingState::Full) => format!("🔌{pct}%"),
            (Some(pct), _) => format!("{pct}%"),
            (None, _) => "AC".to_string(),
        }
    }
}

/// Active network connectivity classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkKind {
    Wifi,
    Wired,
    Offline,
}

/// Active network connectivity and signal summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkStatus {
    pub kind: NetworkKind,
    pub interface: Option<String>,
    pub signal_pct: Option<u8>,
}

impl NetworkStatus {
    /// Formats a readable network indicator badge.
    pub fn format_label(&self) -> String {
        match self.kind {
            NetworkKind::Wifi => match self.signal_pct {
                Some(pct) => format!("Wi-Fi {pct}%"),
                None => "Wi-Fi".to_string(),
            },
            NetworkKind::Wired => "LAN".to_string(),
            NetworkKind::Offline => "Offline".to_string(),
        }
    }
}

/// Reads battery and charging status from a kernel `power_supply` sysfs directory.
pub fn read_power_status_from(sys_power_dir: &Path) -> PowerStatus {
    let mut best_bat_pct: Option<u8> = None;
    let mut best_state = ChargingState::AcOnly;
    let mut ac_online = false;

    if let Ok(entries) = fs::read_dir(sys_power_dir) {
        let mut names: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        names.sort();

        for dev_path in names {
            let supply_type = fs::read_to_string(dev_path.join("type"))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();

            if supply_type == "mains" || supply_type == "usb" {
                let online = fs::read_to_string(dev_path.join("online"))
                    .unwrap_or_default()
                    .trim()
                    .eq("1");
                if online {
                    ac_online = true;
                }
            } else if supply_type == "battery" {
                let cap = fs::read_to_string(dev_path.join("capacity"))
                    .ok()
                    .and_then(|s| s.trim().parse::<u8>().ok())
                    .map(|v| v.min(100));
                let raw_status = fs::read_to_string(dev_path.join("status"))
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase();
                let state = match raw_status.as_str() {
                    "charging" => ChargingState::Charging,
                    "discharging" => ChargingState::Discharging,
                    "full" => ChargingState::Full,
                    _ if ac_online => ChargingState::Full,
                    _ => ChargingState::Discharging,
                };
                if best_bat_pct.is_none() || cap.is_some() {
                    best_bat_pct = cap;
                    best_state = state;
                }
            }
        }
    }

    if best_bat_pct.is_none() || matches!(best_state, ChargingState::Charging | ChargingState::Full) {
        ac_online = true;
    }

    PowerStatus {
        battery_percent: best_bat_pct,
        charging: best_state,
        ac_online,
    }
}

/// Reads system battery and AC state from `/sys/class/power_supply`.
pub fn read_system_power_status() -> PowerStatus {
    read_power_status_from(Path::new("/sys/class/power_supply"))
}

fn parse_wireless_signal(proc_path: &Path, iface: &str) -> Option<u8> {
    let text = fs::read_to_string(proc_path).ok()?;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed
            .strip_prefix(iface)
            .and_then(|s| s.strip_prefix(':'))
        {
            if let Some(link_field) = rest.split_whitespace().nth(1) {
                let link_raw = link_field.trim_end_matches('.');
                if let Ok(q) = link_raw.parse::<f64>() {
                    let pct = ((q / 70.0) * 100.0).round().clamp(0.0, 100.0) as u8;
                    return Some(pct);
                }
            }
        }
    }
    None
}

/// Reads network connectivity state from a sysfs `/sys/class/net` directory and optional wireless stats.
pub fn read_network_status_from(sys_net_dir: &Path, wireless_proc: Option<&Path>) -> NetworkStatus {
    let mut wired_iface: Option<String> = None;

    if let Ok(entries) = fs::read_dir(sys_net_dir) {
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();

        for iface_path in paths {
            let Some(name) = iface_path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if name == "lo" {
                continue;
            }
            let oper = fs::read_to_string(iface_path.join("operstate"))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let carrier = fs::read_to_string(iface_path.join("carrier"))
                .unwrap_or_default()
                .trim()
                .eq("1");
            if oper != "up" && !carrier {
                continue;
            }

            let is_wifi = iface_path.join("wireless").exists() || name.starts_with("wl");
            if is_wifi {
                let sig = wireless_proc.and_then(|p| parse_wireless_signal(p, name));
                return NetworkStatus {
                    kind: NetworkKind::Wifi,
                    interface: Some(name.to_string()),
                    signal_pct: sig,
                };
            } else if wired_iface.is_none() {
                wired_iface = Some(name.to_string());
            }
        }
    }

    if let Some(iface) = wired_iface {
        NetworkStatus {
            kind: NetworkKind::Wired,
            interface: Some(iface),
            signal_pct: None,
        }
    } else {
        NetworkStatus {
            kind: NetworkKind::Offline,
            interface: None,
            signal_pct: None,
        }
    }
}

/// Reads live network connectivity from `/sys/class/net` and `/proc/net/wireless`.
pub fn read_system_network_status() -> NetworkStatus {
    read_network_status_from(
        Path::new("/sys/class/net"),
        Some(Path::new("/proc/net/wireless")),
    )
}
