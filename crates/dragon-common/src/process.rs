//! Double-fork detached process launcher cleaning `LD_PRELOAD` and ensuring Wayland session env.

use crate::sys::{
    _exit, chdir, close, dup2, execv, execvp, fork, getuid, setenv, setsid, sigemptyset,
    sigprocmask, unsetenv, waitpid, SIG_SETMASK,
};
use std::ffi::{c_char, CString};
use std::path::Path;

/// Resolves an active Wayland socket name (e.g. `"wayland-0"`) inside `runtime_dir`,
/// falling back to `"wayland-0"` if none is discovered yet.
pub fn discover_wayland_display(runtime_dir: &Path) -> String {
    if let Ok(entries) = std::fs::read_dir(runtime_dir) {
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_str()?.to_string();
                if name.starts_with("wayland-") && !name.ends_with(".lock") {
                    Some(name)
                } else {
                    None
                }
            })
            .collect();
        names.sort();
        if let Some(first) = names.into_iter().next() {
            return first;
        }
    }
    "wayland-0".to_string()
}

/// Resolves a readable `gdk-pixbuf` `loaders.cache` path if present on the system
/// so GTK3/GTK4 apps launched from the compositor always find the SVG icon loader.
pub fn discover_gdk_pixbuf_module_file() -> Option<String> {
    if let Ok(existing) = std::env::var("GDK_PIXBUF_MODULE_FILE") {
        if !existing.is_empty() && Path::new(&existing).is_file() {
            return Some(existing);
        }
    }
    const CANDIDATES: &[&str] = &[
        "/usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0/2.10.0/loaders.cache",
        "/lib/x86_64-linux-gnu/gdk-pixbuf-2.0/2.10.0/loaders.cache",
        "/usr/lib/aarch64-linux-gnu/gdk-pixbuf-2.0/2.10.0/loaders.cache",
        "/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache",
    ];
    for c in CANDIDATES {
        if Path::new(c).is_file() {
            return Some((*c).to_string());
        }
    }
    None
}

/// Forks twice so child processes never become zombies under host shells without `SIGCHLD` reaping,
/// unsets `LD_PRELOAD`, guarantees `XDG_RUNTIME_DIR` / `WAYLAND_DISPLAY` / `GDK_BACKEND` /
/// `GDK_PIXBUF_MODULE_FILE` in the child so GUI apps & SVG icons work even when the compositor
/// was launched without them pre-set, optionally redirects `stdin_fd` to fd 0, and executes `path`.
///
/// # Safety
/// Performs raw POSIX `fork`/`execv`/`dup2`/`close`; if `stdin_fd` is `Some(fd)` with `fd >= 0`,
/// ownership of that file descriptor transfers to this function.
pub unsafe fn spawn_detached(path: &str, args: &[&str], stdin_fd: Option<i32>) {
    spawn_detached_in_dir(path, args, stdin_fd, None);
}

/// Variant of [`spawn_detached`] that optionally `chdir`s the grandchild process to `working_dir`
/// prior to `execv`, avoiding shell-interpolated `cd` command strings.
///
/// # Safety
/// Same safety invariants as [`spawn_detached`].
pub unsafe fn spawn_detached_in_dir(
    path: &str,
    args: &[&str],
    stdin_fd: Option<i32>,
    working_dir: Option<&Path>,
) {
    let has_slash = path.contains('/');
    let Ok(c_path) = CString::new(path) else {
        if let Some(fd) = stdin_fd {
            if fd >= 0 {
                close(fd);
            }
        }
        return;
    };

    let c_workdir = working_dir.and_then(|d| {
        d.to_str()
            .filter(|s| !s.is_empty())
            .and_then(|s| CString::new(s).ok())
    });

    let mut c_args = Vec::with_capacity(args.len() + 2);
    c_args.push(c_path.clone());
    for a in args {
        if let Ok(ca) = CString::new(*a) {
            c_args.push(ca);
        }
    }
    let mut argv: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
    argv.push(std::ptr::null());

    // Pre-compute fallback session env before fork so the grandchild does zero heap allocations.
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("/run/user/{}", getuid()));
    let c_runtime_dir = CString::new(runtime_dir.as_str()).ok();
    let wayland_disp = std::env::var("WAYLAND_DISPLAY")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| discover_wayland_display(Path::new(&runtime_dir)));
    let c_wayland_disp = CString::new(wayland_disp.as_str()).ok();
    let c_pixbuf_cache = discover_gdk_pixbuf_module_file()
        .and_then(|p| CString::new(p).ok());

    let pid = fork();
    if pid == 0 {
        if fork() == 0 {
            unsetenv(c"LD_PRELOAD".as_ptr());
            if let Some(ref wd) = c_workdir {
                let _ = chdir(wd.as_ptr());
            }
            if let Some(ref rt) = c_runtime_dir {
                setenv(c"XDG_RUNTIME_DIR".as_ptr(), rt.as_ptr(), 0);
            }
            if let Some(ref wd) = c_wayland_disp {
                setenv(c"WAYLAND_DISPLAY".as_ptr(), wd.as_ptr(), 0);
            }
            if let Some(ref pb) = c_pixbuf_cache {
                setenv(c"GDK_PIXBUF_MODULE_FILE".as_ptr(), pb.as_ptr(), 0);
            }
            setenv(c"GDK_BACKEND".as_ptr(), c"wayland,x11".as_ptr(), 0);
            setenv(
                c"PATH".as_ptr(),
                c"/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin".as_ptr(),
                0,
            );
            setsid();
            // Clear any signals blocked by Weston's `wl_event_loop_add_signal` (SIGTERM/SIGINT/SIGQUIT)
            // so launched desktop apps respond normally to Ctrl+C and System Monitor End Process.
            let mut empty_mask = [0usize; 16];
            sigemptyset(empty_mask.as_mut_ptr());
            sigprocmask(SIG_SETMASK, empty_mask.as_ptr(), std::ptr::null_mut());
            if let Some(fd) = stdin_fd {
                if fd >= 0 {
                    dup2(fd, 0);
                    if fd > 2 {
                        close(fd);
                    }
                }
            }
            if has_slash {
                execv(c_path.as_ptr(), argv.as_ptr());
            } else {
                execvp(c_path.as_ptr(), argv.as_ptr());
            }
            _exit(127);
        }
        _exit(0);
    } else {
        if let Some(fd) = stdin_fd {
            if fd >= 0 {
                close(fd);
            }
        }
        if pid > 0 {
            waitpid(pid, std::ptr::null_mut(), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discover_wayland_display_picks_socket_ignoring_locks() {
        let tmp = std::env::temp_dir().join(format!("bes_wl_disp_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        // Fallback when empty
        assert_eq!(discover_wayland_display(&tmp), "wayland-0");

        // Ignores .lock and picks active socket
        std::fs::write(tmp.join("wayland-1.lock"), "").unwrap();
        std::fs::write(tmp.join("wayland-1"), "").unwrap();
        assert_eq!(discover_wayland_display(&tmp), "wayland-1");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
