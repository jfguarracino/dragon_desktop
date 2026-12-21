//! BesOS Sound Settings — Volume, Output, Input & Audio Hardware Manager (`bes-audio`).
//!
//! Unified multi-backend audio control (PipeWire-Pulse `pactl -f json`, WirePlumber `wpctl`,
//! direct ALSA `amixer`/`/proc/asound/cards`) with live `~/.config/besos/audio.toml` sync for
//! the BesOS taskbar/dock tray indicator and hardware volume keys.

#[path = "audio/actions.rs"]
mod actions;
#[path = "audio/backend.rs"]
mod backend;
#[path = "audio/config.rs"]
mod config;
#[path = "audio/parse.rs"]
mod parse;
#[cfg(test)]
#[path = "audio/tests.rs"]
mod tests;
#[path = "audio/ui.rs"]
mod ui;
#[path = "audio/ui_callbacks.rs"]
mod ui_callbacks;
#[path = "audio/ui_sync.rs"]
mod ui_sync;

use dragon_ui::gtk_sys::is_gui_available;
use clap::Parser;

use actions::{
    init_audio_defaults, play_test_chime_async, set_card_profile, set_default_input_device,
    set_default_input_port, set_default_output_device, set_default_output_port, set_input_mute,
    set_input_volume, set_output_mute, set_output_volume, step_input_volume, step_output_volume,
};
use backend::{audit_audio_drivers, collect_audio_snapshot, sync_config_from_snapshot};
use config::{AudioDevice, AudioSnapshot, DriverAudit, VOLUME_OVERDRIVE_MAX, VOLUME_SAFE_MAX};
use ui::launch_gui;

#[derive(Parser, Debug)]
#[command(
    name = "bes-audio",
    author = "BesOS Project",
    version = "0.1.0",
    about = "BesOS Sound Settings (Volume, Speakers, Microphones & Audio Hardware)"
)]
struct Cli {
    /// Print current audio backend, output/input devices, volumes, and cards
    #[arg(short, long)]
    status: bool,

    /// Set default output volume percentage (0..150)
    #[arg(long)]
    set_volume: Option<u32>,

    /// Step default output volume by signed delta (e.g. +5 or -5)
    #[arg(long, allow_hyphen_values = true)]
    volume_step: Option<i32>,

    /// Mute default audio output
    #[arg(long)]
    mute: bool,

    /// Unmute default audio output
    #[arg(long)]
    unmute: bool,

    /// Toggle mute on default audio output
    #[arg(long)]
    toggle_mute: bool,

    /// Set default microphone input volume percentage (0..100)
    #[arg(long)]
    set_mic_volume: Option<u32>,

    /// Step default microphone input volume by signed delta (e.g. +5 or -5)
    #[arg(long, allow_hyphen_values = true)]
    mic_step: Option<i32>,

    /// Toggle mute on default microphone input
    #[arg(long)]
    toggle_mic_mute: bool,

    /// Switch default output device (by PipeWire/Pulse name or index)
    #[arg(long)]
    set_output: Option<String>,

    /// Switch active port on the default output device
    #[arg(long)]
    set_output_port: Option<String>,

    /// Switch default input (microphone) device (by PipeWire/Pulse name or index)
    #[arg(long)]
    set_input: Option<String>,

    /// Switch active port on the default input device
    #[arg(long)]
    set_input_port: Option<String>,

    /// Hardware card name for --profile
    #[arg(long)]
    card: Option<String>,

    /// Hardware card profile name to activate on --card
    #[arg(long)]
    profile: Option<String>,

    /// Play a brief gentle stereo test chime on the active output
    #[arg(long)]
    test_sound: bool,

    /// Unmute muted boot-time ALSA/PipeWire channels to safe defaults and sync audio.toml
    #[arg(long)]
    init_defaults: bool,

    /// Query active audio backend and refresh ~/.config/besos/audio.toml for the panel tray
    #[arg(long)]
    sync: bool,

    /// Inspect audio hardware cards, kernel drivers, ALSA profiles, and proprietary DSP firmware
    #[arg(long)]
    check_drivers: bool,

    /// Force headless CLI status output even if GUI is available
    #[arg(long)]
    cli: bool,
}

fn print_device_list(heading: &str, devices: &[AudioDevice]) {
    println!("\n{} ({}):", heading, devices.len());
    if devices.is_empty() {
        println!("  (none detected)");
        return;
    }
    for d in devices {
        let star = if d.is_default { "*" } else { " " };
        let m = if d.muted { " [MUTED]" } else { "" };
        println!(
            "  {} [{}] {} — {}%{} ({})",
            star,
            d.id,
            d.display_label(),
            d.volume_pct,
            m,
            d.name
        );
    }
}

fn print_status(snap: &AudioSnapshot) {
    println!("BesOS Sound Settings Status");
    println!("  Backend:        {}", snap.backend.label());
    println!(
        "  Output Volume:  {}%{}",
        snap.default_output_volume,
        if snap.default_output_muted { " (Muted)" } else { "" }
    );
    if let Some(d) = snap.default_output() {
        println!("  Active Output:  {}", d.display_label());
    }
    println!(
        "  Input Volume:   {}%{}",
        snap.default_input_volume,
        if snap.default_input_muted { " (Muted)" } else { "" }
    );
    if let Some(d) = snap.default_input() {
        println!("  Active Input:   {}", d.display_label());
    }

    print_device_list("Output Devices", &snap.outputs);
    print_device_list("Input Devices / Microphones", &snap.inputs);

    if !snap.cards.is_empty() {
        println!("\nHardware Audio Cards ({}):", snap.cards.len());
        for c in &snap.cards {
            println!(
                "  [{}] {} (bus={}, driver={}) — profile: {}",
                c.index, c.description, c.bus, c.driver, c.active_profile
            );
        }
    }
}

fn print_driver_audit(audit: &DriverAudit) {
    println!("BesOS Audio Driver & Firmware Audit");
    println!(
        "  PipeWire / WirePlumber: {} / {}",
        if audit.has_pipewire { "installed" } else { "missing" },
        if audit.has_wireplumber { "installed" } else { "missing" }
    );
    println!(
        "  ALSA Card Profiles:     {}",
        if audit.has_alsa_card_profiles {
            "staged (/usr/share/alsa-card-profile)"
        } else {
            "missing"
        }
    );
    println!(
        "  ALSA UCM2 Profiles:     {}",
        if audit.has_alsa_ucm {
            "staged (/usr/share/alsa/ucm2)"
        } else {
            "missing"
        }
    );
    println!(
        "  Proprietary Firmware:   {}",
        if audit.firmware_present.is_empty() {
            "none staged".to_string()
        } else {
            audit.firmware_present.join(", ")
        }
    );
    println!(
        "  Active Kernel Drivers:  {}",
        if audit.kernel_drivers.is_empty() {
            "none bound".to_string()
        } else {
            audit.kernel_drivers.join(", ")
        }
    );
    println!("  ALSA Sound Cards ({}):", audit.alsa_cards.len());
    if audit.alsa_cards.is_empty() {
        println!("    (no hardware sound cards detected)");
    } else {
        for c in &audit.alsa_cards {
            println!("    - {}", c);
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let mut handled_cli = false;

    if cli.init_defaults {
        let snap = init_audio_defaults();
        if cli.status {
            print_status(&snap);
        }
        return;
    }
    if cli.sync {
        let snap = collect_audio_snapshot();
        sync_config_from_snapshot(&snap);
        return;
    }
    if cli.check_drivers {
        print_driver_audit(&audit_audio_drivers());
        return;
    }

    if let Some(pct) = cli.set_volume {
        let max_pct = if pct > VOLUME_SAFE_MAX {
            VOLUME_OVERDRIVE_MAX
        } else {
            VOLUME_SAFE_MAX
        };
        let snap = set_output_volume(pct, max_pct);
        println!(
            "Output volume: {}%{}",
            snap.default_output_volume,
            if snap.default_output_muted { " (Muted)" } else { "" }
        );
        handled_cli = true;
    }

    if let Some(delta) = cli.volume_step {
        let snap = step_output_volume(delta);
        println!(
            "Output volume: {}%{}",
            snap.default_output_volume,
            if snap.default_output_muted { " (Muted)" } else { "" }
        );
        handled_cli = true;
    }

    if cli.mute || cli.unmute || cli.toggle_mute {
        let mode = if cli.mute {
            Some(true)
        } else if cli.unmute {
            Some(false)
        } else {
            None
        };
        let snap = set_output_mute(mode);
        println!("Output muted: {}", snap.default_output_muted);
        handled_cli = true;
    }

    if let Some(pct) = cli.set_mic_volume {
        let snap = set_input_volume(pct);
        println!("Input volume: {}%", snap.default_input_volume);
        handled_cli = true;
    }

    if let Some(delta) = cli.mic_step {
        let snap = step_input_volume(delta);
        println!("Input volume: {}%", snap.default_input_volume);
        handled_cli = true;
    }

    if cli.toggle_mic_mute {
        let snap = set_input_mute(None);
        println!("Input muted: {}", snap.default_input_muted);
        handled_cli = true;
    }

    if let Some(ref dev) = cli.set_output {
        let snap = set_default_output_device(dev);
        if let Some(d) = snap.default_output() {
            println!("Active output: {}", d.display_label());
        }
        handled_cli = true;
    }

    if let Some(ref port) = cli.set_output_port {
        let cur = collect_audio_snapshot();
        if let Some(d) = cur.default_output() {
            let snap = set_default_output_port(&d.name, port);
            if let Some(nd) = snap.default_output() {
                println!("Active output: {}", nd.display_label());
            }
        }
        handled_cli = true;
    }

    if let Some(ref dev) = cli.set_input {
        let snap = set_default_input_device(dev);
        if let Some(d) = snap.default_input() {
            println!("Active input: {}", d.display_label());
        }
        handled_cli = true;
    }

    if let Some(ref port) = cli.set_input_port {
        let cur = collect_audio_snapshot();
        if let Some(d) = cur.default_input() {
            let snap = set_default_input_port(&d.name, port);
            if let Some(nd) = snap.default_input() {
                println!("Active input: {}", nd.display_label());
            }
        }
        handled_cli = true;
    }

    if let (Some(ref card), Some(ref prof)) = (cli.card, cli.profile) {
        let _ = set_card_profile(card, prof);
        println!("Card '{}' profile set to '{}'", card, prof);
        handled_cli = true;
    }

    if cli.test_sound {
        play_test_chime_async();
        std::thread::sleep(std::time::Duration::from_millis(420));
        handled_cli = true;
    }

    if cli.status || cli.cli {
        let snap = collect_audio_snapshot();
        sync_config_from_snapshot(&snap);
        print_status(&snap);
        return;
    }

    if handled_cli {
        return;
    }

    if is_gui_available() {
        launch_gui();
    } else {
        let snap = collect_audio_snapshot();
        sync_config_from_snapshot(&snap);
        print_status(&snap);
    }
}
