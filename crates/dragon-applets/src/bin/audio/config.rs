//! Persistent configuration and audio domain data models for `bes-audio`.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const VOLUME_SAFE_MAX: u32 = 100;
pub const VOLUME_OVERDRIVE_MAX: u32 = 150;
pub const DEFAULT_INIT_VOLUME: u32 = 75;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AudioConfig {
    #[serde(default = "default_vol")]
    pub output_volume: u32,
    #[serde(default)]
    pub output_muted: bool,
    #[serde(default = "default_vol")]
    pub input_volume: u32,
    #[serde(default)]
    pub input_muted: bool,
    #[serde(default)]
    pub allow_overdrive: bool,
    #[serde(default)]
    pub output_device: String,
    #[serde(default)]
    pub input_device: String,
}

fn default_vol() -> u32 {
    DEFAULT_INIT_VOLUME
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            output_volume: DEFAULT_INIT_VOLUME,
            output_muted: false,
            input_volume: DEFAULT_INIT_VOLUME,
            input_muted: false,
            allow_overdrive: false,
            output_device: String::new(),
            input_device: String::new(),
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
    get_config_dir().join("audio.toml")
}

pub fn load_config() -> AudioConfig {
    fs::read_to_string(get_config_path())
        .ok()
        .and_then(|s| toml::from_str::<AudioConfig>(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &AudioConfig) -> anyhow::Result<()> {
    let dir = get_config_dir();
    fs::create_dir_all(&dir)?;
    let out_dev = cfg.output_device.replace('"', "\\\"");
    let in_dev = cfg.input_device.replace('"', "\\\"");
    let body = format!(
        "# BesOS Sound Settings State\n\
         output_volume = {}\n\
         output_muted = {}\n\
         input_volume = {}\n\
         input_muted = {}\n\
         allow_overdrive = {}\n\
         output_device = \"{}\"\n\
         input_device = \"{}\"\n",
        cfg.output_volume.min(VOLUME_OVERDRIVE_MAX),
        cfg.output_muted,
        cfg.input_volume.min(VOLUME_SAFE_MAX),
        cfg.input_muted,
        cfg.allow_overdrive,
        out_dev,
        in_dev,
    );
    let target = get_config_path();
    let tmp = dir.join(".audio.toml.tmp");
    fs::write(&tmp, &body)?;
    fs::rename(&tmp, &target)?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioBackend {
    PipeWirePulse,
    WirePlumber,
    AlsaDirect,
    Unavailable,
}

impl AudioBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::PipeWirePulse => "PipeWire",
            Self::WirePlumber => "WirePlumber",
            Self::AlsaDirect => "ALSA Direct",
            Self::Unavailable => "No Audio Backend",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioConnectionKind {
    BuiltIn,
    Jack35mm,
    Usb,
    Hdmi,
    Bluetooth,
    Virtual,
}

impl AudioConnectionKind {
    pub fn badge(self) -> &'static str {
        match self {
            Self::BuiltIn => "Built-in",
            Self::Jack35mm => "Plugged-in • 3.5mm",
            Self::Usb => "Plugged-in • USB",
            Self::Hdmi => "Plugged-in • HDMI/DP",
            Self::Bluetooth => "Wireless • Bluetooth",
            Self::Virtual => "Virtual",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioPort {
    pub name: String,
    pub description: String,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub description: String,
    pub volume_pct: u32,
    pub muted: bool,
    pub is_default: bool,
    pub connection: AudioConnectionKind,
    pub ports: Vec<AudioPort>,
    pub active_port: Option<String>,
    pub alsa_card: Option<u32>,
}

impl AudioDevice {
    pub fn display_label(&self) -> String {
        let port_suffix = self
            .active_port
            .as_deref()
            .and_then(|ap| self.ports.iter().find(|p| p.name == ap))
            .map(|p| format!(" — {}", p.description))
            .unwrap_or_default();
        format!(
            "{}{} [{}]",
            self.description,
            port_suffix,
            self.connection.badge()
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardProfile {
    pub name: String,
    pub description: String,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioCard {
    pub index: u32,
    pub name: String,
    pub description: String,
    pub bus: String,
    pub driver: String,
    pub active_profile: String,
    pub profiles: Vec<CardProfile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverAudit {
    pub alsa_cards: Vec<String>,
    pub kernel_drivers: Vec<String>,
    pub has_pipewire: bool,
    pub has_wireplumber: bool,
    pub has_alsa_card_profiles: bool,
    pub has_alsa_ucm: bool,
    pub firmware_present: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSnapshot {
    pub backend: AudioBackend,
    pub outputs: Vec<AudioDevice>,
    pub inputs: Vec<AudioDevice>,
    pub cards: Vec<AudioCard>,
    pub default_output_volume: u32,
    pub default_output_muted: bool,
    pub default_input_volume: u32,
    pub default_input_muted: bool,
    pub allow_overdrive: bool,
    pub audit: DriverAudit,
}

impl AudioSnapshot {
    pub fn default_output(&self) -> Option<&AudioDevice> {
        self.outputs
            .iter()
            .find(|d| d.is_default)
            .or_else(|| self.outputs.first())
    }

    pub fn default_input(&self) -> Option<&AudioDevice> {
        self.inputs
            .iter()
            .find(|d| d.is_default)
            .or_else(|| self.inputs.first())
    }
}
