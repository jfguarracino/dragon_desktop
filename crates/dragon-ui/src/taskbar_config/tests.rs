//! ==============================================================================
//! Unit Tests for BesOS Taskbar Configuration & Shell Layout
//! ==============================================================================

use crate::taskbar_config::deploy::deploy_bes_shell_layout;
use crate::taskbar_config::model::TaskbarConfig;
use crate::taskbar_config::shell::{
    generate_bes_pinned_apps_ron, generate_bes_shortcuts_ron,
    generate_bes_window_controls_ron, generate_bes_workspaces_ron,
};

#[test]
fn test_bes_shortcuts_ron_contains_aronnax() {
    let shortcuts = generate_bes_shortcuts_ron();
    assert!(shortcuts.contains("\"Super+e\": \"aronnax\""));
    assert!(shortcuts.contains("\"Ctrl+Alt+e\": \"aronnax\""));
    assert!(shortcuts.contains("\"Super\": \"bes-launcher.toggle\""));
    assert!(shortcuts.contains("\"Ctrl+Escape\": \"bes-launcher.toggle\""));
    assert!(shortcuts.contains("\"Alt+F1\": \"bes-launcher.toggle\""));
    assert!(shortcuts.contains("\"Alt+Tab\": \"bes-comp.cycle-windows\""));
    assert!(shortcuts.contains("\"Alt+Escape\": \"bes-comp.cycle-windows\""));
    assert!(shortcuts.contains("\"Alt+F9\": \"bes-comp.minimize-window\""));
    assert!(shortcuts.contains("\"Alt+F10\": \"bes-comp.toggle-maximize\""));
    assert!(shortcuts.contains("\"Ctrl+Shift+Escape\": \"bes-system-monitor\""));
}

#[test]
fn test_bes_pinned_apps_ron_replaces_cosmic_files() {
    let pinned = generate_bes_pinned_apps_ron();
    assert!(pinned.contains("\"aronnax.desktop\""));
    assert!(pinned.contains("\"bes-store.desktop\""));
    assert!(pinned.contains("\"bes-terminal.desktop\""));
    assert!(!pinned.contains("cosmic"));
}

#[test]
fn test_bes_workspaces_ron_has_four_desktops() {
    let workspaces = generate_bes_workspaces_ron();
    assert!(workspaces.contains("num_workspaces: 4"));
    assert!(workspaces.contains("\"Desktop 1\""));
    assert!(workspaces.contains("\"Desktop 4\""));
}

#[test]
fn test_bes_window_controls_ron_squircle() {
    let controls = generate_bes_window_controls_ron();
    assert!(controls.contains("placement: Right"));
    assert!(controls.contains("order: [Minimize, Maximize, Close]"));
    assert!(controls.contains("shape: Squircle"));
    assert!(controls.contains("dynamic_maximize_restore: true"));
}

#[test]
fn test_deploy_bes_shell_layout_in_temp_dir() {
    let temp_dir = std::env::temp_dir().join(format!("test-bes-shell-{}", std::process::id()));
    let config = TaskbarConfig::default();
    deploy_bes_shell_layout(&temp_dir, &config).expect("deploy must succeed");

    assert!(temp_dir.join("com.system76.CosmicPanel/v1/panel").exists());
    assert!(temp_dir.join("com.system76.CosmicShortcuts/v1/custom").exists());
    assert!(temp_dir.join("com.system76.CosmicAppList/v1/favorites").exists());
    assert!(temp_dir.join("com.system76.CosmicWorkspaces/v1/workspaces").exists());
    assert!(temp_dir.join("com.system76.CosmicComp/v1/window-controls").exists());

    let _ = std::fs::remove_dir_all(&temp_dir);
}
