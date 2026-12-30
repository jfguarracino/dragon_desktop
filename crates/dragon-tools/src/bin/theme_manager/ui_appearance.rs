//! BesOS **Appearance** window facade (Light/Dark + Solid/Glass switches, image file browser,
//! preview-only selection, and `Cancel` / `Apply` / `Save` workflow).

#[path = "ui_appearance/browser.rs"]
mod browser;
#[path = "ui_appearance/callbacks.rs"]
mod callbacks;
#[path = "ui_appearance/color_dialog.rs"]
mod color_dialog;
#[path = "ui_appearance/css.rs"]
mod css;
#[path = "ui_appearance/model.rs"]
mod model;
#[path = "ui_appearance/window.rs"]
mod window;

#[cfg(test)]
pub(crate) use css::build_appearance_css;
#[cfg(test)]
pub use model::*;
pub use window::run_appearance_gui;
