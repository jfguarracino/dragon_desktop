//! Display color temperature application (Weston IPC + gammastep/redshift fallback) and daemon.

use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use dragon_ui::system_status::signal_processes_matching;
use dragon_common::color_temp::KELVIN_NEUTRAL;
use dragon_common::window_layout::send_wm_command;

use crate::config::{intensity_to_kelvin, load_config, should_filter_be_active, RedshiftConfig};

fn run_silent(bin: &str, args: &[&str]) -> bool {
    Command::new(bin)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Applies an exact display color temperature in Kelvin (`2500..=6500`) immediately.
///
/// Primary path: BesOS Weston compositor IPC (`colortemp <K>` / `colortemp off`), which
/// drives hardware DRM CRTC gamma LUTs on supported GPUs and falls back to GLES or Pixman
/// scanout RGB filtering on virtual/2D displays. Falls back to `gammastep`/`redshift` outside
/// the BesOS compositor.
pub fn apply_color_temperature_kelvin(kelvin: u32) -> bool {
    let clamped = kelvin.clamp(2500, KELVIN_NEUTRAL);
    let ipc_cmd = if clamped >= KELVIN_NEUTRAL {
        "colortemp off".to_string()
    } else {
        format!("colortemp {}", clamped)
    };

    if send_wm_command(&ipc_cmd).is_ok() {
        return true;
    }

    if clamped >= KELVIN_NEUTRAL {
        let _ = signal_processes_matching("gammastep", 15);
        let _ = run_silent("gammastep", &["-x"]);
        let _ = run_silent("redshift", &["-x"]);
        return false;
    }

    let k_str = clamped.to_string();
    run_silent("gammastep", &["-O", &k_str, "-P"]) || run_silent("redshift", &["-O", &k_str, "-P"])
}

/// Ensures a background `bes-redshift --daemon` is running iff a timed schedule is active.
pub fn sync_scheduler_daemon(cfg: &RedshiftConfig) {
    let needs_daemon = cfg.enabled && matches!(cfg.mode.as_str(), "fixed" | "system_time");
    let _ = signal_processes_matching("bes-redshift --daemon", 15);
    if !needs_daemon {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe)
            .arg("--daemon")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Dispatches display color temperature commands according to the active configuration.
pub fn apply_hardware_filter(cfg: &RedshiftConfig) {
    if !should_filter_be_active(cfg) {
        let _ = apply_color_temperature_kelvin(KELVIN_NEUTRAL);
        println!("Display color temperature reset to neutral (6500K)");
        return;
    }

    let temp = intensity_to_kelvin(cfg.intensity);
    println!(
        "Applying color temperature: {}K (intensity: {}%)...",
        temp, cfg.intensity
    );
    let _ = apply_color_temperature_kelvin(temp);
}

/// Runs the background scheduler loop, refreshing display temperature every 60 seconds.
pub fn run_daemon_loop() {
    println!("Starting BesOS Redshift background scheduler daemon...");
    loop {
        let cfg = load_config();
        apply_hardware_filter(&cfg);
        thread::sleep(Duration::from_secs(60));
    }
}
