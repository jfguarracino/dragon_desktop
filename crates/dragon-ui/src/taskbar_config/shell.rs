//! ==============================================================================
//! BesOS Desktop Shell Layout Manifest Generators (`shell.rs`)
//! ==============================================================================
//!
//! Generates canonical Rusty Object Notation (RON) manifests for keyboard
//! accelerators, pinned application launcher favorites, dedicated workspaces,
//! and squircle window button geometry.
//! ==============================================================================

/// Returns the canonical keyboard shortcuts RON string.
///
/// Configures muscle-memory desktop shortcuts:
/// - `Super`: Start menu launcher toggle
/// - `Super+e`: Aronnax file manager
/// - `Super+d`: Show desktop
/// - `Super+l`: Lock screen
/// - `Alt+Tab`: Task switcher
/// - `Ctrl+Shift+Escape`: Task manager
/// - `Ctrl+Alt+Left/Right/Up`: Workspace navigation
pub fn generate_bes_shortcuts_ron() -> &'static str {
    r#"// ==============================================================================
// BesOS Keyboard Shortcuts Configuration
// ==============================================================================
// Windows-Switcher Muscle-Memory Accelerators:
// Super: Start Menu | Super+E: Aronnax Files | Super+D: Show Desktop
// Alt+Tab: Window Switcher | Ctrl+Shift+Esc: Task Manager
// ==============================================================================

{
    "Super": "bes-launcher.toggle",
    "Super+Space": "bes-launcher.toggle",
    "Ctrl+Escape": "bes-launcher.toggle",
    "Alt+F1": "bes-launcher.toggle",
    "Super+e": "aronnax",
    "Ctrl+Alt+e": "aronnax",
    "Super+d": "bes-workspaces.toggle-show-desktop",
    "Ctrl+Alt+d": "bes-workspaces.toggle-show-desktop",
    "Super+l": "bes-session-lock",
    "Ctrl+Alt+l": "bes-session-lock",
    "Alt+Tab": "bes-comp.cycle-windows",
    "Alt+Shift+Tab": "bes-comp.cycle-windows-backward",
    "Alt+Escape": "bes-comp.cycle-windows",
    "Alt+Shift+Escape": "bes-comp.cycle-windows-backward",
    "Ctrl+Alt+Tab": "bes-comp.cycle-windows",
    "Ctrl+Alt+Shift+Tab": "bes-comp.cycle-windows-backward",
    "Alt+F4": "bes-comp.close-window",
    "Super+q": "bes-comp.close-window",
    "Super+m": "bes-comp.toggle-maximize",
    "Alt+F10": "bes-comp.toggle-maximize",
    "Alt+F9": "bes-comp.minimize-window",
    "Ctrl+Shift+Escape": "bes-system-monitor",
    "Ctrl+Alt+Delete": "bes-power --toggle",
    "Ctrl+Alt+Left": "bes-workspaces.switch-to-previous",
    "Ctrl+Alt+Right": "bes-workspaces.switch-to-next",
    "Ctrl+Alt+Up": "bes-workspaces.toggle-overview",
    "Ctrl+Alt+Down": "bes-workspaces.close-overview",
    "Ctrl+Alt+1": "bes-workspaces.switch-to-1",
    "Ctrl+Alt+2": "bes-workspaces.switch-to-2",
    "Ctrl+Alt+3": "bes-workspaces.switch-to-3",
    "Ctrl+Alt+4": "bes-workspaces.switch-to-4",
    "Super+Shift+Left": "bes-workspaces.move-window-previous",
    "Super+Shift+Right": "bes-workspaces.move-window-next",
    "Super+Left": "bes-comp.step-anchor-left",
    "Super+Right": "bes-comp.step-anchor-right",
    "Super+Up": "bes-comp.step-anchor-up",
    "Super+Down": "bes-comp.step-anchor-down",
    "Super+Alt+Left": "bes-tile anchor left",
    "Super+Alt+Right": "bes-tile anchor right",
    "Super+Alt+Up": "bes-tile anchor top",
    "Super+Alt+Down": "bes-tile anchor bottom",
    "Super+Alt+1": "bes-tile anchor top-left",
    "Super+Alt+2": "bes-tile anchor top-right",
    "Super+Alt+3": "bes-tile anchor bottom-left",
    "Super+Alt+4": "bes-tile anchor bottom-right",
    "Super+Alt+0": "bes-tile float",
    "Super+BackSpace": "bes-tile float",
    "Super+g": "bes-tile tile-all",
    "Super+Shift+t": "bes-tile auto toggle",
    "Super+t": "bes-terminal",
    "Ctrl+Alt+t": "bes-terminal",
    "Print": "bes-screenshot",
}
"#
}

/// Returns the canonical pinned taskbar essentials RON string.
///
/// Features Bes Store, Aronnax file manager, and solid opaque Terminal.
/// Note: Third-party browsers (Firefox, Chrome) and legacy file managers are omitted.
pub fn generate_bes_pinned_apps_ron() -> &'static str {
    r#"// ==============================================================================
// BesOS Taskbar Pinned Applications Configuration
// ==============================================================================
// Default pinned essentials:
// 1. Bes Store (bes-store.desktop)
// 2. Aronnax File Manager (aronnax.desktop)
// 3. Command Terminal (bes-terminal.desktop)
// ==============================================================================

[
    "bes-store.desktop",
    "aronnax.desktop",
    "bes-terminal.desktop",
]
"#
}

/// Returns the canonical workspaces configuration RON string.
///
/// Declares exactly four (4) dedicated virtual workspaces by default.
pub fn generate_bes_workspaces_ron() -> &'static str {
    r#"// ==============================================================================
// BesOS Virtual Workspaces Configuration
// ==============================================================================
// Allocates four (4) dedicated virtual desktop workspaces by default.
// Matches the intuitive multi-tasking workflow expected by desktop users.
// ==============================================================================

(
    num_workspaces: 4,
    workspace_names: [
        "Desktop 1",
        "Desktop 2",
        "Desktop 3",
        "Desktop 4",
    ],
    display_mode: OutputIndependent,
    overview_on_empty: false,
)
"#
}

/// Returns the canonical window controls configuration RON string.
///
/// Places controls in top-right with Minimize, Maximize, Close order,
/// squircle geometry, and dynamic restore states.
pub fn generate_bes_window_controls_ron() -> &'static str {
    r#"// ==============================================================================
// BesOS Window Controls Configuration
// ==============================================================================
// Top-right squircle window buttons (:minimize,maximize,close)
// with dynamic restore state matching standard desktop conventions.
// ==============================================================================

(
    placement: Right,
    order: [Minimize, Maximize, Close],
    shape: Squircle,
    corner_radius: 7,
    button_spacing: 6,
    dynamic_maximize_restore: true,
)
"#
}
