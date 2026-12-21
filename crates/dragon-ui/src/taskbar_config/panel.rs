//! ==============================================================================
//! BesOS Panel RON Generator (`panel.rs`)
//! ==============================================================================
//!
//! Generates valid Rusty Object Notation (RON) text consumed by the desktop panel daemon.
//! Maps panel borders, applets, autohide stanza, and dimensions.
//! ==============================================================================

use std::fmt::Write;
use crate::taskbar_config::model::{ScreenBorder, TaskbarConfig, TaskbarMode};

/// Generates valid Rusty Object Notation (RON) text consumed by the desktop panel daemon.
///
/// Algorithmic Flow:
/// 1. Maps screen border to position enum strings (`Bottom`, `Top`, `Left`, `Right`).
/// 2. Configures auto-hide stanza (`Some(Auto)` vs `None`).
/// 3. Selects applet anchors:
///    - For Taskbar: Splits applets between `Start` (Start menu, Workspaces, Running apps)
///      and `End` (Status tray, Clock, Power menu).
///    - For Dock: Unifies all applet widgets under `Center` anchor to form a floating island.
/// 4. Interpolates geometry parameters (size, expand_to_edges, corner_radius, opacity).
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

    let (expand_to_edges, corner_radius, size, icon_size, status_placement, applets_content) = match config.mode {
        TaskbarMode::Taskbar => (
            config.expand_to_edges,
            config.corner_radius,
            config.size,
            config.icon_size,
            "End",
            r#"        // Start Menu (Rollout Window) & Workspaces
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
        ),"#,
        ),
        TaskbarMode::Dock => (
            config.expand_to_edges,
            if config.corner_radius == 0 { 18 } else { config.corner_radius },
            config.size,
            config.icon_size,
            "TopRightTransparent",
            r#"        // Centered Dock Applications Island (Launch opens App Grid Window)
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
        ),"#,
        ),
    };

    let mut out = String::with_capacity(1280);
    let _ = write!(
        out,
        r#"// ==============================================================================
// BesOS {} Configuration (BesOS Panel)
// Mode: {:?}, Position: {}, Size: {} ({}px / {}px icons), AutoHide: {}
// ==============================================================================

(
    // 1. Placement: Screen Border
    position: {},

    // 2. Sizing: Height or Width in Pixels ({})
    size: {},
    icon_size: {},
    status_panel: "{}",

    // 3. Spacing and Geometry
    expand_to_edges: {},
    opacity: {:.2},
    corner_radius: {},
    border_size: 1,

    // 4. Autohide Behavior
{}
    // 5. Applets Organization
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
        config.panel_size,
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
