//! GUI mode router and standalone Display Settings / CLI fallback facade.

#[path = "ui_window/cli_interactive.rs"]
mod cli_interactive;
#[path = "ui_window/display_window.rs"]
mod display_window;

use crate::cli::GuiMode;

pub(crate) use cli_interactive::run_cli_interactive;
pub use display_window::run_display_gui;

/// Launches either the **Appearance** window or the **Display Settings** window.
pub fn run_gui(mode: GuiMode) -> anyhow::Result<()> {
    match mode {
        GuiMode::Appearance => crate::ui_appearance::run_appearance_gui(),
        GuiMode::DisplaySettings => run_display_gui(),
    }
}
