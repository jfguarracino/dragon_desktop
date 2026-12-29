//! NetworkManager lifecycle, Wi-Fi radio hardware control, ephemeral profile pruning, and policy enforcement.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicU64;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::config::{
    save_config, NetworkConfig, CONNECTING_GUARD_FILE, CONNECTING_GUARD_MAX_AGE_SECS,
    ONETIME_PREFIX, ONETIME_TRACK_FILE,
};
use super::probe::{
    ensure_firewall_loaded, is_wifi_hard_blocked, query_wifi_radio_enabled, run_quiet, run_stdout,
    scan_sysfs_interfaces, set_rfkill_wlan_soft, split_nmcli_terse_line,
};

pub static BACKEND_CONNECT_GEN: AtomicU64 = AtomicU64::new(0);

/// RAII guard file written while a Wi-Fi connection attempt is in progress so the background
/// policy daemon never deletes an ephemeral `besos-onetime-*` profile mid-handshake.
/// Token-checked on drop so an aborted older attempt never removes a newer attempt's guard.
pub struct ConnectingGuard {
    path: PathBuf,
    token: String,
}

impl ConnectingGuard {
    pub fn acquire(conn_name: &str, gen: u64) -> Self {
        let path = PathBuf::from(CONNECTING_GUARD_FILE);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let token = format!("{}:{}", std::process::id(), gen);
        let _ = fs::write(&path, format!("{}\n{}\n{}\n", now, token, conn_name));
        Self { path, token }
    }
}

impl Drop for ConnectingGuard {
    fn drop(&mut self) {
        if let Ok(raw) = fs::read_to_string(&self.path) {
            if raw.lines().nth(1).map(str::trim) == Some(self.token.as_str()) {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

/// Returns `true` if a Wi-Fi connection handshake is currently active (ignoring stale guards > 60s).
pub fn is_connecting_guard_active(guard_path: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(guard_path) else {
        return false;
    };
    let Some(ts) = raw.lines().next().and_then(|l| l.trim().parse::<u64>().ok()) else {
        return false;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    now.saturating_sub(ts) < CONNECTING_GUARD_MAX_AGE_SECS
}

/// Queries saved (remembered) persistent Wi-Fi connection names (excluding ephemeral one-time profiles).
pub fn query_remembered_wifi_ssids() -> HashSet<String> {
    let mut set = HashSet::new();
    let Some(raw) = run_stdout("nmcli", &["-t", "-f", "NAME,TYPE", "connection", "show"]) else {
        return set;
    };
    for line in raw.lines() {
        let cols = split_nmcli_terse_line(line);
        if cols.len() >= 2 && cols[1].contains("wireless") {
            let name = cols[0].trim();
            if !name.is_empty() && !name.starts_with(ONETIME_PREFIX) {
                set.insert(name.to_string());
            }
        }
    }
    set
}

pub fn read_tracked_onetime_ssid() -> Option<String> {
    let s = fs::read_to_string(ONETIME_TRACK_FILE).ok()?;
    let trimmed = s.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Queries active or currently-activating NetworkManager Wi-Fi connection `(name, ssid)`.
pub fn query_active_wifi_connection() -> Option<(String, String)> {
    let raw = run_stdout(
        "nmcli",
        &["-t", "-f", "NAME,TYPE,STATE", "connection", "show", "--active"],
    )?;
    for line in raw.lines() {
        let cols = split_nmcli_terse_line(line);
        if cols.len() >= 2 && cols[1].contains("wireless") {
            let state = cols.get(2).map(|s| s.trim()).unwrap_or("");
            if state == "deactivating" {
                continue;
            }
            let name = cols[0].trim().to_string();
            let ssid = name
                .strip_prefix(ONETIME_PREFIX)
                .map(str::to_string)
                .unwrap_or_else(|| name.clone());
            return Some((name, ssid));
        }
    }
    None
}

fn is_nm_running() -> bool {
    run_stdout("nmcli", &["-t", "-f", "RUNNING", "general"])
        .is_some_and(|out| out.contains("running"))
}

/// Checks if `NetworkManager` is reachable over D-Bus; if running as root and it exited
/// unexpectedly, ensures `/etc/netplan` & `/run/netplan` exist and restarts it cleanly.
pub fn ensure_network_manager_running() -> bool {
    if is_nm_running() {
        return true;
    }

    // Self-heal system D-Bus + NetworkManager when privileged (e.g., live ISO root session)
    for dir in [
        "/run/dbus",
        "/var/lib/dbus",
        "/etc/netplan",
        "/run/netplan",
        "/run/NetworkManager/system-connections",
        "/etc/NetworkManager/system-connections",
    ] {
        let _ = fs::create_dir_all(dir);
    }
    if !Path::new("/run/dbus/system_bus_socket").exists() && Path::new("/usr/bin/dbus-daemon").exists()
    {
        let _ = fs::remove_file("/run/dbus/pid");
        run_quiet("/usr/bin/dbus-daemon", &["--system", "--fork"]);
        for _ in 0..10 {
            if Path::new("/run/dbus/system_bus_socket").exists() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    if Path::new("/usr/sbin/wpa_supplicant").exists() {
        run_quiet("/usr/sbin/wpa_supplicant", &["-u", "-s", "-B"]);
    }
    if Path::new("/usr/sbin/NetworkManager").exists() {
        run_quiet(
            "/usr/sbin/NetworkManager",
            &["--pid-file=/run/NetworkManager/NetworkManager.pid"],
        );
        for _ in 0..12 {
            thread::sleep(Duration::from_millis(200));
            if is_nm_running() {
                return true;
            }
        }
    }
    false
}

/// Deletes ephemeral `besos-onetime-*` NetworkManager profiles (if `only_inactive`, skips the
/// currently active/activating one-time connection AND skips whenever a connect handshake is in progress).
pub fn purge_ephemeral_onetime_profiles(only_inactive: bool) {
    if only_inactive && is_connecting_guard_active(Path::new(CONNECTING_GUARD_FILE)) {
        return;
    }
    let active_name = only_inactive
        .then(|| query_active_wifi_connection().map(|(name, _)| name))
        .flatten();

    let Some(raw) = run_stdout("nmcli", &["-t", "-f", "NAME", "connection", "show"]) else {
        return;
    };

    let mut still_active = false;
    for line in raw.lines() {
        let name = line.trim();
        if !name.starts_with(ONETIME_PREFIX) {
            continue;
        }
        if active_name.as_deref() == Some(name) {
            still_active = true;
            continue;
        }
        run_quiet("nmcli", &["connection", "delete", "id", name]);
    }

    if !still_active {
        let _ = fs::remove_file(ONETIME_TRACK_FILE);
    }
}

/// Shuts down all Wi-Fi radios and wireless interfaces cleanly (3-stage control).
pub fn shut_down_wifi_hardware() {
    purge_ephemeral_onetime_profiles(false);
    run_quiet("nmcli", &["radio", "wifi", "off"]);
    run_quiet("rfkill", &["block", "wifi"]);
    set_rfkill_wlan_soft(true);

    let (_, wifis) = scan_sysfs_interfaces(Path::new("/sys/class/net"));
    for wlan in wifis {
        run_quiet("ip", &["link", "set", &wlan, "down"]);
    }
}

/// Enables Wi-Fi hardware radio via `rfkill`, `ip link`, and `nmcli`, then waits briefly for
/// NetworkManager / `wpa_supplicant` to bring the wireless device out of `unavailable`.
pub fn enable_wifi_hardware() -> Result<(), String> {
    if is_wifi_hard_blocked() {
        return Err(
            "Wi-Fi is disabled by your laptop's physical wireless switch (check side switch or Fn+F2/PrtScr)."
                .to_string(),
        );
    }
    let _ = ensure_network_manager_running();
    run_quiet("rfkill", &["unblock", "wifi"]);
    set_rfkill_wlan_soft(false);

    let (_, wifis) = scan_sysfs_interfaces(Path::new("/sys/class/net"));
    for wlan in &wifis {
        run_quiet("ip", &["link", "set", wlan, "up"]);
    }

    if let Ok(out) = Command::new("nmcli")
        .args(["radio", "wifi", "on"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
    {
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if !err.is_empty() {
                return Err(err);
            }
        }
    }

    for wlan in &wifis {
        run_quiet("nmcli", &["device", "set", wlan, "managed", "yes"]);
    }

    // Wait up to ~2.5s for the wireless interface to transition from unavailable -> ready
    if let Some(wlan) = wifis.first() {
        for _ in 0..10 {
            let ready = run_stdout("nmcli", &["-t", "-f", "DEVICE,STATE", "device", "status"])
                .is_some_and(|raw| {
                    raw.lines().any(|line| {
                        let cols = split_nmcli_terse_line(line);
                        cols.len() >= 2
                            && cols[0].trim() == wlan.as_str()
                            && !cols[1].trim().eq_ignore_ascii_case("unavailable")
                            && !cols[1].trim().eq_ignore_ascii_case("unmanaged")
                    })
                });
            if ready {
                break;
            }
            thread::sleep(Duration::from_millis(250));
        }
    }
    Ok(())
}

fn enforce_ethernet_priority(cfg: &mut NetworkConfig) -> bool {
    let (eths, _) = scan_sysfs_interfaces(Path::new("/sys/class/net"));
    if eths.iter().any(|e| e.carrier) && cfg.eth_auto_disables_wifi {
        if query_wifi_radio_enabled() || cfg.wifi_enabled {
            shut_down_wifi_hardware();
            cfg.wifi_enabled = false;
            let _ = save_config(cfg);
        }
        return true;
    }
    false
}

/// Enforces BesOS's startup policy (`--apply`):
/// - If any Ethernet cable is plugged in, immediately shut down Wi-Fi.
/// - Otherwise enforce saved `wifi_enabled` state (OFF by default at boot).
///
/// Returns `true` if Wi-Fi was shut down due to Ethernet cable presence.
pub fn enforce_network_policy(cfg: &mut NetworkConfig) -> bool {
    if cfg.firewall_enabled {
        let _ = ensure_firewall_loaded();
    }
    purge_ephemeral_onetime_profiles(true);

    if enforce_ethernet_priority(cfg) {
        return true;
    }

    if !cfg.wifi_enabled && query_wifi_radio_enabled() {
        shut_down_wifi_hardware();
    } else if cfg.wifi_enabled && !query_wifi_radio_enabled() {
        let _ = enable_wifi_hardware();
    }
    false
}

/// Background daemon tick (`--daemon`): enforces Ethernet-disables-Wi-Fi priority and cleans up
/// inactive ephemeral one-time profiles without fighting manual Wi-Fi toggles.
pub fn enforce_daemon_tick(cfg: &mut NetworkConfig) -> bool {
    purge_ephemeral_onetime_profiles(true);
    enforce_ethernet_priority(cfg)
}
