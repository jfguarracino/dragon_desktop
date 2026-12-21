//! Configuration persistence, Kelvin/intensity math, and schedule evaluation for `bes-redshift`.

use std::fs;
use std::path::PathBuf;

use chrono::{Local, NaiveTime};
use serde::{Deserialize, Serialize};

/// Persistent configuration model serialized to TOML under `~/.config/besos/redshift.toml`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct RedshiftConfig {
    /// Master enablement toggle
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// Warmth intensity percentage `[0, 100]`
    #[serde(default = "default_intensity")]
    pub intensity: u32,
    /// Target color temperature in Kelvin `[2500, 6500]`
    #[serde(default = "default_temp")]
    pub temperature: u32,
    /// Activation mode: `"off"`, `"always"`, `"fixed"`, or `"system_time"`
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Custom schedule start time (`HH:MM`)
    #[serde(default = "default_start")]
    pub start_time: String,
    /// Custom schedule end time (`HH:MM`)
    #[serde(default = "default_end")]
    pub end_time: String,
}

fn default_enabled() -> bool {
    false
}
fn default_intensity() -> u32 {
    50
}
fn default_temp() -> u32 {
    4500
}
fn default_mode() -> String {
    "off".to_string()
}
fn default_start() -> String {
    "20:00".to_string()
}
fn default_end() -> String {
    "07:00".to_string()
}

impl Default for RedshiftConfig {
    /// Canonical default: filter disabled (`mode="off"`), 50% / 4500K warm preset on standby.
    fn default() -> Self {
        Self {
            enabled: false,
            intensity: 50,
            temperature: 4500,
            mode: "off".to_string(),
            start_time: "20:00".to_string(),
            end_time: "07:00".to_string(),
        }
    }
}

/// Converts warmth intensity percentage `[0, 100]` to Kelvin color temperature `[2500, 6500]`.
pub fn intensity_to_kelvin(intensity: u32) -> u32 {
    6500 - (intensity.min(100) * 40)
}

/// Converts Kelvin color temperature `[2500, 6500]` to warmth intensity percentage `[0, 100]`.
pub fn kelvin_to_intensity(kelvin: u32) -> u32 {
    (6500 - kelvin.clamp(2500, 6500)) / 40
}

/// Resolves path to `$BESOS_CONFIG_DIR/redshift.toml` or `~/.config/besos/redshift.toml`.
pub fn get_config_path() -> PathBuf {
    dragon_ui::system_status::besos_config_dir().join("redshift.toml")
}

/// Loads configuration from disk, recalculating temperature if intensity was customized.
pub fn load_config() -> RedshiftConfig {
    let path = get_config_path();
    if let Ok(content) = fs::read_to_string(&path) {
        #[derive(Deserialize)]
        struct Wrapper {
            redshift: Option<RedshiftConfig>,
            #[serde(flatten)]
            direct: Option<RedshiftConfig>,
        }
        if let Ok(w) = toml::from_str::<Wrapper>(&content) {
            if let Some(mut cfg) = w.redshift.or(w.direct) {
                if cfg.temperature == 0 || (cfg.temperature == 4500 && cfg.intensity != 50) {
                    cfg.temperature = intensity_to_kelvin(cfg.intensity);
                }
                return cfg;
            }
        }
    }
    RedshiftConfig::default()
}

/// Persists configuration to TOML and synchronizes engine profiles on disk.
pub fn save_config(cfg: &RedshiftConfig) -> anyhow::Result<()> {
    let path = get_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = intensity_to_kelvin(cfg.intensity);
    let content = format!(
        "# BesOS Redshift & Blue Light Filter Configuration\n\
         [redshift]\n\
         enabled = {}\n\
         intensity = {}\n\
         temperature = {}\n\
         mode = \"{}\"\n\
         start_time = \"{}\"\n\
         end_time = \"{}\"\n",
        cfg.enabled, cfg.intensity, temp, cfg.mode, cfg.start_time, cfg.end_time
    );
    fs::write(path, content)?;
    sync_engine_configs(cfg)?;
    println!(
        "✓ Redshift configuration saved: Enabled={}, Mode={}, Intensity={}% ({}K)",
        cfg.enabled, cfg.mode, cfg.intensity, temp
    );
    Ok(())
}

/// Synchronizes underlying gammastep (`~/.config/gammastep/config.ini`) and redshift
/// (`~/.config/redshift.conf`) configuration files for native compositor alignment.
pub fn sync_engine_configs(cfg: &RedshiftConfig) -> anyhow::Result<()> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let temp = intensity_to_kelvin(cfg.intensity);

    let gamma_dir = PathBuf::from(&home).join(".config").join("gammastep");
    let _ = fs::create_dir_all(&gamma_dir);
    let gamma_content = format!(
        "[general]\n\
         temp-day=6500\n\
         temp-night={}\n\
         fade=1\n\
         gamma=0.9\n\
         adjustment-method=wayland\n",
        temp
    );
    let _ = fs::write(gamma_dir.join("config.ini"), gamma_content);

    let red_dir = PathBuf::from(&home).join(".config");
    let red_content = format!(
        "[redshift]\n\
         temp-day=6500\n\
         temp-night={}\n\
         fade=1\n\
         adjustment-method=randr\n",
        temp
    );
    let _ = fs::write(red_dir.join("redshift.conf"), red_content);

    Ok(())
}

/// Checks whether `current` falls inside `[start, end]`, handling midnight rollover (`start > end`).
fn is_time_between(start_str: &str, end_str: &str, current: NaiveTime) -> bool {
    let start = NaiveTime::parse_from_str(start_str, "%H:%M")
        .unwrap_or_else(|_| NaiveTime::from_hms_opt(20, 0, 0).unwrap());
    let end = NaiveTime::parse_from_str(end_str, "%H:%M")
        .unwrap_or_else(|_| NaiveTime::from_hms_opt(7, 0, 0).unwrap());

    if start <= end {
        current >= start && current <= end
    } else {
        current >= start || current <= end
    }
}

/// Evaluates whether the warm color filter should currently be applied to the display.
pub fn should_filter_be_active(cfg: &RedshiftConfig) -> bool {
    if !cfg.enabled || cfg.mode == "off" {
        return false;
    }
    match cfg.mode.as_str() {
        "always" => true,
        "fixed" => is_time_between(&cfg.start_time, &cfg.end_time, Local::now().time()),
        "system_time" => is_time_between("19:30", "07:00", Local::now().time()),
        _ => false,
    }
}

/// Returns a human-readable descriptor for a warmth intensity percentage `[0..=100]`.
pub fn warmth_descriptor(intensity: u32) -> &'static str {
    if intensity == 0 {
        "Neutral Daylight"
    } else if intensity < 25 {
        "Subtle Warm Tint"
    } else if intensity < 60 {
        "Balanced Warm Amber"
    } else {
        "Deep Night Reddish"
    }
}
