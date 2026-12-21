//! Shared Window Anchoring, Edge/Corner Snap Detection, Multi-Window Tiling Geometry,
//! Workspace/Switcher State Snapshots, and Compositor WM IPC.

mod geometry;
mod ipc;
#[cfg(test)]
mod tests;
mod tiling;
mod workspaces;

pub use geometry::*;
pub use ipc::*;
pub use tiling::*;
pub use workspaces::*;
