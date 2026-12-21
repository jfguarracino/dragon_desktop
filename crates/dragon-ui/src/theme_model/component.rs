//! ==============================================================================
//! BesOS Desktop Visual Component Identifiers (`component.rs`)
//! ==============================================================================
//!
//! Enumerates individual configurable visual components of the BesOS desktop.
//! ==============================================================================

use serde::{Deserialize, Serialize};

/// Identifies individual configurable visual components of the BesOS desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComponentType {
    /// Window titlebars, frames, and background application canvas.
    Window,
    /// Bottom taskbar dock, running window tabs, and system tray background.
    Taskbar,
    /// Start Menu flyout canvas and active category highlight panels.
    Menu,
    /// Command terminal emulator background (strictly 100% solid flat opaque).
    Terminal,
    /// Primary accent color applied to active buttons, focus outlines, and badges.
    Accent,
}

impl ComponentType {
    /// Returns a slice containing all five configurable desktop component types.
    pub fn all() -> &'static [ComponentType] {
        &[
            ComponentType::Window,
            ComponentType::Taskbar,
            ComponentType::Menu,
            ComponentType::Terminal,
            ComponentType::Accent,
        ]
    }

    /// User-friendly label displayed in the Themes Studio interface.
    pub fn display_name(&self) -> &'static str {
        match self {
            ComponentType::Window => "Windows",
            ComponentType::Taskbar => "Taskbar",
            ComponentType::Menu => "Start Menu",
            ComponentType::Terminal => "Terminal",
            ComponentType::Accent => "Accent Color",
        }
    }

    /// Detailed description explaining which desktop widgets are affected by this component.
    pub fn description(&self) -> &'static str {
        match self {
            ComponentType::Window => "Window frames, titlebars, and background canvas",
            ComponentType::Taskbar => "Bottom taskbar dock, running tasks, and panel background",
            ComponentType::Menu => "Start menu flyout canvas and active selection highlight",
            ComponentType::Terminal => "Command terminal canvas (strictly 100% solid flat opaque)",
            ComponentType::Accent => "Buttons, active tab highlights, focus rings, and badges",
        }
    }

    /// Case-insensitive parser resolving human input strings to component enum variants.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "window" | "windows" | "win" => Some(ComponentType::Window),
            "taskbar" | "panel" | "bar" => Some(ComponentType::Taskbar),
            "menu" | "start" | "startmenu" | "start-menu" => Some(ComponentType::Menu),
            "terminal" | "term" | "console" => Some(ComponentType::Terminal),
            "accent" | "highlight" | "primary" => Some(ComponentType::Accent),
            _ => None,
        }
    }
}
