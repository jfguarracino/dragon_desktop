//! ==============================================================================
//! BesOS Desktop Tools Library (`bes-desktop-tools`)
//! ==============================================================================
//!
//! Architectural Role:
//! Shared internal library providing core data structures, color science algorithms,
//! configuration serialization models, and direct GTK3 C-ABI foreign function
//! interfaces for all native BesOS desktop utility applets.
//!
//! Submodule Architecture:
//! - [`color`]: High-speed, zero-allocation hex/RGB color parsing, formatting,
//!   and ITU-R BT.601 perceptual luminance contrast calculation.
//! - [`gtk_sys`]: Lightweight, direct C-ABI foreign function declarations for GTK 3
//!   and GLib, eliminating heavy third-party crate compile overhead.
//! - [`taskbar_config`]: Panel geometry definitions (borders, dimensions, autohide),
//!   appearance modes (Windows-style Taskbar vs macOS-style Dock), and BesOS desktop shell RON generator.
//! - [`theme_model`]: Desktop palette tokens, custom theme data models, 100% opaque
//!   terminal invariant enforcement, and multi-monitor display layout models.
//!
//! ==============================================================================

pub mod color;
pub mod gtk_sys;
pub mod power_ui;
pub mod system_status;
pub mod taskbar_config;
pub mod theme_model;
