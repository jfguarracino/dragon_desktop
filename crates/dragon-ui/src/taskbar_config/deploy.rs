//! ==============================================================================
//! BesOS Shell Layout Deployment & Export Routines (`deploy.rs`)
//! ==============================================================================
//!
//! Handles deployment of the 5 canonical layout files directly into the active
//! desktop shell configuration directory, and template export for static profiles.
//! ==============================================================================

use std::fs;
use std::path::Path;

use crate::taskbar_config::model::TaskbarConfig;
use crate::taskbar_config::panel::generate_bes_panel_ron;
use crate::taskbar_config::shell::{
    generate_bes_pinned_apps_ron, generate_bes_shortcuts_ron,
    generate_bes_window_controls_ron, generate_bes_workspaces_ron,
};

/// Deploys all desktop shell layout manifests to the target desktop configuration directory.
pub fn deploy_bes_shell_layout(target_bes_dir: &Path, config: &TaskbarConfig) -> std::io::Result<()> {
    // 1. Panel Layout
    let panel_dir = target_bes_dir.join("com.system76.CosmicPanel").join("v1");
    fs::create_dir_all(&panel_dir)?;
    fs::write(panel_dir.join("panel"), generate_bes_panel_ron(config))?;

    // 2. Shortcuts
    let shortcuts_dir = target_bes_dir.join("com.system76.CosmicShortcuts").join("v1");
    fs::create_dir_all(&shortcuts_dir)?;
    fs::write(shortcuts_dir.join("custom"), generate_bes_shortcuts_ron())?;

    // 3. Pinned Apps
    let app_list_dir = target_bes_dir.join("com.system76.CosmicAppList").join("v1");
    fs::create_dir_all(&app_list_dir)?;
    fs::write(app_list_dir.join("favorites"), generate_bes_pinned_apps_ron())?;

    // 4. Workspaces
    let workspaces_dir = target_bes_dir.join("com.system76.CosmicWorkspaces").join("v1");
    fs::create_dir_all(&workspaces_dir)?;
    fs::write(workspaces_dir.join("workspaces"), generate_bes_workspaces_ron())?;

    // 5. Window Controls
    let comp_dir = target_bes_dir.join("com.system76.CosmicComp").join("v1");
    fs::create_dir_all(&comp_dir)?;
    fs::write(comp_dir.join("window-controls"), generate_bes_window_controls_ron())?;

    Ok(())
}

/// Exports all canonical desktop shell layout templates into the specified layout directory.
pub fn export_bes_shell_templates(layout_dir: &Path, config: &TaskbarConfig) -> std::io::Result<()> {
    fs::create_dir_all(layout_dir)?;
    fs::write(layout_dir.join("panel.ron"), generate_bes_panel_ron(config))?;
    fs::write(layout_dir.join("shortcuts.ron"), generate_bes_shortcuts_ron())?;
    fs::write(layout_dir.join("pinned-apps.ron"), generate_bes_pinned_apps_ron())?;
    fs::write(layout_dir.join("workspaces.ron"), generate_bes_workspaces_ron())?;
    fs::write(layout_dir.join("window-controls.ron"), generate_bes_window_controls_ron())?;
    Ok(())
}
