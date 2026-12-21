//! Dragon Panel RON configuration generator.

use std::fmt::Write;
use crate::taskbar_config::model::{ScreenBorder, TaskbarConfig, TaskbarMode};

const BAR_APPLETS: &str = r#"        // Start Menu (Rollout Window) & Morphing Workspace Pills
        (
            name: "com.system76.CosmicAppletWorkspaces",
            anchor: Start,
        ),
        (
            name: "com.system76.CosmicAppletApplications",
            anchor: Start,
        ),
        // Active Running Windows & Pinned Applications
        (
            name: "com.system76.CosmicAppletAppList",
            anchor: Start,
        ),
        // Battery, Network, Status Indicators & Tray Clock
        (
            name: "com.system76.CosmicAppletNetwork",
            anchor: End,
        ),
        (
            name: "com.system76.CosmicAppletBattery",
            anchor: End,
        ),
        (
            name: "com.system76.CosmicAppletStatusArea",
            anchor: End,
        ),
        (
            name: "com.system76.CosmicAppletTime",
            anchor: End,
        ),
        (
            name: "com.system76.CosmicAppletPower",
            anchor: End,
        ),"#;

const DOCK_APPLETS: &str = r#"        // Centered Dock Applications Island (Launch opens App Grid Window)
        (
            name: "com.system76.CosmicAppletApplications",
            anchor: Center,
        ),
        (
            name: "com.system76.CosmicAppletAppList",
            anchor: Center,
        ),
        (
            name: "com.system76.CosmicAppletWorkspaces",
            anchor: Center,
        ),"#;

/// Generates valid Rusty Object Notation (RON) text consumed by the desktop panel daemon.
pub fn generate_bes_panel_ron(config: &TaskbarConfig) -> String {
    let position_str = match config.position {
        ScreenBorder::Bottom => "Bottom",
        ScreenBorder::Top => "Top",
        ScreenBorder::Left => "Left",
        ScreenBorder::Right => "Right",
    };

    let autohide_field = if config.auto_hide {
        "    autohide: Some(Auto),\n"
    } else {
        "    autohide: None,\n"
    };

    let (expand_to_edges, corner_radius, size, icon_size, status_placement, applets_content) =
        match config.mode {
            TaskbarMode::FloatingBar => (
                config.expand_to_edges,
                if config.corner_radius == 0 { 14 } else { config.corner_radius },
                config.size,
                config.icon_size,
                "End",
                BAR_APPLETS,
            ),
            TaskbarMode::Taskbar => (
                config.expand_to_edges,
                config.corner_radius,
                config.size,
                config.icon_size,
                "End",
                BAR_APPLETS,
            ),
            TaskbarMode::Dock => (
                config.expand_to_edges,
                if config.corner_radius == 0 { 18 } else { config.corner_radius },
                config.size,
                config.icon_size,
                "TopRightTransparent",
                DOCK_APPLETS,
            ),
        };

    let mut out = String::with_capacity(1280);
    let _ = write!(
        out,
        r#"// Dragon Panel Configuration ({})
// Mode: {:?}, Position: {}, Size: {} ({}px / {}px icons), AutoHide: {}

(
    position: {},
    size: {},
    icon_size: {},
    status_panel: "{}",
    expand_to_edges: {},
    opacity: {:.2},
    corner_radius: {},
    border_size: 1,
{}
    applets: [
{}
    ],
)
"#,
        config.mode,
        config.mode,
        position_str,
        config.panel_size,
        size,
        icon_size,
        config.auto_hide,
        position_str,
        size,
        icon_size,
        status_placement,
        expand_to_edges,
        config.opacity,
        corner_radius,
        autohide_field,
        applets_content,
    );
    out
}
