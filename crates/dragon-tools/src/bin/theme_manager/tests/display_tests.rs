//! Display layout, DRM sysfs discovery, Weston INI / GTK DPI sync, and live merge tests.

use crate::display::*;
use super::BESOS_ENV_LOCK;

fn sample_display(name: &str, primary: bool, res: (u32, u32), pos: (i32, i32)) -> DisplayInfo {
    DisplayInfo {
        name: name.to_string(),
        connected: true,
        enabled: true,
        is_primary: primary,
        resolution: res,
        available_resolutions: vec![res],
        refresh_rate: 60,
        available_refresh_rates: vec![60],
        rotation: DisplayRotation::Normal,
        scale: 1.0,
        position: pos,
        make_model: String::new(),
        available_modes: vec![(res.0, res.1, 60)],
        preferred_resolution: Some(res),
        managed_by_compositor: true,
    }
}

#[test]
fn test_display_rotation_and_mode_parsing() {
    assert_eq!(DisplayRotation::from_str("normal"), DisplayRotation::Normal);
    assert_eq!(DisplayRotation::from_str("90"), DisplayRotation::Clockwise90);
    assert_eq!(DisplayRotation::from_str("clockwise"), DisplayRotation::Clockwise90);
    assert_eq!(DisplayRotation::from_str("180"), DisplayRotation::Inverted180);
    assert_eq!(DisplayRotation::from_str("inverted"), DisplayRotation::Inverted180);
    assert_eq!(DisplayRotation::from_str("270"), DisplayRotation::CounterClockwise270);
    assert_eq!(DisplayRotation::from_str("counter-clockwise"), DisplayRotation::CounterClockwise270);

    assert_eq!(DisplayLayoutMode::from_str("mirrored"), DisplayLayoutMode::Mirrored);
    assert_eq!(DisplayLayoutMode::from_str("clone"), DisplayLayoutMode::Mirrored);
    assert_eq!(DisplayLayoutMode::from_str("expanded"), DisplayLayoutMode::Expanded);
    assert_eq!(DisplayLayoutMode::from_str("extend"), DisplayLayoutMode::Expanded);
}

#[test]
fn test_display_config_serialization_roundtrip() {
    let mut d0 = sample_display("eDP-1", true, (1920, 1200), (0, 0));
    d0.available_resolutions = vec![(1920, 1200), (1920, 1080)];
    d0.available_refresh_rates = vec![60, 120];
    d0.make_model = "Built-in Panel".to_string();
    d0.available_modes = vec![(1920, 1200, 60), (1920, 1080, 120)];

    let mut d1 = sample_display("HDMI-A-1", false, (1920, 1080), (1920, 0));
    d1.rotation = DisplayRotation::Clockwise90;
    d1.scale = 1.25;
    d1.make_model = "DELL U2415".to_string();

    let mut config = DisplayConfig {
        mode: DisplayLayoutMode::Expanded,
        primary: "eDP-1".to_string(),
        displays: vec![d0, d1],
    };
    recalculate_positions(&mut config);
    let toml_str = toml::to_string(&config).expect("Serialization failed");
    let parsed: DisplayConfig = toml::from_str(&toml_str).expect("Deserialization failed");
    assert_eq!(config.mode, parsed.mode);
    assert_eq!(config.primary, parsed.primary);
    assert_eq!(config.displays.len(), parsed.displays.len());
    assert_eq!(parsed.displays[0].resolution, (1920, 1200));
    assert_eq!(parsed.displays[1].rotation, DisplayRotation::Clockwise90);
    assert_eq!(parsed.displays[1].position, (1920, 0));
}

#[test]
fn test_bes_outputs_ron_generation() {
    let config = DisplayConfig {
        mode: DisplayLayoutMode::Expanded,
        primary: "eDP-1".to_string(),
        displays: vec![sample_display("eDP-1", true, (1920, 1200), (0, 0))],
    };
    let ron = generate_bes_outputs_ron(&config);
    assert!(ron.contains("\"eDP-1\": OutputConfig("));
    assert!(ron.contains("mode: (1920, 1200, 60.0)"));
    assert!(ron.contains("scale: 1.00"));
    assert!(ron.contains("transform: Normal"));
    assert!(ron.contains("xwayland_primary: true"));
}

#[test]
fn test_recalculate_positions_mirrored_and_expanded() {
    let mut config = DisplayConfig {
        mode: DisplayLayoutMode::Expanded,
        primary: "eDP-1".to_string(),
        displays: vec![
            sample_display("eDP-1", true, (1920, 1080), (0, 0)),
            sample_display("HDMI-A-1", false, (2560, 1440), (0, 0)),
        ],
    };

    recalculate_positions(&mut config);
    assert_eq!(config.displays[0].position, (0, 0));
    assert_eq!(config.displays[1].position, (1920, 0));

    config.mode = DisplayLayoutMode::Mirrored;
    recalculate_positions(&mut config);
    assert_eq!(config.displays[0].position, (0, 0));
    assert_eq!(config.displays[1].position, (0, 0));
}

#[test]
fn test_display_detection_fallback() {
    let _guard = BESOS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("BESOS_VIRTUAL_DISPLAYS", "2");
    let config = detect_system_displays();
    std::env::remove_var("BESOS_VIRTUAL_DISPLAYS");
    assert_eq!(config.displays.len(), 2);
    assert_eq!(config.mode, DisplayLayoutMode::Expanded);
    assert_eq!(config.displays[0].name, "Virtual-1");
    assert_eq!(config.displays[1].name, "Virtual-2");
    assert!(config.displays[0].is_primary);
    assert!(!config.displays[1].is_primary);
    assert_eq!(config.displays[0].position, (0, 0));
    assert_eq!(config.displays[1].position, (1920, 0));
}

#[test]
fn test_scan_drm_sysfs_discovers_hdmi_and_interlaced_modes() {
    let tmp = std::env::temp_dir().join(format!("besos_drm_scan_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("card0-LVDS-1")).unwrap();
    std::fs::create_dir_all(tmp.join("card0-HDMI-A-1")).unwrap();
    std::fs::create_dir_all(tmp.join("card0-VGA-1")).unwrap();
    std::fs::create_dir_all(tmp.join("card1-HDMI-A-2")).unwrap();

    std::fs::write(tmp.join("card0-LVDS-1/status"), "connected\n").unwrap();
    std::fs::write(tmp.join("card0-LVDS-1/enabled"), "enabled\n").unwrap();
    std::fs::write(tmp.join("card0-LVDS-1/modes"), "1366x768\n1024x768\n").unwrap();

    std::fs::write(tmp.join("card0-HDMI-A-1/status"), "connected\n").unwrap();
    std::fs::write(tmp.join("card0-HDMI-A-1/enabled"), "disabled\n").unwrap();
    std::fs::write(
        tmp.join("card0-HDMI-A-1/modes"),
        "1920x1080\n1920x1080i\n1280x720@60\n",
    )
    .unwrap();

    std::fs::write(tmp.join("card0-VGA-1/status"), "disconnected\n").unwrap();
    std::fs::write(tmp.join("card0-VGA-1/enabled"), "disabled\n").unwrap();

    std::fs::write(tmp.join("card1-HDMI-A-2/status"), "unknown\n").unwrap();
    std::fs::write(tmp.join("card1-HDMI-A-2/enabled"), "enabled\n").unwrap();
    std::fs::write(tmp.join("card1-HDMI-A-2/modes"), "1600x900\n").unwrap();

    let found = scan_drm_sysfs_dir(&tmp);
    assert_eq!(found.len(), 3);
    let hdmi1 = found.iter().find(|d| d.name == "HDMI-A-1").expect("HDMI-A-1 detected");
    assert_eq!(hdmi1.resolution, (1920, 1080));
    assert!(hdmi1.available_resolutions.contains(&(1920, 1080)));
    assert!(hdmi1.available_resolutions.contains(&(1280, 720)));
    assert!(!found.iter().any(|d| d.name == "VGA-1"));
    assert!(found.iter().any(|d| d.name == "HDMI-A-2"));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_live_weston_hdmi_discovery_promotes_single_mode_and_modes_per_monitor() {
    use dragon_common::display_ipc::{
        serialize_live_displays, LiveDisplayHead, LiveDisplayMode,
    };
    let _guard = BESOS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = std::env::temp_dir().join(format!("besos_live_hdmi_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let state_path = tmp.join("displays-state.tsv");
    std::env::set_var("BESOS_CONFIG_DIR", &tmp);
    std::env::set_var("BESOS_DISPLAYS_STATE_PATH", &state_path);

    let prev_single = DisplayConfig {
        mode: DisplayLayoutMode::Single,
        primary: "LVDS-1".to_string(),
        displays: vec![],
    };
    save_display_config(&prev_single).unwrap();

    let heads = vec![
        LiveDisplayHead {
            name: "LVDS-1".to_string(),
            connected: true,
            enabled: true,
            output_name: "LVDS-1".to_string(),
            x: 0,
            y: 0,
            width: 1366,
            height: 768,
            logical_width: 1366,
            logical_height: 768,
            refresh_mhz: 60000,
            scale: 1,
            transform: 0,
            make: "AUO".to_string(),
            model: "Latitude LCD".to_string(),
            modes: vec![
                LiveDisplayMode { width: 1366, height: 768, refresh_mhz: 60000 },
                LiveDisplayMode { width: 1024, height: 768, refresh_mhz: 60000 },
            ],
        },
        LiveDisplayHead {
            name: "HDMI-A-1".to_string(),
            connected: true,
            enabled: true,
            output_name: "HDMI-A-1".to_string(),
            x: 1366,
            y: 0,
            width: 1920,
            height: 1080,
            logical_width: 1920,
            logical_height: 1080,
            refresh_mhz: 75000,
            scale: 1,
            transform: 0,
            make: "DEL".to_string(),
            model: "DELL P2419H".to_string(),
            modes: vec![
                LiveDisplayMode { width: 1920, height: 1080, refresh_mhz: 75000 },
                LiveDisplayMode { width: 1920, height: 1080, refresh_mhz: 60000 },
                LiveDisplayMode { width: 1280, height: 720, refresh_mhz: 60000 },
            ],
        },
    ];
    std::fs::write(&state_path, serialize_live_displays(&heads)).unwrap();

    let cfg = detect_system_displays();
    assert!(cfg.displays.iter().any(|d| d.name == "LVDS-1"));
    assert!(cfg.displays.iter().any(|d| d.name == "HDMI-A-1"));
    assert_eq!(cfg.mode, DisplayLayoutMode::Expanded);

    let hdmi = cfg.displays.iter().find(|d| d.name == "HDMI-A-1").unwrap();
    assert_eq!(hdmi.make_model, "DELL P2419H");
    assert_eq!(refresh_rates_for_resolution(hdmi, 1920, 1080), vec![75, 60]);
    assert_eq!(resolutions_for_display(hdmi), vec![(1920, 1080), (1280, 720)]);

    std::env::remove_var("BESOS_DISPLAYS_STATE_PATH");
    std::env::remove_var("BESOS_CONFIG_DIR");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_weston_ini_sync_and_gtk_dpi_and_effective_logical_size() {
    let tmp = std::env::temp_dir().join(format!("besos_weston_ini_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let ini_path = tmp.join("weston.ini");
    std::fs::write(&ini_path, "[core]\nshell=desktop-shell.so\n").unwrap();

    let mut d = sample_display("eDP-1", true, (1920, 1080), (0, 0));
    d.rotation = DisplayRotation::Clockwise90;
    d.scale = 2.0;
    let mut cfg = DisplayConfig {
        mode: DisplayLayoutMode::Expanded,
        primary: "eDP-1".to_string(),
        displays: vec![d],
    };

    assert_eq!(effective_logical_size(&cfg.displays[0]), (540, 960));

    sync_weston_ini_outputs(&ini_path, &cfg);
    sync_weston_ini_outputs(&ini_path, &cfg);
    let content = std::fs::read_to_string(&ini_path).unwrap();
    assert!(content.contains("shell=desktop-shell.so"));
    assert_eq!(content.matches("# BEGIN BESOS MANAGED DISPLAYS").count(), 1);
    assert!(content.contains("name=eDP-1"));
    assert!(content.contains("mode=1920x1080@60"));
    assert!(content.contains("transform=rotate-270"));
    assert!(content.contains("scale=2"));

    cfg.displays[0].enabled = false;
    sync_weston_ini_outputs(&ini_path, &cfg);
    let content2 = std::fs::read_to_string(&ini_path).unwrap();
    assert!(content2.contains("mode=off"));

    let gtk_ini = tmp.join("settings.ini");
    std::fs::write(&gtk_ini, "[Settings]\ngtk-theme-name=Adwaita\n").unwrap();
    update_gtk_xft_dpi(&gtk_ini, 147456);
    update_gtk_xft_dpi(&gtk_ini, 98304);
    let gtk_text = std::fs::read_to_string(&gtk_ini).unwrap();
    assert!(gtk_text.contains("gtk-theme-name=Adwaita"));
    assert_eq!(gtk_text.matches("gtk-xft-dpi=").count(), 1);
    assert!(gtk_text.contains("gtk-xft-dpi=98304"));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_merge_saved_displays_into_live_restores_settings_and_keeps_one_active() {
    let mut d0 = sample_display("eDP-1", true, (1920, 1080), (0, 0));
    d0.available_resolutions = vec![(1920, 1080), (1280, 720)];
    d0.available_modes = vec![(1920, 1080, 60), (1280, 720, 60)];

    let mut d1 = sample_display("HDMI-A-1", false, (1920, 1080), (1920, 0));
    d1.available_resolutions = vec![(1920, 1080), (1024, 768)];
    d1.available_refresh_rates = vec![75, 60];
    d1.available_modes = vec![(1920, 1080, 75), (1920, 1080, 60), (1024, 768, 60)];

    let live = DisplayConfig {
        mode: DisplayLayoutMode::Expanded,
        primary: "eDP-1".to_string(),
        displays: vec![d0, d1],
    };

    let mut saved = live.clone();
    saved.primary = "HDMI-A-1".to_string();
    saved.displays[0].resolution = (1280, 720);
    saved.displays[0].scale = 1.5;
    saved.displays[1].is_primary = true;
    saved.displays[1].refresh_rate = 75;
    saved.displays[1].rotation = DisplayRotation::Clockwise90;

    let merged = merge_saved_displays_into_live(&live, &saved);
    assert_eq!(merged.primary, "HDMI-A-1");
    assert_eq!(merged.displays[0].resolution, (1280, 720));
    assert!((merged.displays[0].scale - 1.5).abs() < 0.01);
    assert_eq!(merged.displays[1].refresh_rate, 75);
    assert_eq!(merged.displays[1].rotation, DisplayRotation::Clockwise90);

    let mut all_off = saved.clone();
    for d in &mut all_off.displays {
        d.enabled = false;
    }
    let safe = merge_saved_displays_into_live(&live, &all_off);
    assert!(safe.displays.iter().any(|d| d.enabled));
}
