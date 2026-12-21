//! Unit tests for `bes-bluetooth`.

use std::fs;
use std::sync::Mutex;

use super::config::{load_config, save_config, BluetoothConfig, BluetoothDevice};
use super::hardware::detect_bluetooth_state;
use super::parse::{
    build_connect_commands, format_bluez_sink_prefix, parse_bluetoothctl_devices,
    parse_bluetoothctl_info, sort_bluetooth_devices, strip_ansi_codes,
};

static ENV_MUTEX: Mutex<()> = Mutex::new(());

#[test]
fn test_default_config_is_disabled() {
    let cfg = BluetoothConfig::default();
    assert!(!cfg.enabled, "BesOS Bluetooth must be disabled by default for privacy!");
    assert!(cfg.enforce_default_on_boot);
    assert_eq!(cfg.connected_devices, 0);
}

#[test]
fn test_config_serialization_roundtrip() {
    let cfg = BluetoothConfig {
        enabled: true,
        connected_devices: 1,
        last_updated: Some("2026-11-08T19:30:00Z".to_string()),
        ..Default::default()
    };

    let toml_str = toml::to_string(&cfg).expect("Serialization failed");
    let parsed: BluetoothConfig = toml::from_str(&toml_str).expect("Deserialization failed");

    assert!(parsed.enabled);
    assert!(parsed.enforce_default_on_boot);
    assert_eq!(parsed.connected_devices, 1);
    assert_eq!(parsed.last_updated, Some("2026-11-08T19:30:00Z".to_string()));
}

#[test]
fn test_virtual_bluetooth_none() {
    let _lock = ENV_MUTEX.lock().unwrap();
    std::env::set_var("BESOS_VIRTUAL_BLUETOOTH", "none");
    let state = detect_bluetooth_state();
    std::env::remove_var("BESOS_VIRTUAL_BLUETOOTH");

    assert!(!state.hardware_present);
    assert!(!state.enabled);
    assert!(!state.firmware_info.detected);
    assert!(state.adapters.is_empty());
}

#[test]
fn test_virtual_bluetooth_intel_disabled() {
    let _lock = ENV_MUTEX.lock().unwrap();
    std::env::set_var("BESOS_VIRTUAL_BLUETOOTH", "intel_disabled");
    let state = detect_bluetooth_state();
    std::env::remove_var("BESOS_VIRTUAL_BLUETOOTH");

    assert!(state.hardware_present);
    assert!(!state.enabled);
    assert_eq!(state.adapters.len(), 1);
    assert_eq!(state.adapters[0].name, "hci0");
    assert!(state.adapters[0].soft_blocked);
    assert!(state.firmware_info.detected);
    assert!(state.firmware_info.vendors.contains(&"Intel".to_string()));
}

#[test]
fn test_virtual_bluetooth_realtek_enabled() {
    let _lock = ENV_MUTEX.lock().unwrap();
    std::env::set_var("BESOS_VIRTUAL_BLUETOOTH", "realtek_enabled");
    let state = detect_bluetooth_state();
    std::env::remove_var("BESOS_VIRTUAL_BLUETOOTH");

    assert!(state.hardware_present);
    assert!(state.enabled);
    assert_eq!(state.adapters.len(), 1);
    assert_eq!(state.adapters[0].name, "hci0");
    assert!(!state.adapters[0].soft_blocked);
    assert!(state.firmware_info.detected);
    assert!(state.firmware_info.vendors.contains(&"Realtek".to_string()));
}

#[test]
fn test_toggle_state_calculation() {
    let current_state_enabled = true;
    let toggled = !current_state_enabled;
    assert!(!toggled);

    let current_state_disabled = false;
    let toggled_again = !current_state_disabled;
    assert!(toggled_again);
}

#[test]
fn test_save_and_load_config_in_temp_dir() {
    let temp_dir = std::env::temp_dir().join(format!("besos_bt_test_{}", std::process::id()));
    std::env::set_var("BESOS_CONFIG_DIR", &temp_dir);

    let config = BluetoothConfig {
        enabled: true,
        ..Default::default()
    };
    save_config(&config).expect("Failed to save config in test");

    let loaded = load_config();
    assert!(loaded.enabled);

    let _ = fs::remove_dir_all(&temp_dir);
    std::env::remove_var("BESOS_CONFIG_DIR");
}

#[test]
fn test_strip_ansi_codes() {
    let raw = "\x1b[0;92m[NEW]\x1b[0m Device E8:EE:CC:41:22:10 JBL Flip 6\r\n";
    assert_eq!(
        strip_ansi_codes(raw),
        "[NEW] Device E8:EE:CC:41:22:10 JBL Flip 6\n"
    );
}

#[test]
fn test_parse_bluetoothctl_devices_handles_events_and_dedup() {
    let raw = "\
Device E8:EE:CC:41:22:10 JBL Flip 6
[NEW] Device 94:db:56:88:19:a2 Sony WH-1000XM5
Device E8:EE:CC:41:22:10 JBL Flip 6
Device INVALID-MAC Broken
";
    let parsed = parse_bluetoothctl_devices(raw);
    assert_eq!(parsed.len(), 2);
    assert_eq!(
        parsed[0],
        ("E8:EE:CC:41:22:10".to_string(), "JBL Flip 6".to_string())
    );
    assert_eq!(
        parsed[1],
        ("94:DB:56:88:19:A2".to_string(), "Sony WH-1000XM5".to_string())
    );
}

#[test]
fn test_parse_bluetoothctl_info_speaker_with_battery_and_rssi() {
    let raw = "\
Device E8:EE:CC:41:22:10 (public)
\tName: JBL Flip 6
\tAlias: JBL Flip 6
\tClass: 0x00240414 (2360340)
\tIcon: audio-card
\tPaired: yes
\tBonded: yes
\tTrusted: yes
\tBlocked: no
\tConnected: yes
\tUUID: Audio Sink                (0000110b-0000-1000-8000-00805f9b34fb)
\tRSSI: 0xffffffca (-54)
\tBattery Percentage: 0x55 (85)
";
    let dev = parse_bluetoothctl_info("e8:ee:cc:41:22:10", "fallback", raw);
    assert_eq!(dev.mac, "E8:EE:CC:41:22:10");
    assert_eq!(dev.name, "JBL Flip 6");
    assert_eq!(dev.device_type, "Speaker / Audio");
    assert!(dev.is_audio);
    assert!(dev.paired);
    assert!(dev.trusted);
    assert!(dev.connected);
    assert_eq!(dev.rssi, Some(-54));
    assert_eq!(dev.battery_pct, Some(85));
    assert_eq!(dev.status_badge(), "[Connected · 85%]");
    assert_eq!(dev.signal_label(), Some("Strong"));
}

#[test]
fn test_sort_bluetooth_devices_connected_then_paired_then_nearby() {
    let mut devs = vec![
        BluetoothDevice {
            mac: "AA:BB:CC:DD:EE:01".into(),
            name: "AA-BB-CC-DD-EE-01".into(),
            device_type: "Bluetooth Device".into(),
            icon_kind: String::new(),
            paired: false,
            trusted: false,
            connected: false,
            rssi: Some(-40),
            battery_pct: None,
            is_audio: false,
        },
        BluetoothDevice {
            mac: "AA:BB:CC:DD:EE:02".into(),
            name: "Nearby Speaker".into(),
            device_type: "Speaker / Audio".into(),
            icon_kind: "audio-card".into(),
            paired: false,
            trusted: false,
            connected: false,
            rssi: Some(-60),
            battery_pct: None,
            is_audio: true,
        },
        BluetoothDevice {
            mac: "AA:BB:CC:DD:EE:03".into(),
            name: "Paired Headphones".into(),
            device_type: "Headphones / Headset".into(),
            icon_kind: "audio-headphones".into(),
            paired: true,
            trusted: true,
            connected: false,
            rssi: Some(-70),
            battery_pct: None,
            is_audio: true,
        },
        BluetoothDevice {
            mac: "AA:BB:CC:DD:EE:04".into(),
            name: "Active Speaker".into(),
            device_type: "Speaker / Audio".into(),
            icon_kind: "audio-card".into(),
            paired: true,
            trusted: true,
            connected: true,
            rssi: Some(-55),
            battery_pct: Some(90),
            is_audio: true,
        },
    ];

    sort_bluetooth_devices(&mut devs);
    assert_eq!(devs[0].name, "Active Speaker");
    assert_eq!(devs[1].name, "Paired Headphones");
    assert_eq!(devs[2].name, "Nearby Speaker");
    assert_eq!(devs[3].name, "AA-BB-CC-DD-EE-01");
}

#[test]
fn test_format_bluez_sink_prefix() {
    assert_eq!(
        format_bluez_sink_prefix("e8:ee:cc:41:22:10"),
        "bluez_output.E8_EE_CC_41_22_10"
    );
}

#[test]
fn test_build_connect_commands_unpaired_vs_paired() {
    let unpaired = build_connect_commands("E8:EE:CC:41:22:10", false);
    assert!(unpaired.contains(&"agent NoInputNoOutput".to_string()));
    assert!(unpaired.contains(&"pair E8:EE:CC:41:22:10".to_string()));
    assert!(unpaired.contains(&"trust E8:EE:CC:41:22:10".to_string()));
    assert!(unpaired.contains(&"connect E8:EE:CC:41:22:10".to_string()));

    let paired = build_connect_commands("E8:EE:CC:41:22:10", true);
    assert!(!paired.contains(&"pair E8:EE:CC:41:22:10".to_string()));
    assert!(paired.contains(&"connect E8:EE:CC:41:22:10".to_string()));
}
