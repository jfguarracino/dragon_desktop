//! Theme configuration, desktop synchronization, and independent background persistence.

#[path = "config/background.rs"]
mod background;
#[path = "config/storage.rs"]
mod storage;
#[path = "config/sync.rs"]
mod sync;

pub use background::*;
pub use storage::*;
pub use sync::*;
