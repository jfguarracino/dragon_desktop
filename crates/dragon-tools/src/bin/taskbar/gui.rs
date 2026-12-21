//! GTK3 customization studio and standalone native bar facade for `bes-taskbar`.

#[path = "gui/callbacks.rs"]
mod callbacks;
#[path = "gui/css.rs"]
mod css;
#[path = "gui/native_bar.rs"]
mod native_bar;
#[path = "gui/state.rs"]
mod state;
#[path = "gui/window.rs"]
mod window;

pub use native_bar::launch_native_bar;
#[cfg(test)]
pub use state::TaskbarSession;
pub use window::launch_gui;
