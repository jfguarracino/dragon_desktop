//! Persistent configuration, tray synchronization, and Bluetooth domain data models.

use std::fs;
use std::path::PathBuf;

use dragon_ui::system_status::signal_processes_matching;
use dragon_common::sys::SIGUSR1;
use serde::{Deserialize, Serialize};

pub const SCAN_DURATION_SECS: u64 = 30;
pub const MAX_UNNAMED_BLE_DEVICES: usize = 5;

/// Persistent configuration serialized to TOML under `~/.config/besos/bluetooth.toml`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BluetoothConfig {
    pub enabled: bool,
    #[serde(default = "default_enforce")]
    pub enforce_default_on_boot: bool,
    #[serde(default)]
    pub connected_devices: u32,
    #[serde(default)]
    pub last_updated: Option<String>,
}

fn default_enforce() -> bool {
    true
}

impl Default for BluetoothConfig {
    /// Canonical BesOS default: radio permanently disabled for privacy protection.
    fn default() -> Self {
        Self {
            enabled: false,
            enforce_default_on_boot: true,
            connected_devices: 0,
            last_updated: None,
        }
    }
}

/// Resolves the BesOS config directory, honoring `BESOS_CONFIG_DIR` for isolated tests.
pub fn get_config_dir() -> PathBuf {
    if let Ok(path) = std::env::var("BESOS_CONFIG_DIR") {
        PathBuf::from(path)
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".config").join("besos")
    } else {
        PathBuf::from("/tmp").join("besos")
    }
}

pub fn get_config_path() -> PathBuf {
    get_config_dir().join("bluetooth.toml")
}

pub fn load_config() -> BluetoothConfig {
    let path = get_config_path();
    if path.exists() {
        if let Ok(contents) = fs::read_to_string(&path) {
            if let Ok(config) = toml::from_str::<BluetoothConfig>(&contents) {
                return config;
            }
        }
    }
    BluetoothConfig::default()
}

/// Persists configuration to TOML atomically, creating parent directories as needed.
pub fn save_config(config: &BluetoothConfig) -> anyhow::Result<()> {
    let dir = get_config_dir();
    fs::create_dir_all(&dir)?;
    let toml_str = toml::to_string_pretty(config)?;
    let path = get_config_path();
    let tmp = dir.join(format!(".bluetooth.toml.{}.tmp", std::process::id()));
    fs::write(&tmp, &toml_str)?;
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&tmp);
        fs::write(&path, toml_str)?;
    }
    Ok(())
}

/// Signals `weston-desktop-shell` (`SIGUSR1`) so the tray icon updates immediately.
pub fn notify_desktop_shell() {
    let _ = signal_processes_matching("weston-desktop-shell", SIGUSR1);
}

pub fn sync_tray_state(enabled: bool, connected_devices: u32) {
    let mut cfg = load_config();
    cfg.enabled = enabled;
    cfg.connected_devices = if enabled { connected_devices } else { 0 };
    cfg.last_updated = Some(chrono::Utc::now().to_rfc3339());
    let _ = save_config(&cfg);
    notify_desktop_shell();
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BluetoothAdapter {
    pub name: String,
    pub address: Option<String>,
    pub adapter_type: String,
    pub bus: String,
    pub soft_blocked: bool,
    pub hard_blocked: bool,
    pub powered: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BluetoothFirmwareInfo {
    pub detected: bool,
    pub vendors: Vec<String>,
    pub firmware_files_count: usize,
    pub loaded_driver_modules: Vec<String>,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BluetoothState {
    pub hardware_present: bool,
    pub adapters: Vec<BluetoothAdapter>,
    pub firmware_info: BluetoothFirmwareInfo,
    pub enabled: bool,
    pub default_is_disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BluetoothDevice {
    pub mac: String,
    pub name: String,
    pub device_type: String,
    pub icon_kind: String,
    pub paired: bool,
    pub trusted: bool,
    pub connected: bool,
    pub rssi: Option<i32>,
    pub battery_pct: Option<u8>,
    pub is_audio: bool,
}

impl BluetoothDevice {
    pub fn status_badge(&self) -> String {
        if self.connected {
            if let Some(bat) = self.battery_pct {
                format!("[Connected · {}%]", bat)
            } else {
                "[Connected]".to_string()
            }
        } else if self.paired {
            "[Paired · Ready to Connect]".to_string()
        } else {
            "[Ready to Connect]".to_string()
        }
    }

    pub fn signal_label(&self) -> Option<&'static str> {
        self.rssi.map(|r| {
            if r >= -55 {
                "Strong"
            } else if r >= -70 {
                "Good"
            } else if r >= -85 {
                "Fair"
            } else {
                "Weak"
            }
        })
    }
}
