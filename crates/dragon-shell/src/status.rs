//! Live sysfs Network, Battery/AC Power, and Clock telemetry readers.

use dragon_common::config::{find_besos_config_file, parse_toml_kv};
use dragon_common::sys::{localtime_r, strftime, time, Tm};
use std::ffi::CStr;
use std::fs;
use std::path::Path;

pub const NET_OFFLINE: i32 = 0;
pub const NET_WIRED: i32 = 1;
pub const NET_WIFI: i32 = 2;

pub const PWR_AC_ONLY: i32 = 0;
pub const PWR_CHARGING: i32 = 1;
pub const PWR_DISCHARGING: i32 = 2;
pub const PWR_FULL: i32 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LiveStatus {
    pub net_kind: i32,
    pub net_signal: i32,
    pub wifi_radio_on: bool,
    pub pwr_state: i32,
    pub bat_pct: i32,
    pub bt_on: bool,
    pub bt_connected: bool,
    pub vol_pct: i32,
    pub vol_muted: bool,
}

impl LiveStatus {
    pub const fn default_offline() -> Self {
        Self {
            net_kind: NET_OFFLINE,
            net_signal: 0,
            wifi_radio_on: false,
            pwr_state: PWR_AC_ONLY,
            bat_pct: 100,
            bt_on: false,
            bt_connected: false,
            vol_pct: 75,
            vol_muted: false,
        }
    }

    pub fn format_volume_label(self) -> String {
        if self.vol_muted || self.vol_pct <= 0 {
            "Mute".to_string()
        } else {
            format!("{}%", self.vol_pct)
        }
    }

    /// Formats `(net_txt, pwr_txt, time_txt)` matching the taskbar & top-right dock pill.
    pub fn format_tray_strings(self) -> (String, String, String) {
        let net_txt = match self.net_kind {
            NET_WIFI => "Wi-Fi",
            NET_WIRED => "LAN",
            _ => "Offline",
        }
        .to_string();

        let pwr_txt = match self.pwr_state {
            PWR_AC_ONLY => "AC".to_string(),
            PWR_CHARGING => format!("{}%+", self.bat_pct),
            _ => format!("{}%", self.bat_pct),
        };

        let time_txt = format_local_time(b"%a %b %d, %I:%M %p\0");
        (net_txt, pwr_txt, time_txt)
    }

    pub fn format_short_hhmm() -> String {
        format_local_time(b"%H:%M\0")
    }
}

pub fn format_local_time(fmt_nul: &[u8]) -> String {
    unsafe {
        let now = time(std::ptr::null_mut());
        let mut tm_now = Tm::default();
        localtime_r(&now, &mut tm_now);
        let mut buf = [0u8; 64];
        let written = strftime(
            buf.as_mut_ptr() as *mut _,
            buf.len(),
            fmt_nul.as_ptr() as *const _,
            &tm_now,
        );
        if written == 0 {
            return String::new();
        }
        CStr::from_ptr(buf.as_ptr() as *const _)
            .to_string_lossy()
            .into_owned()
    }
}

fn read_trimmed(path: &Path) -> String {
    fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Reads Bluetooth radio state (`bt_on`) and active device connection state (`bt_connected`)
/// from kernel rfkill/bluetooth sysfs with fallback to BesOS `bluetooth.toml`.
pub fn read_bluetooth_status_from(
    sys_rfkill: &Path,
    sys_bt: &Path,
    config_bt: Option<&Path>,
) -> (bool, bool) {
    let mut saw_rfkill_bt = false;
    let mut rfkill_unblocked = false;
    if let Ok(entries) = fs::read_dir(sys_rfkill) {
        for ent in entries.flatten() {
            let dir = ent.path();
            if read_trimmed(&dir.join("type")).eq_ignore_ascii_case("bluetooth") {
                saw_rfkill_bt = true;
                let soft = read_trimmed(&dir.join("soft"));
                let hard = read_trimmed(&dir.join("hard"));
                if soft == "0" && hard == "0" {
                    rfkill_unblocked = true;
                }
            }
        }
    }

    let mut cfg_enabled = false;
    let mut cfg_connected = false;
    if let Some(cfg_path) = config_bt {
        if let Ok(content) = fs::read_to_string(cfg_path) {
            for (k, v) in parse_toml_kv(&content) {
                if k == "enabled" && (v.eq_ignore_ascii_case("true") || v == "1") {
                    cfg_enabled = true;
                } else if k == "connected_devices" {
                    if let Ok(n) = v.parse::<u32>() {
                        if n > 0 {
                            cfg_connected = true;
                        }
                    }
                }
            }
        }
    }

    let bt_on = if saw_rfkill_bt {
        rfkill_unblocked
    } else {
        cfg_enabled
    };

    if !bt_on {
        return (false, false);
    }

    // Kernel creates `/sys/class/bluetooth/hciX/hciX:<handle>` entries while any ACL/LE link is up
    let mut sysfs_connected = false;
    if let Ok(hcis) = fs::read_dir(sys_bt) {
        for hci in hcis.flatten() {
            let hci_name = hci.file_name().to_string_lossy().into_owned();
            if !hci_name.starts_with("hci") || hci_name.contains(':') {
                continue;
            }
            let prefix = format!("{}:", hci_name);
            if let Ok(children) = fs::read_dir(hci.path()) {
                for child in children.flatten() {
                    if child.file_name().to_string_lossy().starts_with(&prefix) {
                        sysfs_connected = true;
                        break;
                    }
                }
            }
            if sysfs_connected {
                break;
            }
        }
    }

    (true, sysfs_connected || cfg_connected)
}

/// Reads Wi-Fi radio state (`wifi_radio_on`) from kernel `/sys/class/rfkill` (`type == wlan`)
/// with fallback to `network.toml` (`wifi_enabled`), using zero subprocesses.
pub fn read_wifi_radio_enabled_from(sys_rfkill: &Path, config_net: Option<&Path>) -> bool {
    let mut saw_wlan = false;
    let mut any_unblocked = false;
    if let Ok(entries) = fs::read_dir(sys_rfkill) {
        for ent in entries.flatten() {
            let dir = ent.path();
            if read_trimmed(&dir.join("type")).eq_ignore_ascii_case("wlan") {
                saw_wlan = true;
                let soft = read_trimmed(&dir.join("soft"));
                let hard = read_trimmed(&dir.join("hard"));
                if soft != "1" && hard != "1" {
                    any_unblocked = true;
                }
            }
        }
    }
    if saw_wlan {
        return any_unblocked;
    }
    if let Some(cfg_path) = config_net {
        if let Ok(content) = fs::read_to_string(cfg_path) {
            for (k, v) in parse_toml_kv(&content) {
                if k == "wifi_enabled" {
                    return v.eq_ignore_ascii_case("true") || v == "1";
                }
            }
        }
    }
    false
}

/// Reads live output volume percentage and mute state from BesOS `audio.toml`
/// without spawning subprocesses inside the compositor.
pub fn read_audio_status_from(config_audio: Option<&Path>) -> (i32, bool) {
    let mut vol_pct = 75i32;
    let mut muted = false;
    if let Some(cfg_path) = config_audio {
        if let Ok(content) = fs::read_to_string(cfg_path) {
            for (k, v) in parse_toml_kv(&content) {
                if k == "output_volume" {
                    if let Ok(p) = v.parse::<i32>() {
                        vol_pct = p.clamp(0, 150);
                    }
                } else if k == "output_muted" {
                    muted = v.eq_ignore_ascii_case("true") || v == "1";
                }
            }
        }
    }
    (vol_pct, muted)
}

pub fn read_live_status_from(sys_net: &Path, proc_wireless: &Path, sys_power: &Path) -> LiveStatus {
    read_live_status_full(
        sys_net,
        proc_wireless,
        sys_power,
        Path::new("/nonexistent/rfkill"),
        Path::new("/nonexistent/bluetooth"),
        None,
        None,
    )
}

pub fn read_live_status_full(
    sys_net: &Path,
    proc_wireless: &Path,
    sys_power: &Path,
    sys_rfkill: &Path,
    sys_bt: &Path,
    config_bt: Option<&Path>,
    config_audio: Option<&Path>,
) -> LiveStatus {
    let mut st = LiveStatus::default_offline();

    if let Ok(entries) = fs::read_dir(sys_net) {
        let mut has_wired = false;
        let mut has_wifi = false;
        let mut wifi_sig = 80;
        let wireless_proc = fs::read_to_string(proc_wireless).unwrap_or_default();
        for ent in entries.flatten() {
            let name = ent.file_name().to_string_lossy().into_owned();
            if name.starts_with('.')
                || name == "lo"
                || name.starts_with("docker")
                || name.starts_with("virbr")
                || name.starts_with("veth")
                || name.starts_with("br-")
                || name.starts_with("tun")
                || name.starts_with("tap")
                || name.starts_with("wg")
            {
                continue;
            }
            let dir = ent.path();
            let op = read_trimmed(&dir.join("operstate"));
            let car = read_trimmed(&dir.join("carrier"));
            if op.eq_ignore_ascii_case("up") || car == "1" {
                if dir.join("wireless").exists() || name.starts_with("wl") {
                    has_wifi = true;
                    for line in wireless_proc.lines() {
                        if line.contains(&name) {
                            if let Some((_, rhs)) = line.split_once(':') {
                                let mut nums = rhs.split_whitespace();
                                let _status = nums.next();
                                if let Some(link_s) = nums.next() {
                                    if let Ok(link_q) =
                                        link_s.trim_end_matches('.').parse::<f64>()
                                    {
                                        if link_q > 0.0 {
                                            wifi_sig =
                                                ((link_q / 70.0) * 100.0 + 0.5) as i32;
                                            wifi_sig = wifi_sig.clamp(0, 100);
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    has_wired = true;
                }
            }
        }
        // Wired Ethernet takes priority (consistent with Ethernet auto-disabling Wi-Fi)
        if has_wired {
            st.net_kind = NET_WIRED;
        } else if has_wifi {
            st.net_kind = NET_WIFI;
            st.net_signal = wifi_sig;
        }
    }

    if let Ok(entries) = fs::read_dir(sys_power) {
        let mut found_bat = false;
        let mut ac_on = false;
        for ent in entries.flatten() {
            let name = ent.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let dir = ent.path();
            let tp = read_trimmed(&dir.join("type"));
            if tp.eq_ignore_ascii_case("Mains") || tp.eq_ignore_ascii_case("USB") {
                if read_trimmed(&dir.join("online")) == "1" {
                    ac_on = true;
                }
            } else if tp.eq_ignore_ascii_case("Battery") && !found_bat {
                found_bat = true;
                let cap_s = read_trimmed(&dir.join("capacity"));
                let cap = cap_s.parse::<i32>().unwrap_or(100).clamp(0, 100);
                st.bat_pct = cap;

                let status_s = read_trimmed(&dir.join("status"));
                st.pwr_state = if status_s.eq_ignore_ascii_case("Charging") {
                    PWR_CHARGING
                } else if status_s.eq_ignore_ascii_case("Full") {
                    PWR_FULL
                } else {
                    PWR_DISCHARGING
                };
            }
        }
        if found_bat && st.pwr_state == PWR_DISCHARGING && ac_on && st.bat_pct >= 99 {
            st.pwr_state = PWR_FULL;
        }
    }

    let (bt_on, bt_connected) = read_bluetooth_status_from(sys_rfkill, sys_bt, config_bt);
    st.bt_on = bt_on;
    st.bt_connected = bt_connected;

    let net_cfg = find_besos_config_file("network.toml").map(|(p, _)| p);
    st.wifi_radio_on = st.net_kind == NET_WIFI
        || (st.net_kind != NET_WIRED
            && read_wifi_radio_enabled_from(sys_rfkill, net_cfg.as_deref()));

    let (vol_pct, vol_muted) = read_audio_status_from(config_audio);
    st.vol_pct = vol_pct;
    st.vol_muted = vol_muted;

    st
}

pub fn refresh_system_live_status() -> LiveStatus {
    let bt_cfg = find_besos_config_file("bluetooth.toml").map(|(p, _)| p);
    let audio_cfg = find_besos_config_file("audio.toml").map(|(p, _)| p);
    read_live_status_full(
        Path::new("/sys/class/net"),
        Path::new("/proc/net/wireless"),
        Path::new("/sys/class/power_supply"),
        Path::new("/sys/class/rfkill"),
        Path::new("/sys/class/bluetooth"),
        bt_cfg.as_deref(),
        audio_cfg.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_tray_strings() {
        let st = LiveStatus {
            net_kind: NET_WIFI,
            net_signal: 85,
            wifi_radio_on: true,
            pwr_state: PWR_CHARGING,
            bat_pct: 64,
            bt_on: true,
            bt_connected: false,
            vol_pct: 80,
            vol_muted: false,
        };
        let (net, pwr, tm) = st.format_tray_strings();
        assert_eq!(net, "Wi-Fi");
        assert_eq!(pwr, "64%+");
        assert!(!tm.is_empty());
        assert_eq!(st.format_volume_label(), "80%");

        let mut muted = st;
        muted.vol_muted = true;
        assert_eq!(muted.format_volume_label(), "Mute");
    }

    #[test]
    fn test_read_audio_status_from_config() {
        let root = std::env::temp_dir().join(format!("bes-audio-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let cfg = root.join("audio.toml");
        fs::write(&cfg, "output_volume = 45\noutput_muted = true\n").unwrap();
        assert_eq!(read_audio_status_from(Some(&cfg)), (45, true));
        fs::write(&cfg, "output_volume = 120\noutput_muted = false\n").unwrap();
        assert_eq!(read_audio_status_from(Some(&cfg)), (120, false));
        assert_eq!(read_audio_status_from(None), (75, false));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_read_live_status_from_temp_sysfs() {
        let root = std::env::temp_dir().join(format!("bes-sysfs-{}", std::process::id()));
        let net_eth = root.join("net/eth0");
        let bat = root.join("power/BAT0");
        fs::create_dir_all(&net_eth).unwrap();
        fs::create_dir_all(&bat).unwrap();
        fs::write(net_eth.join("operstate"), "up\n").unwrap();
        fs::write(net_eth.join("carrier"), "1\n").unwrap();
        fs::write(bat.join("type"), "Battery\n").unwrap();
        fs::write(bat.join("capacity"), "77\n").unwrap();
        fs::write(bat.join("status"), "Discharging\n").unwrap();

        let st = read_live_status_from(&root.join("net"), &root.join("none"), &root.join("power"));
        assert_eq!(st.net_kind, NET_WIRED);
        assert_eq!(st.pwr_state, PWR_DISCHARGING);
        assert_eq!(st.bat_pct, 77);
        assert!(!st.bt_on);
        assert!(!st.bt_connected);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_read_bluetooth_status_rfkill_and_acl_link() {
        let root = std::env::temp_dir().join(format!("bes-bt-sysfs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let rf = root.join("rfkill/rfkill0");
        let hci = root.join("bt/hci0");
        fs::create_dir_all(&rf).unwrap();
        fs::create_dir_all(&hci).unwrap();
        fs::write(rf.join("type"), "bluetooth\n").unwrap();
        fs::write(rf.join("soft"), "1\n").unwrap();
        fs::write(rf.join("hard"), "0\n").unwrap();

        // Off by default when soft-blocked
        assert_eq!(
            read_bluetooth_status_from(&root.join("rfkill"), &root.join("bt"), None),
            (false, false)
        );

        // Unblocked -> ON, not yet connected
        fs::write(rf.join("soft"), "0\n").unwrap();
        assert_eq!(
            read_bluetooth_status_from(&root.join("rfkill"), &root.join("bt"), None),
            (true, false)
        );

        // Active ACL link directory -> ON & connected
        fs::create_dir_all(hci.join("hci0:11")).unwrap();
        assert_eq!(
            read_bluetooth_status_from(&root.join("rfkill"), &root.join("bt"), None),
            (true, true)
        );

        // Config fallback when no rfkill exists
        let cfg = root.join("bluetooth.toml");
        fs::write(&cfg, "enabled = true\nconnected_devices = 1\n").unwrap();
        assert_eq!(
            read_bluetooth_status_from(&root.join("no_rfkill"), &root.join("no_bt"), Some(&cfg)),
            (true, true)
        );
        fs::write(&cfg, "enabled = false\nconnected_devices = 0\n").unwrap();
        assert_eq!(
            read_bluetooth_status_from(&root.join("no_rfkill"), &root.join("no_bt"), Some(&cfg)),
            (false, false)
        );

        let _ = fs::remove_dir_all(&root);
    }
}
