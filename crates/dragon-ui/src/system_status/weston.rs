//! Weston compositor `weston.ini` rewriting and live `SIGUSR1` signaling.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::taskbar_config::{ScreenBorder, TaskbarConfig};
use crate::theme_model::{BesTheme, ComponentType};

use super::background::{load_active_background, normalize_wallpaper_png_path, DesktopBackground};
use super::theme_io::{is_besos_session_active, write_file_atomic};

/// Rewrites `weston.ini` panel colors/position and start icon from theme & taskbar,
/// while preserving/writing the independent desktop background image & color.
pub fn rewrite_weston_ini_with_background(
    content: &str,
    theme: &BesTheme,
    taskbar: &TaskbarConfig,
    bg: &DesktopBackground,
) -> String {
    let clean_taskbar_hex = theme.taskbar_color.trim().trim_start_matches('#');
    let alpha_prefix = if theme.is_glass() { "0xae" } else { "0xf0" };
    let panel_color = if clean_taskbar_hex.len() == 6 {
        format!("{alpha_prefix}{}", clean_taskbar_hex.to_ascii_lowercase())
    } else {
        format!("{alpha_prefix}b4bacb")
    };

    let clean_bg_hex = bg.color.trim().trim_start_matches('#');
    let bg_color = if clean_bg_hex.len() == 6 {
        format!("0xff{}", clean_bg_hex.to_ascii_lowercase())
    } else {
        "0xff424952".to_string()
    };

    let wp_png = normalize_wallpaper_png_path(&bg.wallpaper);

    let panel_rgb = theme.get_component_color(ComponentType::Taskbar);
    let panel_lum = 0.299 * (panel_rgb.r as f64)
        + 0.587 * (panel_rgb.g as f64)
        + 0.114 * (panel_rgb.b as f64);
    let start_logo = if panel_lum > 140.0 {
        "/usr/share/icons/besos/besos-logo-light.svg"
    } else {
        "/usr/share/icons/besos/besos-logo-dark.svg"
    };

    let pos_str = match taskbar.position {
        ScreenBorder::Bottom => "bottom",
        ScreenBorder::Top => "top",
        ScreenBorder::Left => "left",
        ScreenBorder::Right => "right",
    };

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum IniSection {
        Other,
        Shell,
        Launcher,
    }

    let mut out = String::with_capacity(content.len() + 128);
    let mut section = IniSection::Other;
    let mut updated_first_launcher_icon = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = match trimmed {
                "[shell]" => IniSection::Shell,
                "[launcher]" => IniSection::Launcher,
                _ => IniSection::Other,
            };
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if section == IniSection::Shell {
            if let Some((key, val)) = [
                ("panel-position=", pos_str),
                ("panel-color=", panel_color.as_str()),
                ("background-color=", bg_color.as_str()),
                ("background-image=", wp_png.as_str()),
            ]
            .into_iter()
            .find(|(k, _)| trimmed.starts_with(k))
            {
                out.push_str(key);
                out.push_str(val);
                out.push('\n');
                continue;
            }
        } else if section == IniSection::Launcher
            && !updated_first_launcher_icon
            && trimmed.starts_with("icon=")
        {
            out.push_str("icon=");
            out.push_str(start_logo);
            out.push('\n');
            updated_first_launcher_icon = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Sends a POSIX signal directly via `/proc/<pid>/cmdline` to all running processes
/// whose command line contains `needle` (never signaling the caller's own PID).
/// Works identically on minimal live media (where `pkill` may be absent) and installed systems.
pub fn signal_processes_matching(needle: &str, sig: i32) -> usize {
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }

    let my_pid = std::process::id();
    let mut signaled = 0usize;
    let Ok(entries) = fs::read_dir("/proc") else {
        return 0;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid_str) = name.to_str() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid <= 1 || pid == my_pid {
            continue;
        }
        let cmdline_path = entry.path().join("cmdline");
        if let Ok(bytes) = fs::read(&cmdline_path) {
            let cmd = String::from_utf8_lossy(&bytes);
            if cmd.contains(needle) && unsafe { kill(pid as i32, sig) } == 0 {
                signaled += 1;
            }
        }
    }
    signaled
}

/// Reconciles `weston_ini_path` with `theme`, `taskbar`, and `bg`, seeding from
/// `fallback_template` if `weston_ini_path` does not exist yet.
pub fn sync_weston_ini_file_for_session(
    weston_ini_path: &Path,
    fallback_template: &Path,
    theme: &BesTheme,
    taskbar: &TaskbarConfig,
    bg: &DesktopBackground,
) -> std::io::Result<()> {
    let existing = fs::read_to_string(weston_ini_path)
        .or_else(|_| fs::read_to_string(fallback_template))?;
    let updated = rewrite_weston_ini_with_background(&existing, theme, taskbar, bg);
    write_file_atomic(weston_ini_path, &updated)
}

/// Synchronizes Weston INI geometry/theme settings when inside a live BesOS session
/// and notifies `weston-desktop-shell` via `SIGUSR1` to repaint immediately.
pub fn sync_live_weston_shell(theme: &BesTheme, taskbar: &TaskbarConfig) {
    if !is_besos_session_active() {
        return;
    }

    let bg = load_active_background();
    let sys_weston = PathBuf::from("/etc/xdg/weston/weston.ini");

    // Persist into `$HOME/.config/weston.ini` (seeded from `/etc/xdg/weston/weston.ini`)
    // so settings survive reboots even when `/` is mounted read-only.
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            let user_weston = PathBuf::from(home).join(".config").join("weston.ini");
            let _ =
                sync_weston_ini_file_for_session(&user_weston, &sys_weston, theme, taskbar, &bg);
        }
    }

    // Best-effort mirror to `/etc/xdg/weston/weston.ini` in writable live sessions.
    if let Ok(existing) = fs::read_to_string(&sys_weston) {
        let updated = rewrite_weston_ini_with_background(&existing, theme, taskbar, &bg);
        let _ = write_file_atomic(&sys_weston, &updated);
    }

    const SIGUSR1: i32 = 10;
    if signal_processes_matching("weston-desktop-shell", SIGUSR1) == 0 {
        let _ = Command::new("pkill")
            .args(["-USR1", "-f", "weston-desktop-shell"])
            .status();
    }
}
