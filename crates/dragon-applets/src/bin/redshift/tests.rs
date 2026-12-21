use crate::config::{should_filter_be_active, warmth_descriptor, RedshiftConfig};
use crate::engine::apply_color_temperature_kelvin;

#[test]
fn test_default_config_is_off() {
    let cfg = RedshiftConfig::default();
    assert!(!cfg.enabled, "Default configuration must be disabled/off");
    assert_eq!(cfg.mode, "off", "Default mode must be 'off'");
    assert_eq!(cfg.intensity, 50, "Default intensity should be 50%");
    assert_eq!(cfg.temperature, 4500, "Default temperature should be 4500K");
}

#[test]
fn test_filter_not_active_when_off() {
    let cfg = RedshiftConfig::default();
    assert!(!should_filter_be_active(&cfg));

    let cfg_enabled_but_off = RedshiftConfig {
        enabled: true,
        mode: "off".to_string(),
        ..Default::default()
    };
    assert!(!should_filter_be_active(&cfg_enabled_but_off));
}

#[test]
fn test_filter_active_when_always_on() {
    let cfg = RedshiftConfig {
        enabled: true,
        mode: "always".to_string(),
        ..Default::default()
    };
    assert!(should_filter_be_active(&cfg));
}

#[test]
fn test_apply_color_temperature_sends_compositor_ipc_datagrams() {
    let sock_path = std::env::temp_dir().join(format!(
        "besos-redshift-test-{}.sock",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&sock_path);
    let listener = std::os::unix::net::UnixDatagram::bind(&sock_path).unwrap();
    listener.set_nonblocking(true).unwrap();

    std::env::set_var("BESOS_WM_SOCK", &sock_path);

    assert!(apply_color_temperature_kelvin(4500));
    let mut buf = [0u8; 64];
    let n = listener.recv(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"colortemp 4500");

    assert!(apply_color_temperature_kelvin(2500));
    let n = listener.recv(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"colortemp 2500");

    assert!(apply_color_temperature_kelvin(6500));
    let n = listener.recv(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"colortemp off");

    std::env::remove_var("BESOS_WM_SOCK");
    let _ = std::fs::remove_file(&sock_path);
}

#[test]
fn test_warmth_descriptor_ranges() {
    assert_eq!(warmth_descriptor(0), "Neutral Daylight");
    assert_eq!(warmth_descriptor(10), "Subtle Warm Tint");
    assert_eq!(warmth_descriptor(50), "Balanced Warm Amber");
    assert_eq!(warmth_descriptor(100), "Deep Night Reddish");
}
