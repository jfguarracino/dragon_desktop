//! Multi-backend audio hardware snapshot collection (PipeWire-Pulse, WirePlumber, ALSA) and driver audit.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use super::config::{
    load_config, save_config, AudioBackend, AudioConnectionKind, AudioDevice, AudioSnapshot,
    DriverAudit, DEFAULT_INIT_VOLUME, VOLUME_SAFE_MAX,
};
use super::parse::{
    classify_connection_kind, parse_amixer_sget, parse_pactl_cards_json, parse_pactl_devices_json,
    parse_proc_asound_cards, parse_wpctl_volume,
};

pub fn run_capture(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn run_ok(bin: &str, args: &[&str]) -> bool {
    Command::new(bin)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Inspects kernel audio cards, drivers, ALSA profile files, and proprietary DSP/amp firmware.
pub fn audit_audio_drivers() -> DriverAudit {
    let alsa_cards = fs::read_to_string("/proc/asound/cards")
        .map(|s| {
            parse_proc_asound_cards(&s)
                .into_iter()
                .map(|(i, lbl)| format!("card {}: {}", i, lbl))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let mut driver_set = HashSet::new();
    if let Ok(entries) = fs::read_dir("/sys/class/sound") {
        for ent in entries.flatten() {
            let name = ent.file_name().to_string_lossy().into_owned();
            if !name.starts_with("card") || name.len() <= 4 {
                continue;
            }
            if let Ok(target) = fs::read_link(ent.path().join("device/driver")) {
                if let Some(drv_name) = target.file_name().and_then(|s| s.to_str()) {
                    driver_set.insert(drv_name.to_string());
                }
            }
        }
    }
    let mut kernel_drivers: Vec<String> = driver_set.into_iter().collect();
    kernel_drivers.sort();

    let mut firmware_present = Vec::new();
    const FW_CHECKS: &[(&str, &str)] = &[
        ("Intel SOF", "/lib/firmware/intel/sof"),
        ("Intel AVS", "/lib/firmware/intel/avs"),
        ("Cirrus Smart Amp", "/lib/firmware/cirrus"),
        ("TI Smart Amp", "/lib/firmware/ti"),
        ("Creative DSP", "/lib/firmware/ctefx.bin.zst"),
        ("Creative DSP", "/lib/firmware/ctefx.bin"),
        ("AMD Firmware", "/lib/firmware/amd"),
    ];
    for &(label, path) in FW_CHECKS {
        if Path::new(path).exists() && !firmware_present.iter().any(|s| s == label) {
            firmware_present.push(label.to_string());
        }
    }

    DriverAudit {
        alsa_cards,
        kernel_drivers,
        has_pipewire: Path::new("/usr/bin/pipewire").exists(),
        has_wireplumber: Path::new("/usr/bin/wireplumber").exists(),
        has_alsa_card_profiles: Path::new("/usr/share/alsa-card-profile/mixer/profile-sets")
            .exists(),
        has_alsa_ucm: Path::new("/usr/share/alsa/ucm2").exists(),
        firmware_present,
    }
}

fn simple_device(
    id: String,
    name: String,
    description: String,
    vol_mute: (u32, bool),
    is_default: bool,
    connection: AudioConnectionKind,
    alsa_card: Option<u32>,
) -> AudioDevice {
    AudioDevice {
        id,
        name,
        description,
        volume_pct: vol_mute.0,
        muted: vol_mute.1,
        is_default,
        connection,
        ports: Vec::new(),
        active_port: None,
        alsa_card,
    }
}

/// Captures a complete live snapshot of outputs, inputs, cards, and hardware driver status.
pub fn collect_audio_snapshot() -> AudioSnapshot {
    let cfg = load_config();
    let audit = audit_audio_drivers();

    // 1. Primary backend: PipeWire-Pulse / PulseAudio via `pactl -f json`
    if let Some(sinks_json) = run_capture("pactl", &["-f", "json", "list", "sinks"]) {
        let def_sink = run_capture("pactl", &["get-default-sink"])
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let def_source = run_capture("pactl", &["get-default-source"])
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let sources_json =
            run_capture("pactl", &["-f", "json", "list", "sources"]).unwrap_or_default();
        let cards_json =
            run_capture("pactl", &["-f", "json", "list", "cards"]).unwrap_or_default();

        let outputs = parse_pactl_devices_json(&sinks_json, &def_sink, false);
        let inputs = parse_pactl_devices_json(&sources_json, &def_source, true);
        let cards = parse_pactl_cards_json(&cards_json);

        let (def_out_vol, def_out_mute) = outputs
            .iter()
            .find(|d| d.is_default)
            .or_else(|| outputs.first())
            .map_or((cfg.output_volume, cfg.output_muted), |d| {
                (d.volume_pct, d.muted)
            });
        let (def_in_vol, def_in_mute) = inputs
            .iter()
            .find(|d| d.is_default)
            .or_else(|| inputs.first())
            .map_or((cfg.input_volume, cfg.input_muted), |d| {
                (d.volume_pct, d.muted)
            });

        return AudioSnapshot {
            backend: AudioBackend::PipeWirePulse,
            outputs,
            inputs,
            cards,
            default_output_volume: def_out_vol,
            default_output_muted: def_out_mute,
            default_input_volume: def_in_vol,
            default_input_muted: def_in_mute,
            allow_overdrive: cfg.allow_overdrive || def_out_vol > VOLUME_SAFE_MAX,
            audit,
        };
    }

    // 2. Secondary backend: WirePlumber (`wpctl`)
    if let Some((out_vol, out_mute)) = run_capture("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .and_then(|s| parse_wpctl_volume(&s))
    {
        let (in_vol, in_mute) = run_capture("wpctl", &["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
            .and_then(|s| parse_wpctl_volume(&s))
            .unwrap_or((cfg.input_volume, cfg.input_muted));

        return AudioSnapshot {
            backend: AudioBackend::WirePlumber,
            outputs: vec![simple_device(
                "@DEFAULT_AUDIO_SINK@".into(),
                "@DEFAULT_AUDIO_SINK@".into(),
                "Default Audio Output".into(),
                (out_vol, out_mute),
                true,
                AudioConnectionKind::BuiltIn,
                None,
            )],
            inputs: vec![simple_device(
                "@DEFAULT_AUDIO_SOURCE@".into(),
                "@DEFAULT_AUDIO_SOURCE@".into(),
                "Default Audio Microphone".into(),
                (in_vol, in_mute),
                true,
                AudioConnectionKind::BuiltIn,
                None,
            )],
            cards: Vec::new(),
            default_output_volume: out_vol,
            default_output_muted: out_mute,
            default_input_volume: in_vol,
            default_input_muted: in_mute,
            allow_overdrive: cfg.allow_overdrive || out_vol > VOLUME_SAFE_MAX,
            audit,
        };
    }

    // 3. Tertiary backend: Direct ALSA (`amixer` + `/proc/asound/cards`)
    let proc_cards = fs::read_to_string("/proc/asound/cards")
        .map(|s| parse_proc_asound_cards(&s))
        .unwrap_or_default();
    if !proc_cards.is_empty() {
        let mut outputs = Vec::new();
        let mut inputs = Vec::new();
        for (idx, (card_idx, label)) in proc_cards.iter().enumerate() {
            let card_arg = card_idx.to_string();
            let (out_vol, out_mute) = ["Master", "PCM", "Speaker", "Headphone"]
                .iter()
                .find_map(|ctl| {
                    run_capture("amixer", &["-c", &card_arg, "sget", ctl])
                        .and_then(|s| parse_amixer_sget(&s))
                })
                .unwrap_or((DEFAULT_INIT_VOLUME, false));
            let conn = classify_connection_kind(label, label, "", None);
            outputs.push(simple_device(
                card_arg.clone(),
                format!("hw:{}", card_idx),
                label.clone(),
                (out_vol, out_mute),
                idx == 0,
                conn,
                Some(*card_idx),
            ));

            if let Some((in_vol, in_mute)) = ["Capture", "Mic", "Internal Mic"]
                .iter()
                .find_map(|ctl| {
                    run_capture("amixer", &["-c", &card_arg, "sget", ctl])
                        .and_then(|s| parse_amixer_sget(&s))
                })
            {
                inputs.push(simple_device(
                    card_arg,
                    format!("hw:{}", card_idx),
                    format!("{} (Capture)", label),
                    (in_vol, in_mute),
                    inputs.is_empty(),
                    conn,
                    Some(*card_idx),
                ));
            }
        }
        let (def_out_vol, def_out_mute) = outputs
            .first()
            .map_or((cfg.output_volume, cfg.output_muted), |d| {
                (d.volume_pct, d.muted)
            });
        let (def_in_vol, def_in_mute) = inputs
            .first()
            .map_or((cfg.input_volume, cfg.input_muted), |d| {
                (d.volume_pct, d.muted)
            });

        return AudioSnapshot {
            backend: AudioBackend::AlsaDirect,
            outputs,
            inputs,
            cards: Vec::new(),
            default_output_volume: def_out_vol,
            default_output_muted: def_out_mute,
            default_input_volume: def_in_vol,
            default_input_muted: def_in_mute,
            allow_overdrive: cfg.allow_overdrive,
            audit,
        };
    }

    AudioSnapshot {
        backend: AudioBackend::Unavailable,
        outputs: Vec::new(),
        inputs: Vec::new(),
        cards: Vec::new(),
        default_output_volume: cfg.output_volume,
        default_output_muted: cfg.output_muted,
        default_input_volume: cfg.input_volume,
        default_input_muted: cfg.input_muted,
        allow_overdrive: cfg.allow_overdrive,
        audit,
    }
}

/// Writes the live snapshot state into `~/.config/besos/audio.toml` for the panel/dock tray.
pub fn sync_config_from_snapshot(snap: &AudioSnapshot) {
    let mut cfg = load_config();
    cfg.output_volume = snap.default_output_volume;
    cfg.output_muted = snap.default_output_muted;
    cfg.input_volume = snap.default_input_volume;
    cfg.input_muted = snap.default_input_muted;
    cfg.allow_overdrive = snap.allow_overdrive;
    if let Some(d) = snap.default_output() {
        cfg.output_device = d.description.clone();
    }
    if let Some(d) = snap.default_input() {
        cfg.input_device = d.description.clone();
    }
    let _ = save_config(&cfg);
}
