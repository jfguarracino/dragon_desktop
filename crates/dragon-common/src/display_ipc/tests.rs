use super::*;

#[test]
fn test_live_displays_tsv_roundtrip() {
    let heads = vec![
        LiveDisplayHead {
            name: "eDP-1".to_string(),
            connected: true,
            enabled: true,
            output_name: "eDP-1".to_string(),
            x: 0,
            y: 0,
            width: 1366,
            height: 768,
            logical_width: 1366,
            logical_height: 768,
            refresh_mhz: 60004,
            scale: 1,
            transform: 0,
            make: "AUO".to_string(),
            model: "Latitude Panel".to_string(),
            modes: vec![
                LiveDisplayMode { width: 1366, height: 768, refresh_mhz: 60004 },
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
            logical_width: 1080,
            logical_height: 1920,
            refresh_mhz: 59940,
            scale: 1,
            transform: 1,
            make: "DEL".to_string(),
            model: "DELL U2415".to_string(),
            modes: vec![
                LiveDisplayMode { width: 1920, height: 1080, refresh_mhz: 60000 },
                LiveDisplayMode { width: 1920, height: 1080, refresh_mhz: 59940 },
            ],
        },
    ];

    let raw = serialize_live_displays(&heads);
    let parsed = parse_live_displays(&raw);
    assert_eq!(parsed, heads);
    assert_eq!(parsed[0].modes[0].refresh_hz(), 60);
    assert_eq!(parsed[1].modes[1].refresh_hz(), 60);
}

#[test]
fn test_display_apply_plan_roundtrip() {
    let plan = DisplayApplyPlan {
        mode: "expanded".to_string(),
        primary: "eDP-1".to_string(),
        outputs: vec![
            DisplayApplyTarget {
                name: "eDP-1".to_string(),
                enabled: true,
                is_primary: true,
                width: 1366,
                height: 768,
                refresh_hz: 60,
                transform: 0,
                scale_pct: 125,
                x: 0,
                y: 0,
            },
            DisplayApplyTarget {
                name: "HDMI-A-1".to_string(),
                enabled: true,
                is_primary: false,
                width: 1920,
                height: 1080,
                refresh_hz: 60,
                transform: 1,
                scale_pct: 100,
                x: 1366,
                y: 0,
            },
        ],
    };
    let raw = serialize_display_apply_plan(&plan);
    let parsed = parse_display_apply_plan(&raw).expect("plan should parse");
    assert_eq!(parsed, plan);
}

#[test]
fn test_ui_scale_component_resolution() {
    assert_eq!(resolve_ui_scale_components(1.0), (1, 98304, 1.0));
    assert_eq!(resolve_ui_scale_components(1.25), (1, 122880, 1.25));
    assert_eq!(resolve_ui_scale_components(1.5), (1, 147456, 1.5));
    assert_eq!(resolve_ui_scale_components(1.75), (1, 172032, 1.75));
    // 200% uses native Weston 2x output scale without double-scaling GTK or shell
    assert_eq!(resolve_ui_scale_components(2.0), (2, 98304, 1.0));
}
