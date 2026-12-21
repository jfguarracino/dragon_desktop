//! Shared BesOS Folder & Aronnax Icon Color Preferences (`~/.config/aronnax/preferences.toml`).
//!
//! Keeps Aronnax, `libbesos-desktop-icons.so` (desktop folders, taskbar/dock, start menu,
//! context menus), GTK desktop tools (`bes-taskbar`, `bes-start-menu`, `bes-theme-manager`),
//! and user XDG/BesOS SVG icon overrides synchronized around the user's chosen gradient palette.

mod palette;
mod svg;
mod sync;
#[cfg(test)]
mod tests;

pub use palette::*;
pub use svg::*;
pub use sync::*;
