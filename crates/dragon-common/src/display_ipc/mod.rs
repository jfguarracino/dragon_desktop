//! Shared Display Discovery & Live Compositor Reconfiguration IPC.
//!
//! Bridges Weston (`libbesos-wm.so`), BesOS Desktop Shell (`libbesos-desktop-icons.so`),
//! and the BesOS Display Settings frontend (`bes-display` / `bes-theme-manager`).
//!
//! Runtime state flows atomically through `$XDG_RUNTIME_DIR`:
//! - `besos-displays-state.tsv`: Live snapshot of every `weston_head` & `weston_output`
//! - `besos-display-apply.tsv`: Desired multi-monitor layout written before `display-apply`
//! - `besos-display-result.txt`: Confirmation status (`OK: ...` or `ERR: ...`) from `libbesos-wm.so`

mod plan;
mod state;
#[cfg(test)]
mod tests;

pub use plan::*;
pub use state::*;

use crate::config::runtime_file_path;
use crate::window_layout::wm_socket_path;
use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;

pub fn displays_state_path() -> PathBuf {
    runtime_file_path("BESOS_DISPLAYS_STATE_PATH", "besos-displays-state.tsv")
}

pub fn display_apply_path() -> PathBuf {
    runtime_file_path("BESOS_DISPLAY_APPLY_PATH", "besos-display-apply.tsv")
}

pub fn display_result_path() -> PathBuf {
    runtime_file_path("BESOS_DISPLAY_RESULT_PATH", "besos-display-result.txt")
}

/// Sends a one-way datagram command (`"display-refresh"` or `"display-apply"`) to `libbesos-wm.so`.
pub fn send_wm_display_command(cmd: &str) -> bool {
    let sock_path = wm_socket_path();
    if !sock_path.exists() {
        return false;
    }
    let Ok(sock) = UnixDatagram::unbound() else {
        return false;
    };
    let _ = sock.set_nonblocking(true);
    sock.send_to(cmd.as_bytes(), &sock_path).is_ok()
}
