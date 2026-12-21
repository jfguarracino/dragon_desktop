//! ==============================================================================
//! BesOS Taskbar & Dock Configuration Module (`taskbar_config.rs`)
//! ==============================================================================
//!
//! Logical Subdivided Architecture:
//! - [`model`]: Core data models (`TaskbarConfig`, `TaskbarMode`, `ScreenBorder`).
//! - [`panel`]: Panel geometry and RON text generation (`generate_bes_panel_ron`).
//! - [`shell`]: Shortcuts, pinned apps, workspaces, and window controls generators.
//! - [`deploy`]: Live desktop deployment and canonical template export routines.
//!
//! ==============================================================================

pub mod model;
pub mod panel;
pub mod shell;
pub mod deploy;

#[cfg(test)]
mod tests;

pub use model::*;
pub use panel::*;
pub use shell::*;
pub use deploy::*;
