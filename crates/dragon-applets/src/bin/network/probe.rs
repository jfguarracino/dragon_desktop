//! Sysfs interface inspection, IP/nmcli parsing, rfkill, firewall, and security posture probes.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use super::config::{EthernetInterface, WifiNetwork};

pub fn run_quiet(bin: &str, args: &[&str]) -> bool {
    Command::new(bin)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub fn run_stdout(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn read_trimmed(path: &Path) -> String {
    fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Returns `true` if `iface` looks like a physical wired Ethernet port (not loopback,
/// Wi-Fi, or virtual container/VPN tunnel).
pub fn is_physical_ethernet_iface(sys_net_dir: &Path, iface: &str) -> bool {
    if iface.is_empty() || iface == "lo" || iface.starts_with('.') {
        return false;
    }
    const NON_PHYSICAL_PREFIXES: &[&str] = &[
        "wl", "docker", "virbr", "veth", "br-", "tun", "tap", "wg", "dummy",
    ];
    if NON_PHYSICAL_PREFIXES.iter().any(|p| iface.starts_with(p)) {
        return false;
    }
    let dir = sys_net_dir.join(iface);
    if !dir.is_dir() || dir.join("wireless").exists() || dir.join("phy80211").exists() {
        return false;
    }
    // ARPHRD_ETHER == 1
    let if_type = read_trimmed(&dir.join("type"));
    if_type.is_empty() || if_type == "1"
}

/// Scans `sys_net_dir` (normally `/sys/class/net`) for physical Ethernet and Wi-Fi interfaces.
pub fn scan_sysfs_interfaces(sys_net_dir: &Path) -> (Vec<EthernetInterface>, Vec<String>) {
    let mut eths = Vec::new();
    let mut wifis = Vec::new();
    let Ok(entries) = fs::read_dir(sys_net_dir) else {
        return (eths, wifis);
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();

    for name in names {
        let dir = sys_net_dir.join(&name);
        if dir.join("wireless").exists() || dir.join("phy80211").exists() || name.starts_with("wl") {
            wifis.push(name);
            continue;
        }
        if is_physical_ethernet_iface(sys_net_dir, &name) {
            let carrier = read_trimmed(&dir.join("carrier")) == "1"
                || read_trimmed(&dir.join("operstate")).eq_ignore_ascii_case("up");
            let speed_mbps = read_trimmed(&dir.join("speed"))
                .parse::<i32>()
                .ok()
                .filter(|&v| v > 0)
                .map(|v| v as u32);
            eths.push(EthernetInterface {
                name,
                carrier,
                speed_mbps,
                ipv6: None,
                ipv4: None,
            });
        }
    }
    (eths, wifis)
}

/// Queries live `(ipv6, ipv4)` addresses assigned to `iface` via `ip -o addr show dev <iface>`.
pub fn query_interface_ips(iface: &str) -> (Option<String>, Option<String>) {
    let Some(raw) = run_stdout("ip", &["-o", "addr", "show", "dev", iface]) else {
        return (None, None);
    };
    parse_ip_addr_output(&raw)
}

/// Parses `ip -o addr show` output, preferring global IPv6 over link-local IPv6.
pub fn parse_ip_addr_output(raw: &str) -> (Option<String>, Option<String>) {
    let mut global_v6: Option<String> = None;
    let mut link_v6: Option<String> = None;
    let mut ipv4: Option<String> = None;

    for line in raw.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 4 {
            continue;
        }
        let addr = parts[3].split('/').next().unwrap_or(parts[3]);
        match parts[2] {
            "inet6" => {
                if addr.starts_with("fe80:") {
                    link_v6.get_or_insert_with(|| addr.to_string());
                } else {
                    global_v6.get_or_insert_with(|| addr.to_string());
                }
            }
            "inet" => {
                ipv4.get_or_insert_with(|| addr.to_string());
            }
            _ => {}
        }
    }
    (global_v6.or(link_v6), ipv4)
}

/// Splits an `nmcli -t` terse output line, honoring `\:` and `\\` escapes.
pub fn split_nmcli_terse_line(line: &str) -> Vec<String> {
    if !line.contains('\\') {
        return line.split(':').map(str::to_string).collect();
    }
    let mut fields = Vec::with_capacity(4);
    let mut cur = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if matches!(chars.peek(), Some(':' | '\\')) {
                cur.push(chars.next().unwrap());
            } else {
                cur.push(ch);
            }
        } else if ch == ':' {
            fields.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    fields.push(cur);
    fields
}

/// Parses `nmcli -t -f IN-USE,SSID,SECURITY,SIGNAL dev wifi list` output, deduplicating by SSID
/// (keeping active or strongest signal) and annotating remembered / one-time profiles.
pub fn parse_nmcli_wifi_scan(
    raw: &str,
    remembered: &HashSet<String>,
    onetime_ssid: Option<&str>,
) -> Vec<WifiNetwork> {
    let mut by_ssid: Vec<WifiNetwork> = Vec::new();
    let mut ssid_idx: HashMap<String, usize> = HashMap::new();
    for line in raw.lines() {
        let cols = split_nmcli_terse_line(line);
        if cols.len() < 4 {
            continue;
        }
        let active = cols[0].trim() == "*";
        let ssid = cols[1].trim().to_string();
        if ssid.is_empty() {
            continue;
        }
        let sec_raw = cols[2].trim();
        let security = if sec_raw.is_empty() || sec_raw == "--" {
            "Open".to_string()
        } else {
            sec_raw.to_string()
        };
        let signal = cols[3].trim().parse::<u8>().unwrap_or(0).min(100);
        let is_one_time = active && onetime_ssid.is_some_and(|s| s == ssid);
        let is_rem = !is_one_time && remembered.contains(&ssid);

        if let Some(&idx) = ssid_idx.get(&ssid) {
            let existing = &mut by_ssid[idx];
            if active || (!existing.active && signal > existing.signal) {
                existing.active = active;
                existing.signal = signal;
                existing.security = security;
                existing.remembered = is_rem;
                existing.one_time = is_one_time;
            }
        } else {
            ssid_idx.insert(ssid.clone(), by_ssid.len());
            by_ssid.push(WifiNetwork {
                ssid,
                security,
                signal,
                active,
                remembered: is_rem,
                one_time: is_one_time,
            });
        }
    }

    by_ssid.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| b.remembered.cmp(&a.remembered))
            .then_with(|| b.signal.cmp(&a.signal))
            .then_with(|| a.ssid.cmp(&b.ssid))
    });
    by_ssid
}

/// Checks whether Wi-Fi radio is currently enabled via `nmcli` or `/sys/class/rfkill`.
pub fn query_wifi_radio_enabled() -> bool {
    if let Some(out) = run_stdout("nmcli", &["radio", "wifi"]) {
        match out.trim().to_ascii_lowercase().as_str() {
            "enabled" => return true,
            "disabled" => return false,
            _ => {}
        }
    }

    if let Ok(entries) = fs::read_dir("/sys/class/rfkill") {
        let mut saw_wlan = false;
        let mut any_unblocked = false;
        for ent in entries.flatten() {
            let p = ent.path();
            if read_trimmed(&p.join("type")).eq_ignore_ascii_case("wlan") {
                saw_wlan = true;
                if read_trimmed(&p.join("soft")) != "1" && read_trimmed(&p.join("hard")) != "1" {
                    any_unblocked = true;
                }
            }
        }
        if saw_wlan {
            return any_unblocked;
        }
    }
    false
}

/// Direct sysfs rfkill soft-block fallback for wlan adapters.
pub fn set_rfkill_wlan_soft(blocked: bool) {
    let val = if blocked { "1\n" } else { "0\n" };
    if let Ok(entries) = fs::read_dir("/sys/class/rfkill") {
        for ent in entries.flatten() {
            let p = ent.path();
            if read_trimmed(&p.join("type")).eq_ignore_ascii_case("wlan") {
                let _ = fs::write(p.join("soft"), val);
            }
        }
    }
}

/// Returns `true` when any wireless (`wlan`) rfkill switch is hardware-blocked
/// (e.g. a physical side wireless switch or BIOS/Fn+F2/PrtScr kill switch on laptops).
pub fn is_wifi_hard_blocked() -> bool {
    if let Ok(entries) = fs::read_dir("/sys/class/rfkill") {
        for ent in entries.flatten() {
            let p = ent.path();
            if read_trimmed(&p.join("type")).eq_ignore_ascii_case("wlan")
                && read_trimmed(&p.join("hard")) == "1"
            {
                return true;
            }
        }
    }
    false
}

/// Checks whether the `nftables` strict inbound-drop `inet filter` ruleset is active.
pub fn is_firewall_active() -> bool {
    if let Some(txt) = run_stdout("nft", &["list", "table", "inet", "filter"]) {
        if txt.contains("policy drop") {
            return true;
        }
    }
    // Check configured policy file if running unprivileged
    fs::read_to_string("/etc/nftables.conf")
        .is_ok_and(|conf| conf.contains("policy drop") && conf.contains("table inet filter"))
}

/// Checks whether NetworkManager zero-telemetry policy is configured.
pub fn is_zero_telemetry_configured() -> bool {
    [
        "/etc/NetworkManager/conf.d/10-besos-offline-policy.conf",
        "/etc/NetworkManager/NetworkManager.conf",
    ]
    .iter()
    .any(|p| fs::read_to_string(p).is_ok_and(|txt| txt.contains("enabled=false")))
}

/// Checks whether IPv6 is enabled & preferred by default.
pub fn is_ipv6_default_enabled() -> bool {
    let sysctl_disabled = read_trimmed(Path::new("/proc/sys/net/ipv6/conf/all/disable_ipv6"));
    if sysctl_disabled == "1" {
        return false;
    }
    if fs::read_to_string("/etc/NetworkManager/conf.d/10-besos-offline-policy.conf")
        .is_ok_and(|txt| txt.contains("ipv6.method=auto"))
    {
        return true;
    }
    sysctl_disabled == "0" || sysctl_disabled.is_empty()
}

/// Loads `/etc/nftables.conf` via `nft -f` (safe no-op if unprivileged).
pub fn ensure_firewall_loaded() -> bool {
    Path::new("/etc/nftables.conf").exists() && run_quiet("nft", &["-f", "/etc/nftables.conf"])
}
