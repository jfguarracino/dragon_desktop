//! Unit tests for `bes-taskbar`.

use dragon_ui::taskbar_config::{
    export_bes_shell_templates, generate_bes_panel_ron,
    PanelSize, ScreenBorder, TaskbarConfig, TaskbarMode,
};

#[test]
fn test_default_config() {
    let config = TaskbarConfig::default();
    assert_eq!(config.mode, TaskbarMode::FloatingBar);
    assert_eq!(config.position, ScreenBorder::Bottom);
    assert!(!config.auto_hide);
    assert_eq!(config.panel_size, PanelSize::Small);
    assert_eq!(config.size, 42);
    assert_eq!(config.icon_size, 28);
    assert_eq!(config.corner_radius, 14);
    assert!(config.expand_to_edges);
}

#[test]
fn test_mode_switching_presets() {
    let mut config = TaskbarConfig::default();
    config.set_mode(TaskbarMode::Dock);
    assert_eq!(config.mode, TaskbarMode::Dock);
    assert!(!config.expand_to_edges);
    assert_eq!(config.corner_radius, 18);
    assert_eq!(config.size, 48);
    assert_eq!(config.icon_size, 40);

    config.set_panel_size(PanelSize::Medium);
    assert_eq!(config.size, 72);
    assert_eq!(config.icon_size, 60);

    config.set_panel_size(PanelSize::Large);
    assert_eq!(config.size, 96);
    assert_eq!(config.icon_size, 80);

    config.set_mode(TaskbarMode::Taskbar);
    assert_eq!(config.mode, TaskbarMode::Taskbar);
    assert!(config.expand_to_edges);
    assert_eq!(config.corner_radius, 0);
    assert_eq!(config.size, 96);
    assert_eq!(config.icon_size, 80);

    config.set_mode(TaskbarMode::FloatingBar);
    assert_eq!(config.mode, TaskbarMode::FloatingBar);
    assert!(config.expand_to_edges);
    assert_eq!(config.corner_radius, 14);
    assert_eq!(config.size, 72);
    assert_eq!(config.icon_size, 52);
}

#[test]
fn test_bes_ron_generation_floating_and_taskbar_bottom() {
    let floating = TaskbarConfig::default();
    let ron_fl = generate_bes_panel_ron(&floating);
    assert!(ron_fl.contains("position: Bottom,"));
    assert!(ron_fl.contains("size: 42,"));
    assert!(ron_fl.contains("icon_size: 28,"));
    assert!(ron_fl.contains("status_panel: \"End\","));
    assert!(ron_fl.contains("expand_to_edges: true,"));
    assert!(ron_fl.contains("corner_radius: 14,"));
    assert!(ron_fl.contains("autohide: None,"));
    assert!(ron_fl.contains("anchor: Start,"));
    assert!(ron_fl.contains("anchor: End,"));

    let mut classic = TaskbarConfig::default();
    classic.set_mode(TaskbarMode::Taskbar);
    let ron_tb = generate_bes_panel_ron(&classic);
    assert!(ron_tb.contains("size: 48,"));
    assert!(ron_tb.contains("icon_size: 40,"));
    assert!(ron_tb.contains("corner_radius: 0,"));
}

#[test]
fn test_bes_ron_generation_dock_top_autohide() {
    let mut config = TaskbarConfig::default();
    config.set_mode(TaskbarMode::Dock);
    config.set_panel_size(PanelSize::Medium);
    config.position = ScreenBorder::Top;
    config.auto_hide = true;

    let ron = generate_bes_panel_ron(&config);

    assert!(ron.contains("position: Top,"));
    assert!(ron.contains("size: 72,"));
    assert!(ron.contains("icon_size: 60,"));
    assert!(ron.contains("status_panel: \"TopRightTransparent\","));
    assert!(ron.contains("expand_to_edges: false,"));
    assert!(ron.contains("corner_radius: 18,"));
    assert!(ron.contains("autohide: Some(Auto),"));
    assert!(ron.contains("anchor: Center,"));
}

#[test]
fn test_bes_ron_generation_all_borders() {
    let borders = [
        (ScreenBorder::Bottom, "position: Bottom,"),
        (ScreenBorder::Top, "position: Top,"),
        (ScreenBorder::Left, "position: Left,"),
        (ScreenBorder::Right, "position: Right,"),
    ];

    for (border, expected) in borders {
        let config = TaskbarConfig {
            position: border,
            ..Default::default()
        };
        let ron = generate_bes_panel_ron(&config);
        assert!(ron.contains(expected), "Missing expected border string: {}", expected);
    }
}

#[test]
fn test_toml_serialization_roundtrip() {
    let mut original = TaskbarConfig::default();
    original.set_mode(TaskbarMode::Dock);
    original.position = ScreenBorder::Left;
    original.auto_hide = true;

    let serialized = toml::to_string_pretty(&original).expect("TOML serialization failed");
    let deserialized: TaskbarConfig = toml::from_str(&serialized).expect("TOML deserialization failed");

    assert_eq!(original.mode, deserialized.mode);
    assert_eq!(original.position, deserialized.position);
    assert_eq!(original.auto_hide, deserialized.auto_hide);
    assert_eq!(original.size, deserialized.size);
    assert_eq!(original.corner_radius, deserialized.corner_radius);
    assert_eq!(original.expand_to_edges, deserialized.expand_to_edges);
}

#[test]
fn test_export_bes_shell_templates_generates_all_five_files() {
    let temp_dir = std::env::temp_dir().join(format!("besos_test_export_shell_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    let config = TaskbarConfig::default();
    export_bes_shell_templates(&temp_dir, &config).expect("export must succeed");
    assert!(temp_dir.join("panel.ron").exists());
    assert!(temp_dir.join("shortcuts.ron").exists());
    assert!(temp_dir.join("pinned-apps.ron").exists());
    assert!(temp_dir.join("workspaces.ron").exists());
    assert!(temp_dir.join("window-controls.ron").exists());
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_taskbar_session_preview_apply_and_cancel_revert() {
    let initial = TaskbarConfig::default();
    let mut session = crate::gui::TaskbarSession::new(initial.clone());
    assert!(!session.has_unapplied_changes());

    // Live-preview edits mark unapplied changes without mutating committed snapshot
    session.draft.set_mode(TaskbarMode::Dock);
    session.draft.position = ScreenBorder::Top;
    session.draft.set_panel_size(PanelSize::Medium);
    session.draft.auto_hide = true;
    assert!(session.has_unapplied_changes());
    assert_eq!(session.committed.mode, TaskbarMode::FloatingBar);
    assert_eq!(session.committed.position, ScreenBorder::Bottom);

    // Cancel reverts cleanly back to committed state
    let reverted = session.revert_to_committed();
    assert_eq!(reverted.mode, TaskbarMode::FloatingBar);
    assert_eq!(reverted.position, ScreenBorder::Bottom);
    assert!(!reverted.auto_hide);
    assert!(!session.has_unapplied_changes());

    // Apply promotes draft to committed; subsequent Cancel keeps applied changes
    session.draft.set_mode(TaskbarMode::Dock);
    session.draft.position = ScreenBorder::Left;
    session.mark_applied();
    assert!(!session.has_unapplied_changes());
    assert_eq!(session.committed.mode, TaskbarMode::Dock);
    assert_eq!(session.committed.position, ScreenBorder::Left);

    session.draft.position = ScreenBorder::Right;
    assert!(session.has_unapplied_changes());
    let reverted_after_apply = session.revert_to_committed();
    assert_eq!(reverted_after_apply.mode, TaskbarMode::Dock);
    assert_eq!(reverted_after_apply.position, ScreenBorder::Left);
}

#[test]
fn test_write_atomic_replaces_config_cleanly() {
    let tmp = std::env::temp_dir().join(format!("besos_atomic_cfg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let target = tmp.join("taskbar.toml");

    crate::config::write_atomic(&target, "mode = \"Taskbar\"\n").expect("first write");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "mode = \"Taskbar\"\n");

    crate::config::write_atomic(&target, "mode = \"Dock\"\n").expect("second write");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "mode = \"Dock\"\n");

    let _ = std::fs::remove_dir_all(&tmp);
}
