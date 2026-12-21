//! Multi-monitor topology modeling, Weston/DRM discovery, and persistent display configuration.

#[path = "display/detect.rs"]
mod detect;
#[path = "display/model.rs"]
mod model;
#[path = "display/persist.rs"]
mod persist;

pub use detect::*;
pub use model::*;
pub use persist::*;
