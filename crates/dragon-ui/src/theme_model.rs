//! ==============================================================================
//! BesOS Desktop Theme Specification & Data Models (`theme_model.rs`)
//! ==============================================================================
//!
//! Logical Subdivided Architecture:
//! - [`component`]: Visual component identifiers (`ComponentType`).
//! - [`theme`]: Theme data model (`BesTheme`), built-in presets, and slugification.
//! - [`generator`]: Theme TOML, background RON, and terminal profile RON generation.
//! - [`deploy`]: Live desktop theme deployment and canonical template export routines.
//!
//! ==============================================================================

pub mod component;
pub mod theme;
pub mod generator;
pub mod deploy;

#[cfg(test)]
mod tests;

pub use component::*;
pub use deploy::*;
pub use dragon_common::accent::{AccentColor, AccentPalette};
pub use generator::*;
pub use theme::*;
