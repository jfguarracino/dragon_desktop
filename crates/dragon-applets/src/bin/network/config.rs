//! Persistent configuration and hardware data models for `bes-network`.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const ONETIME_PREFIX: &str = "besos-onetime-";
pub const ONETIME_TRACK_FILE: &str = "/run/besos-onetime-wifi";
pub const CONNECTING_GUARD_FILE: &str = "/run/besos-wifi-connecting";
pub const CONNECTING_GUARD_MAX_AGE_SECS: u64 = 60;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct NetworkConfig {
    /// Master Wi-Fi toggle (canonical default: false / OFF).
    #[serde(default)]
    pub wifi_enabled: bool,
    /// Automatically shut down Wi-Fi whenever an Ethernet cable is plugged in.
    #[serde(default = "default_true")]
    pub eth_auto_disables_wifi: bool,
    /// Prefer IPv6 wherever available (SLAAC/DHCPv6 + RFC 4941 privacy).
    #[serde(default = "default_true")]
    pub prefer_ipv6: bool,
    /// Enforce strict inbound-drop nftables firewall.
    #[serde(default = "default_true")]
    pub firewall_enabled: bool,
    /// Disable connectivity telemetry & randomize Wi-Fi probe MACs.
    #[serde(default = "default_true")]
    pub zero_telemetry: bool,
}

fn default_true() -> bool {
    true
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            wifi_enabled: false,
            eth_auto_disables_wifi: true,
            prefer_ipv6: true,
            firewall_enabled: true,
            zero_telemetry: true,
        }
    }
}

pub fn get_config_dir() -> PathBuf {
    if let Ok(path) = std::env::var("BESOS_CONFIG_DIR") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join(".config").join("besos");
        }
    }
    PathBuf::from("/tmp").join("besos")
}

pub fn get_config_path() -> PathBuf {
    get_config_dir().join("network.toml")
}

pub fn load_config() -> NetworkConfig {
    fs::read_to_string(get_config_path())
        .ok()
        .and_then(|s| toml::from_str::<NetworkConfig>(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &NetworkConfig) -> anyhow::Result<()> {
    fs::create_dir_all(get_config_dir())?;
    let body = format!(
        "# BesOS Network Settings Configuration\n\
         wifi_enabled = {}\n\
         eth_auto_disables_wifi = {}\n\
         prefer_ipv6 = {}\n\
         firewall_enabled = {}\n\
         zero_telemetry = {}\n",
        cfg.wifi_enabled,
        cfg.eth_auto_disables_wifi,
        cfg.prefer_ipv6,
        cfg.firewall_enabled,
        cfg.zero_telemetry,
    );
    fs::write(get_config_path(), body)?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EthernetInterface {
    pub name: String,
    pub carrier: bool,
    pub speed_mbps: Option<u32>,
    pub ipv6: Option<String>,
    pub ipv4: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub security: String,
    pub signal: u8,
    pub active: bool,
    pub remembered: bool,
    pub one_time: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkSnapshot {
    pub ethernet_ifaces: Vec<EthernetInterface>,
    pub ethernet_plugged_in: bool,
    pub wifi_hardware_present: bool,
    pub wifi_iface: Option<String>,
    pub wifi_radio_on: bool,
    pub active_wifi_ssid: Option<String>,
    pub active_wifi_one_time: bool,
    pub wifi_ipv6: Option<String>,
    pub wifi_ipv4: Option<String>,
    pub ipv6_preferred: bool,
    pub firewall_active: bool,
    pub zero_telemetry_active: bool,
    pub networks: Vec<WifiNetwork>,
    pub remembered_ssids: Vec<String>,
}
