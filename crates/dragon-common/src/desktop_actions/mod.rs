//! Shared BesOS desktop actions: pinned taskbar/dock apps persistence, desktop launcher
//! creation, shared cross-app file clipboard (Cut/Copy/Paste), FreeDesktop Trash helpers,
//! and MIME-aware Default App / Open-With resolution.

mod clipboard;
mod files;
mod launchers;
mod mime;
mod pinned;
#[cfg(test)]
mod tests;

pub use clipboard::*;
pub use files::*;
pub use launchers::*;
pub use mime::*;
pub use pinned::*;

use crate::sys::{current_uid, send_signal, SIGUSR1};
use std::fs;
use std::os::unix::fs::MetadataExt;

/// Sends `SIGUSR1` to any running `weston-desktop-shell` process owned by the current user
/// so desktop icons, Trash indicator, and Taskbar/Dock pinned launchers refresh immediately.
pub fn notify_desktop_shell_reload() {
    let my_uid = current_uid();
    let Ok(proc_rd) = fs::read_dir("/proc") else {
        return;
    };
    for ent in proc_rd.flatten() {
        let Some(pid) = ent.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else {
            continue;
        };
        if pid <= 1 {
            continue;
        }
        // Only signal processes owned by the active UID (prevents cross-user signaling when root).
        if !ent.metadata().map(|m| m.uid() == my_uid).unwrap_or(false) {
            continue;
        }
        let comm_path = ent.path().join("comm");
        let cmdline_path = ent.path().join("cmdline");
        let is_shell = fs::read_to_string(&comm_path)
            .map(|s| s.trim().starts_with("weston-desktop"))
            .unwrap_or(false)
            || fs::read(&cmdline_path)
                .map(|b| String::from_utf8_lossy(&b).contains("weston-desktop-shell"))
                .unwrap_or(false);
        if is_shell {
            let _ = send_signal(pid, SIGUSR1);
        }
    }
}
