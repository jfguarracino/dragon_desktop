//! Shared BesOS kernel status readers, canonical theme/taskbar/background
//! configuration I/O, unified GTK3/GTK4 stylesheet generation, and live Weston
//! compositor synchronization (`weston.ini` + `SIGUSR1`).

pub mod background;
pub mod gtk_css;
pub mod menu_css;
pub mod status;
pub mod theme_io;
pub mod weston;
pub mod widgets_css;

#[cfg(test)]
mod tests;

pub use background::*;
pub use gtk_css::*;
pub use menu_css::*;
pub use status::*;
pub use theme_io::*;
pub use weston::*;
pub use widgets_css::*;
