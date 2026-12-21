//! Unit tests for `bes-audio`.

use std::fs;

use super::config::{load_config, save_config, AudioConfig, AudioConnectionKind};
use super::parse::{
    build_test_chime_wav, classify_connection_kind, parse_amixer_sget, parse_pactl_cards_json,
    parse_pactl_devices_json, parse_proc_asound_cards, parse_wpctl_volume,
};

#[test]
fn test_classify_connection_kinds() {
    assert_eq!(
        classify_connection_kind(
            "alsa_output.pci-0000_00_1f.3.analog-stereo",
            "Built-in Audio Analog Stereo",
            "pci",
            Some("analog-output-speaker")
        ),
        AudioConnectionKind::BuiltIn
    );
    assert_eq!(
        classify_connection_kind(
            "alsa_output.pci-0000_00_1f.3.analog-stereo",
            "Built-in Audio Analog Stereo",
            "pci",
            Some("analog-output-headphones")
        ),
        AudioConnectionKind::Jack35mm
    );
    assert_eq!(
        classify_connection_kind(
            "alsa_output.usb-QEMU_USB_Audio-00.analog-stereo",
            "QEMU USB Audio Analog Stereo",
            "usb",
            Some("analog-output")
        ),
        AudioConnectionKind::Usb
    );
    assert_eq!(
        classify_connection_kind(
            "alsa_output.pci-0000_00_1f.3.hdmi-stereo",
            "HDMI / DisplayPort",
            "pci",
            Some("hdmi-output-0")
        ),
        AudioConnectionKind::Hdmi
    );
    assert_eq!(
        classify_connection_kind(
            "bluez_output.AA_BB_CC_DD_EE_FF.1",
            "JBL Flip 6",
            "bluetooth",
            Some("headphone-output")
        ),
        AudioConnectionKind::Bluetooth
    );
    assert_eq!(
        classify_connection_kind("auto_null", "Dummy Output", "", None),
        AudioConnectionKind::Virtual
    );
}

#[test]
fn test_parse_pactl_sinks_sources_and_cards() {
    let sinks_json = r#"[
        {
            "index": 42,
            "name": "alsa_output.pci-0000_00_1b.0.analog-stereo",
            "description": "Built-in Audio Analog Stereo",
            "mute": false,
            "volume": {
                "front-left": { "value_percent": "72%" },
                "front-right": { "value_percent": "74%" }
            },
            "active_port": "analog-output-speaker",
            "ports": [
                { "name": "analog-output-speaker", "description": "Speakers", "availability": "available" },
                { "name": "analog-output-headphones", "description": "Headphones", "availability": "not available" }
            ],
            "properties": { "device.bus": "pci", "alsa.card": "0" }
        },
        {
            "index": 49,
            "name": "alsa_output.usb-DAC-00.analog-stereo",
            "description": "USB-C Audio DAC",
            "mute": true,
            "volume": { "front-left": { "value_percent": "50%" } },
            "active_port": "analog-output",
            "ports": [],
            "properties": { "device.bus": "usb", "alsa.card": "1" }
        }
    ]"#;
    let sinks = parse_pactl_devices_json(
        sinks_json,
        "alsa_output.pci-0000_00_1b.0.analog-stereo",
        false,
    );
    assert_eq!(sinks.len(), 2);
    assert!(sinks[0].is_default);
    assert_eq!(sinks[0].volume_pct, 73);
    assert!(!sinks[0].muted);
    assert_eq!(sinks[0].connection, AudioConnectionKind::BuiltIn);
    assert_eq!(sinks[0].ports.len(), 2);
    assert!(sinks[0].ports[0].available);
    assert!(!sinks[0].ports[1].available);
    assert!(!sinks[1].is_default);
    assert!(sinks[1].muted);
    assert_eq!(sinks[1].connection, AudioConnectionKind::Usb);

    let sources_json = r#"[
        {
            "index": 43,
            "name": "alsa_output.pci-0000_00_1b.0.analog-stereo.monitor",
            "description": "Monitor of Built-in Audio",
            "mute": false,
            "volume": { "front-left": { "value_percent": "100%" } },
            "properties": { "device.class": "monitor" }
        },
        {
            "index": 44,
            "name": "alsa_input.pci-0000_00_1b.0.analog-stereo",
            "description": "Built-in Microphone",
            "mute": false,
            "volume": { "front-left": { "value_percent": "65%" } },
            "active_port": "analog-input-internal-mic",
            "ports": [
                { "name": "analog-input-internal-mic", "description": "Internal Microphone", "availability": "available" }
            ],
            "properties": { "device.bus": "pci" }
        }
    ]"#;
    let sources = parse_pactl_devices_json(
        sources_json,
        "alsa_input.pci-0000_00_1b.0.analog-stereo",
        true,
    );
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].description, "Built-in Microphone");
    assert_eq!(sources[0].volume_pct, 65);
    assert!(sources[0].is_default);

    let cards_json = r#"[
        {
            "index": 1,
            "name": "alsa_card.pci-0000_00_1b.0",
            "active_profile": "output:analog-stereo+input:analog-stereo",
            "profiles": {
                "output:analog-stereo+input:analog-stereo": { "description": "Analog Stereo Duplex", "available": true },
                "off": { "description": "Off", "available": true }
            },
            "properties": {
                "device.description": "Built-in Audio",
                "device.bus": "pci",
                "alsa.driver_name": "snd_hda_intel"
            }
        }
    ]"#;
    let cards = parse_pactl_cards_json(cards_json);
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].description, "Built-in Audio");
    assert_eq!(cards[0].driver, "snd_hda_intel");
    assert_eq!(cards[0].profiles.len(), 2);
    assert_eq!(cards[0].profiles[0].name, "output:analog-stereo+input:analog-stereo");
}

#[test]
fn test_parse_wpctl_amixer_and_proc_cards() {
    assert_eq!(parse_wpctl_volume("Volume: 0.75\n"), Some((75, false)));
    assert_eq!(
        parse_wpctl_volume("Volume: 0.40 [MUTED]\n"),
        Some((40, true))
    );
    assert_eq!(parse_wpctl_volume("Volume: 1.25\n"), Some((125, false)));

    let amixer_sample = "Simple mixer control 'Master',0\n  Front Left: Playback 48 [75%] [-12.00dB] [on]\n  Front Right: Playback 48 [75%] [-12.00dB] [on]\n";
    assert_eq!(parse_amixer_sget(amixer_sample), Some((75, false)));

    let amixer_muted = "Simple mixer control 'Master',0\n  Mono: Playback 32 [50%] [off]\n";
    assert_eq!(parse_amixer_sget(amixer_muted), Some((50, true)));

    let proc_cards = " 0 [Intel          ]: HDA-Intel - HDA Intel\n                      HDA Intel at 0xfebf0000 irq 24\n 1 [Audio          ]: USB-Audio - QEMU USB Audio\n";
    let parsed = parse_proc_asound_cards(proc_cards);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0], (0, "HDA-Intel - HDA Intel".to_string()));
    assert_eq!(parsed[1], (1, "USB-Audio - QEMU USB Audio".to_string()));
}

#[test]
fn test_build_test_chime_wav_header() {
    let wav = build_test_chime_wav();
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[36..40], b"data");
    assert!(wav.len() > 40_000);
}

#[test]
fn test_audio_config_roundtrip() {
    let tmp = std::env::temp_dir().join(format!("besos_audio_cfg_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    std::env::set_var("BESOS_CONFIG_DIR", &tmp);
    let cfg = AudioConfig {
        output_volume: 62,
        output_muted: true,
        input_volume: 80,
        input_muted: false,
        allow_overdrive: true,
        output_device: "USB Headset".to_string(),
        input_device: "Built-in Mic".to_string(),
    };
    save_config(&cfg).unwrap();
    let loaded = load_config();
    assert_eq!(loaded, cfg);
    std::env::remove_var("BESOS_CONFIG_DIR");
    let _ = fs::remove_dir_all(&tmp);
}
