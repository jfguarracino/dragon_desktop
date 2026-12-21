//! Volume, mute, routing, boot-time initialization, and async test chime actions for `bes-audio`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use dragon_common::sys::current_uid;

use super::backend::{collect_audio_snapshot, run_capture, run_ok, sync_config_from_snapshot};
use super::config::{
    get_config_path, AudioBackend, AudioConfig, AudioSnapshot, DEFAULT_INIT_VOLUME,
    VOLUME_OVERDRIVE_MAX, VOLUME_SAFE_MAX,
};
use super::parse::{build_test_chime_wav, parse_amixer_sget, parse_proc_asound_cards};

fn pa_mute_arg(muted: Option<bool>) -> &'static str {
    match muted {
        Some(true) => "1",
        Some(false) => "0",
        None => "toggle",
    }
}

fn set_alsa_playback_volume(pct: u32) -> bool {
    let arg = format!("{}%", pct.min(VOLUME_SAFE_MAX));
    ["Master", "PCM", "Speaker", "Headphone"]
        .iter()
        .any(|ctl| run_ok("amixer", &["-q", "sset", ctl, &arg, "unmute"]))
}

pub fn set_output_volume(target_pct: u32, max_pct: u32) -> AudioSnapshot {
    let pct = target_pct.min(max_pct.clamp(VOLUME_SAFE_MAX, VOLUME_OVERDRIVE_MAX));
    let pct_arg = format!("{}%", pct);
    let applied = run_ok("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &pct_arg])
        || run_ok("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &pct_arg])
        || set_alsa_playback_volume(pct);

    if pct > 0 {
        let _ = run_ok("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "0"])
            || run_ok("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"]);
    }

    let mut snap = collect_audio_snapshot();
    if !applied || snap.backend == AudioBackend::Unavailable {
        snap.default_output_volume = pct;
        if pct > 0 {
            snap.default_output_muted = false;
        }
    }
    sync_config_from_snapshot(&snap);
    snap
}

pub fn step_output_volume(delta: i32) -> AudioSnapshot {
    let snap = collect_audio_snapshot();
    let max_pct = if snap.allow_overdrive {
        VOLUME_OVERDRIVE_MAX
    } else {
        VOLUME_SAFE_MAX
    };
    let next = (snap.default_output_volume as i32 + delta).clamp(0, max_pct as i32) as u32;
    set_output_volume(next, max_pct)
}

pub fn set_output_mute(muted: Option<bool>) -> AudioSnapshot {
    let pa_arg = pa_mute_arg(muted);
    let am_arg = match muted {
        Some(true) => "mute",
        Some(false) => "unmute",
        None => "toggle",
    };
    let applied = run_ok("pactl", &["set-sink-mute", "@DEFAULT_SINK@", pa_arg])
        || run_ok("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", pa_arg])
        || run_ok("amixer", &["-q", "sset", "Master", am_arg])
        || run_ok("amixer", &["-q", "sset", "PCM", am_arg]);

    let mut snap = collect_audio_snapshot();
    if !applied || snap.backend == AudioBackend::Unavailable {
        snap.default_output_muted = muted.unwrap_or(!snap.default_output_muted);
    }
    sync_config_from_snapshot(&snap);
    snap
}

pub fn set_input_volume(target_pct: u32) -> AudioSnapshot {
    let pct = target_pct.min(VOLUME_SAFE_MAX);
    let pct_arg = format!("{}%", pct);
    let applied = run_ok("pactl", &["set-source-volume", "@DEFAULT_SOURCE@", &pct_arg])
        || run_ok("wpctl", &["set-volume", "@DEFAULT_AUDIO_SOURCE@", &pct_arg])
        || run_ok("amixer", &["-q", "sset", "Capture", &pct_arg])
        || run_ok("amixer", &["-q", "sset", "Mic", &pct_arg]);

    let mut snap = collect_audio_snapshot();
    if !applied || snap.backend == AudioBackend::Unavailable {
        snap.default_input_volume = pct;
    }
    sync_config_from_snapshot(&snap);
    snap
}

pub fn step_input_volume(delta: i32) -> AudioSnapshot {
    let snap = collect_audio_snapshot();
    let next = (snap.default_input_volume as i32 + delta).clamp(0, VOLUME_SAFE_MAX as i32) as u32;
    set_input_volume(next)
}

pub fn set_input_mute(muted: Option<bool>) -> AudioSnapshot {
    let pa_arg = pa_mute_arg(muted);
    let am_arg = match muted {
        Some(true) => "nocap",
        Some(false) => "cap",
        None => "toggle",
    };
    let applied = run_ok("pactl", &["set-source-mute", "@DEFAULT_SOURCE@", pa_arg])
        || run_ok("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", pa_arg])
        || run_ok("amixer", &["-q", "sset", "Capture", am_arg]);

    let mut snap = collect_audio_snapshot();
    if !applied || snap.backend == AudioBackend::Unavailable {
        snap.default_input_muted = muted.unwrap_or(!snap.default_input_muted);
    }
    sync_config_from_snapshot(&snap);
    snap
}

fn refresh_and_sync() -> AudioSnapshot {
    let snap = collect_audio_snapshot();
    sync_config_from_snapshot(&snap);
    snap
}

pub fn set_default_output_device(device_name: &str) -> AudioSnapshot {
    let _ = run_ok("pactl", &["set-default-sink", device_name])
        || run_ok("wpctl", &["set-default", device_name]);
    refresh_and_sync()
}

pub fn set_default_output_port(device_name: &str, port_name: &str) -> AudioSnapshot {
    let _ = run_ok("pactl", &["set-sink-port", device_name, port_name]);
    refresh_and_sync()
}

pub fn set_default_input_device(device_name: &str) -> AudioSnapshot {
    let _ = run_ok("pactl", &["set-default-source", device_name])
        || run_ok("wpctl", &["set-default", device_name]);
    refresh_and_sync()
}

pub fn set_default_input_port(device_name: &str, port_name: &str) -> AudioSnapshot {
    let _ = run_ok("pactl", &["set-source-port", device_name, port_name]);
    refresh_and_sync()
}

pub fn set_card_profile(card_name: &str, profile_name: &str) -> AudioSnapshot {
    let _ = run_ok("pactl", &["set-card-profile", card_name, profile_name]);
    refresh_and_sync()
}

fn unmute_alsa_controls(card: &str, controls: &[&str], unmute_word: &str) {
    for ctl in controls {
        if let Some((vol, muted)) =
            run_capture("amixer", &["-c", card, "sget", ctl]).and_then(|s| parse_amixer_sget(&s))
        {
            if muted || vol == 0 {
                let target = if vol == 0 { "75%" } else { unmute_word };
                let _ = run_ok("amixer", &["-c", card, "-q", "sset", ctl, target, unmute_word]);
            }
        }
    }
}

/// Boot-time audio restoration:
/// - If `~/.config/besos/audio.toml` already exists, restores saved devices, volumes, and mute states.
/// - Otherwise (first boot), unmutes ALSA/PipeWire controls to safe 75% defaults and writes `audio.toml`.
pub fn init_audio_defaults() -> AudioSnapshot {
    let cfg_path = get_config_path();
    let saved_cfg = cfg_path
        .exists()
        .then(|| fs::read_to_string(&cfg_path).ok())
        .flatten()
        .and_then(|s| toml::from_str::<AudioConfig>(&s).ok());

    if let Some(cfg) = saved_cfg {
        if !cfg.output_muted {
            if let Ok(contents) = fs::read_to_string("/proc/asound/cards") {
                for (card_idx, _) in parse_proc_asound_cards(&contents) {
                    let c = card_idx.to_string();
                    for ctl in ["Master", "PCM", "Speaker", "Headphone", "Front"] {
                        let _ = run_ok("amixer", &["-c", &c, "-q", "sset", ctl, "unmute"]);
                    }
                }
            }
        }
        if !cfg.output_device.trim().is_empty() {
            let _ = set_default_output_device(cfg.output_device.trim());
        }
        if !cfg.input_device.trim().is_empty() {
            let _ = set_default_input_device(cfg.input_device.trim());
        }
        let max_pct = if cfg.allow_overdrive {
            VOLUME_OVERDRIVE_MAX
        } else {
            VOLUME_SAFE_MAX
        };
        let _ = set_output_volume(cfg.output_volume, max_pct);
        let _ = set_output_mute(Some(cfg.output_muted));
        let _ = set_input_volume(cfg.input_volume);
        let _ = set_input_mute(Some(cfg.input_muted));
        return refresh_and_sync();
    }

    if let Ok(contents) = fs::read_to_string("/proc/asound/cards") {
        for (card_idx, _) in parse_proc_asound_cards(&contents) {
            let c = card_idx.to_string();
            unmute_alsa_controls(&c, &["Master", "PCM", "Speaker", "Headphone", "Front"], "unmute");
            unmute_alsa_controls(&c, &["Capture", "Mic", "Internal Mic"], "cap");
        }
    }

    let snap = collect_audio_snapshot();
    if matches!(
        snap.backend,
        AudioBackend::PipeWirePulse | AudioBackend::WirePlumber
    ) {
        if snap.default_output_muted || snap.default_output_volume == 0 {
            let _ = set_output_volume(DEFAULT_INIT_VOLUME, VOLUME_SAFE_MAX);
        }
        if snap.default_input_volume == 0 {
            let _ = set_input_volume(DEFAULT_INIT_VOLUME);
        }
    }
    refresh_and_sync()
}

/// Plays a gentle brief test chime asynchronously without blocking the GTK UI thread.
pub fn play_test_chime_async() {
    let uid = current_uid();
    let wav_path = match std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
    {
        Some(rt) => PathBuf::from(rt).join("besos-test-chime.wav"),
        None => PathBuf::from(format!("/tmp/besos-test-chime-{}.wav", uid)),
    };
    if fs::symlink_metadata(&wav_path).is_ok_and(|m| m.file_type().is_symlink()) {
        return;
    }
    if !wav_path.exists() {
        let wav = build_test_chime_wav();
        let tmp_wav = wav_path.with_extension(format!("{}.wav.tmp", std::process::id()));
        if fs::write(&tmp_wav, &wav).is_err() {
            let _ = fs::remove_file(&tmp_wav);
            return;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp_wav, fs::Permissions::from_mode(0o600));
        }
        if fs::rename(&tmp_wav, &wav_path).is_err() {
            let _ = fs::remove_file(&tmp_wav);
            return;
        }
    }
    let wav_str = wav_path.to_string_lossy().into_owned();
    std::thread::spawn(move || {
        for (bin, args) in [
            ("/usr/bin/pw-play", vec![wav_str.as_str()]),
            ("/usr/bin/paplay", vec![wav_str.as_str()]),
            ("/usr/bin/aplay", vec!["-q", wav_str.as_str()]),
        ] {
            if Path::new(bin).exists()
                && Command::new(bin)
                    .args(&args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
            {
                return;
            }
        }
    });
}
