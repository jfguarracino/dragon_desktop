//! Network interface counters, IPv4 discovery, `ss` socket counts, and `lm-sensors` parsing.

use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::fs;
use std::path::Path;
use std::process::Command;

use super::model::{run_c_locale_cmd, SensorEntry, SocketSummary};

/// Parses `/proc/net/dev` into `(interface_name, rx_bytes, tx_bytes)` tuples.
pub fn parse_proc_net_dev(raw: &str) -> Vec<(String, u64, u64)> {
    let mut out = Vec::new();
    for line in raw.lines().skip(2) {
        let Some((iface, rest)) = line.split_once(':') else {
            continue;
        };
        let mut it = rest.split_whitespace().filter_map(|t| t.parse::<u64>().ok());
        let Some(rx_bytes) = it.next() else { continue };
        let Some(tx_bytes) = it.nth(7) else { continue };
        out.push((iface.trim().to_string(), rx_bytes, tx_bytes));
    }
    out
}

pub(super) fn classify_net_interface(name: &str) -> String {
    if name == "lo" {
        "Loopback".to_string()
    } else if Path::new(&format!("/sys/class/net/{name}/wireless")).exists()
        || name.starts_with("wl")
    {
        "Wi-Fi".to_string()
    } else if name.starts_with("en") || name.starts_with("eth") {
        "Ethernet".to_string()
    } else if name.starts_with("br") || name.starts_with("veth") || name.starts_with("docker") {
        "Virtual".to_string()
    } else {
        "Network".to_string()
    }
}

pub(super) fn sample_debian_ip_addrs(ip_bin: &str) -> Option<HashMap<String, String>> {
    let out = Command::new(ip_bin)
        .args(["-j", "-4", "addr", "show"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val = serde_json::from_slice::<serde_json::Value>(&out.stdout).ok()?;
    let mut map = HashMap::new();
    for iface in val.as_array()? {
        let Some(name) = iface.get("ifname").and_then(|v| v.as_str()) else {
            continue;
        };
        if let Some(infos) = iface.get("addr_info").and_then(|v| v.as_array()) {
            for info in infos {
                if info.get("family").and_then(|v| v.as_str()) == Some("inet") {
                    if let Some(local) = info.get("local").and_then(|v| v.as_str()) {
                        map.insert(name.to_string(), local.to_string());
                        break;
                    }
                }
            }
        }
    }
    Some(map)
}

#[repr(C)]
struct IfAddrs {
    ifa_next: *mut IfAddrs,
    ifa_name: *const c_char,
    ifa_flags: u32,
    ifa_addr: *const SockAddrIn,
    ifa_netmask: *const c_void,
    ifa_ifu: *const c_void,
    ifa_data: *const c_void,
}

#[repr(C)]
struct SockAddrIn {
    sin_family: u16,
    sin_port: u16,
    sin_addr: [u8; 4],
    sin_zero: [u8; 8],
}

extern "C" {
    fn getifaddrs(ifap: *mut *mut IfAddrs) -> c_int;
    fn freeifaddrs(ifa: *mut IfAddrs);
}

/// Zero-dependency POSIX `getifaddrs(3)` IPv4 address fallback when `/usr/bin/ip` is unavailable.
pub(super) fn sample_ipv4_getifaddrs_fallback() -> HashMap<String, String> {
    const AF_INET: u16 = 2;
    let mut map = HashMap::new();
    let mut head: *mut IfAddrs = std::ptr::null_mut();
    unsafe {
        if getifaddrs(&mut head) != 0 || head.is_null() {
            return map;
        }
        let mut cur = head;
        while !cur.is_null() {
            let entry = &*cur;
            if !entry.ifa_name.is_null() && !entry.ifa_addr.is_null() {
                let sa = &*entry.ifa_addr;
                if sa.sin_family == AF_INET {
                    let name = CStr::from_ptr(entry.ifa_name)
                        .to_string_lossy()
                        .into_owned();
                    let ip = format!(
                        "{}.{}.{}.{}",
                        sa.sin_addr[0], sa.sin_addr[1], sa.sin_addr[2], sa.sin_addr[3]
                    );
                    map.entry(name).or_insert(ip);
                }
            }
            cur = entry.ifa_next;
        }
        freeifaddrs(head);
    }
    map
}

pub(super) fn sample_debian_ss(ss_bin: &str) -> Option<SocketSummary> {
    let stdout = run_c_locale_cmd(ss_bin, &["-tunH", "-a"])?;
    Some(parse_ss_sockets(&stdout))
}

/// Parses Debian `iproute2` `ss -tunH -a` output into a compact [`SocketSummary`].
pub fn parse_ss_sockets(raw: &str) -> SocketSummary {
    let mut sum = SocketSummary::default();
    let mut ports = HashSet::new();
    for line in raw.lines() {
        let mut it = line.split_whitespace();
        let Some(proto) = it.next() else { continue };
        let Some(state) = it.next() else { continue };
        let Some(local_addr) = it.nth(2) else { continue };
        if proto.starts_with("tcp") {
            match state {
                "ESTAB" => sum.tcp_established += 1,
                "LISTEN" => {
                    sum.tcp_listen += 1;
                    if let Some(port) = local_addr.rsplit(':').next() {
                        if !port.is_empty() && port != "*" {
                            ports.insert(format!("TCP:{port}"));
                        }
                    }
                }
                _ => sum.tcp_other += 1,
            }
        } else if proto.starts_with("udp") {
            sum.udp_total += 1;
        }
    }
    let mut sorted_ports: Vec<String> = ports.into_iter().collect();
    sorted_ports.sort();
    sorted_ports.truncate(8);
    sum.listening_ports = sorted_ports;
    sum
}

pub(super) fn sample_sensors(sensors_bin: Option<&str>) -> Vec<SensorEntry> {
    if let Some(stdout) = sensors_bin.and_then(|bin| run_c_locale_cmd(bin, &["-j"])) {
        let parsed = parse_sensors_json(&stdout);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    sample_sysfs_thermal_fallback()
}

/// Parses Debian `lm-sensors` `sensors -j` JSON into structured [`SensorEntry`] readings.
pub fn parse_sensors_json(raw: &str) -> Vec<SensorEntry> {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let Some(chips) = root.as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (chip_name, chip_val) in chips {
        let Some(features) = chip_val.as_object() else {
            continue;
        };
        for (feat_label, feat_val) in features {
            if feat_label == "Adapter" {
                continue;
            }
            let Some(sub) = feat_val.as_object() else {
                continue;
            };
            let mut input_val: Option<f64> = None;
            let mut max_val: Option<f64> = None;
            let mut crit_val: Option<f64> = None;
            let mut kind = "";
            let mut unit = "";

            for (k, v) in sub {
                let Some(num) = v.as_f64() else { continue };
                if k.ends_with("_input") {
                    input_val = Some(num);
                    if k.starts_with("temp") {
                        kind = "Temperature";
                        unit = "°C";
                    } else if k.starts_with("fan") {
                        kind = "Fan";
                        unit = "RPM";
                    } else if k.starts_with("in") {
                        kind = "Voltage";
                        unit = "V";
                    } else if k.starts_with("power") {
                        kind = "Power";
                        unit = "W";
                    }
                } else if k.ends_with("_max") {
                    max_val = Some(num);
                } else if k.ends_with("_crit") {
                    crit_val = Some(num);
                }
            }

            if let Some(value) = input_val {
                if !kind.is_empty() {
                    out.push(SensorEntry {
                        chip: chip_name.clone(),
                        label: feat_label.clone(),
                        kind: kind.to_string(),
                        value,
                        unit: unit.to_string(),
                        max_value: max_val,
                        crit_value: crit_val,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.label.cmp(&b.label)));
    out
}

fn sample_sysfs_thermal_fallback() -> Vec<SensorEntry> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().into_owned();
            if !fname.starts_with("thermal_zone") {
                continue;
            }
            let p = entry.path();
            let Ok(raw_temp) = fs::read_to_string(p.join("temp")) else {
                continue;
            };
            let Ok(milli_c) = raw_temp.trim().parse::<f64>() else {
                continue;
            };
            let label = fs::read_to_string(p.join("type"))
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| fname.clone());
            out.push(SensorEntry {
                chip: "ACPI Thermal".to_string(),
                label,
                kind: "Temperature".to_string(),
                value: milli_c / 1000.0,
                unit: "°C".to_string(),
                max_value: Some(85.0),
                crit_value: Some(100.0),
            });
        }
    }
    out
}
