//! BesOS Redshift & Blue Light Filter Manager (`bes-redshift`).
//!
//! Regulates display color temperature linearly between 6500K (0% intensity, neutral daylight)
//! and 2500K (100% intensity, deep night warm) using `temperature_K = 6500 - intensity * 40`.
//! Supports `off` (canonical default), `always`, `fixed`, and offline `system_time` (19:30–07:00)
//! modes via BesOS Weston compositor IPC (`colortemp <K>`), with `gammastep`/`redshift` fallback.

#[path = "redshift/config.rs"]
mod config;
#[path = "redshift/engine.rs"]
mod engine;
#[cfg(test)]
#[path = "redshift/tests.rs"]
mod tests;
#[path = "redshift/ui.rs"]
mod ui;
#[path = "redshift/ui_callbacks.rs"]
mod ui_callbacks;

use dragon_ui::gtk_sys::is_gui_available;
use clap::Parser;

use config::{
    get_config_path, intensity_to_kelvin, kelvin_to_intensity, load_config, save_config,
    should_filter_be_active, RedshiftConfig,
};
use engine::{apply_hardware_filter, run_daemon_loop, sync_scheduler_daemon};
use ui::launch_gui;

#[derive(Parser, Debug)]
#[command(
    name = "bes-redshift",
    author = "BesOS Project",
    version = "0.1.0",
    about = "BesOS Redshift & Night Light display temperature manager"
)]
struct Cli {
    /// Show current redshift status and settings
    #[arg(short, long)]
    status: bool,

    /// Turn night light on (sets mode to always if previously off)
    #[arg(long)]
    on: bool,

    /// Turn night light off (canonical default state)
    #[arg(long)]
    off: bool,

    /// Set intensity percentage (0 = Bluer [6500K], 100 = Redder [2500K])
    #[arg(short, long)]
    intensity: Option<u32>,

    /// Set target color temperature in Kelvin directly (2500 - 6500)
    #[arg(short, long)]
    temperature: Option<u32>,

    /// Set mode: 'off', 'always', 'fixed', or 'system_time'
    #[arg(short, long)]
    mode: Option<String>,

    /// Set fixed schedule start time (24h format, e.g. 20:00)
    #[arg(long)]
    start_time: Option<String>,

    /// Set fixed schedule end time (24h format, e.g. 07:00)
    #[arg(long)]
    end_time: Option<String>,

    /// Apply current settings to active display immediately
    #[arg(short, long)]
    apply: bool,

    /// Run as background scheduler daemon
    #[arg(long)]
    daemon: bool,

    /// Force headless CLI mode even if display server is present
    #[arg(long)]
    cli: bool,
}

fn print_status(cfg: &RedshiftConfig) {
    println!("================================================================================");
    println!("                   BesOS Redshift & Blue Light Filter Status                    ");
    println!("================================================================================");
    println!(
        "  Enabled:           {}",
        if cfg.enabled && cfg.mode != "off" { "YES" } else { "NO (OFF)" }
    );
    println!(
        "  Intensity:         {}% ({}K)",
        cfg.intensity,
        intensity_to_kelvin(cfg.intensity)
    );
    println!("  Mode:              {}", cfg.mode.to_uppercase());
    if cfg.mode == "fixed" {
        println!("  Schedule:          {} - {}", cfg.start_time, cfg.end_time);
    }
    println!(
        "  Filter Active Now: {}",
        if should_filter_be_active(cfg) { "YES" } else { "NO" }
    );
    println!("  Config File:       {}", get_config_path().display());
    println!("================================================================================");
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let mut cfg = load_config();

    if cli.status {
        print_status(&cfg);
        return Ok(());
    }
    if cli.daemon {
        run_daemon_loop();
        return Ok(());
    }

    let mut modified = false;
    if cli.on {
        cfg.enabled = true;
        if cfg.mode == "off" {
            cfg.mode = "always".to_string();
        }
        modified = true;
    }
    if cli.off {
        cfg.enabled = false;
        cfg.mode = "off".to_string();
        modified = true;
    }
    if let Some(i) = cli.intensity {
        cfg.intensity = i.min(100);
        cfg.temperature = intensity_to_kelvin(cfg.intensity);
        modified = true;
    }
    if let Some(t) = cli.temperature {
        cfg.temperature = t.clamp(2500, 6500);
        cfg.intensity = kelvin_to_intensity(cfg.temperature);
        modified = true;
    }
    if let Some(m) = cli.mode {
        let m_lower = m.to_lowercase();
        if m_lower == "off" {
            cfg.enabled = false;
            cfg.mode = "off".to_string();
        } else {
            cfg.enabled = true;
            cfg.mode = m_lower;
        }
        modified = true;
    }
    if let Some(s) = cli.start_time {
        cfg.start_time = s;
        modified = true;
    }
    if let Some(e) = cli.end_time {
        cfg.end_time = e;
        modified = true;
    }

    if modified || cli.apply {
        save_config(&cfg)?;
        apply_hardware_filter(&cfg);
        sync_scheduler_daemon(&cfg);
        return Ok(());
    }

    if !cli.cli && is_gui_available() {
        launch_gui(cfg);
    } else {
        println!("BesOS Redshift (CLI Mode)");
        println!(
            "  Status:     {}",
            if cfg.enabled && cfg.mode != "off" { "ENABLED" } else { "DISABLED (OFF)" }
        );
        println!(
            "  Intensity:  {}% ({}K)",
            cfg.intensity,
            intensity_to_kelvin(cfg.intensity)
        );
        println!("  Mode:       {}", cfg.mode.to_uppercase());
        println!();
        println!("Usage: bes-redshift [--status | --on | --off | --intensity <N> | --mode off|always|fixed|system_time]");
    }

    Ok(())
}
