//! Display Settings GTK UI state, monitor preview cards, and topology/revert callbacks.

#[path = "ui_display/callbacks.rs"]
mod callbacks;
#[path = "ui_display/state.rs"]
mod state;

pub(crate) use callbacks::*;
pub(crate) use state::*;
