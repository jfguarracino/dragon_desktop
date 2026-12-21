//! Compositor WM datagram IPC socket (`besos-wm.sock`) and command parser.

use super::geometry::AnchorZone;
use crate::color_temp::{BRIGHTNESS_MAX_PCT, BRIGHTNESS_MIN_PCT, KELVIN_MIN, KELVIN_NEUTRAL};
use crate::paths::runtime_file_path_any;
use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WmCommand {
    Anchor(AnchorZone),
    Float,
    TileAll,
    AutoTileOn,
    AutoTileOff,
    AutoTileToggle,
    SetGap(i32),
    SetSpotlight(bool),
    ToggleSpotlightFeature,
    TriggerSpotlight,
    SetColorTemp(u32),
    SetBrightness(u32),
    StepBrightness(i32),
    MinimizeWindow(usize),
    RestoreWindow(usize),
    FocusWindow(usize),
    ToggleWindow(usize),
    CloseWindow(usize),
    SwitchWorkspace(usize),
    FocusWorkspaceWindow(usize, usize),
    MoveWindowWorkspace(usize, usize),
    ToggleWorkspaceOverview,
    SwitcherStep(i32),
    SwitcherSelect(usize),
    SwitcherCancel,
    RefreshDisplays,
    ApplyDisplays,
    Reload,
}

pub fn parse_wm_command(raw: &str) -> Option<WmCommand> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let mut parts = trimmed.split_whitespace();
    match parts.next()? {
        "anchor" | "snap" => {
            let z = parts.next()?;
            if matches!(z, "float" | "restore" | "none") {
                Some(WmCommand::Float)
            } else {
                AnchorZone::parse(z).map(WmCommand::Anchor)
            }
        }
        "float" | "restore" => Some(WmCommand::Float),
        "tile-all" | "tile" | "grid" => Some(WmCommand::TileAll),
        "auto" | "auto-tile" => match parts.next().unwrap_or("toggle") {
            "on" | "true" | "1" | "enable" => Some(WmCommand::AutoTileOn),
            "off" | "false" | "0" | "disable" => Some(WmCommand::AutoTileOff),
            _ => Some(WmCommand::AutoTileToggle),
        },
        "gap" => Some(WmCommand::SetGap(parts.next()?.parse::<i32>().ok()?.clamp(0, 32))),
        "spotlight" => match parts.next().unwrap_or("toggle") {
            "on" | "true" | "1" | "enable" => Some(WmCommand::SetSpotlight(true)),
            "off" | "false" | "0" | "disable" => Some(WmCommand::SetSpotlight(false)),
            "open" | "trigger" | "show" => Some(WmCommand::TriggerSpotlight),
            _ => Some(WmCommand::ToggleSpotlightFeature),
        },
        "spotlight-trigger" | "open-spotlight" => Some(WmCommand::TriggerSpotlight),
        "colortemp" | "color-temp" | "redshift" => match parts.next()? {
            "off" | "reset" | "neutral" | "none" => Some(WmCommand::SetColorTemp(KELVIN_NEUTRAL)),
            raw_k => {
                let k: u32 = raw_k.trim_end_matches('k').parse().ok()?;
                Some(WmCommand::SetColorTemp(k.clamp(KELVIN_MIN, KELVIN_NEUTRAL)))
            }
        },
        "brightness" | "backlight" => match parts.next()? {
            "reset" | "full" | "max" | "off" => Some(WmCommand::SetBrightness(BRIGHTNESS_MAX_PCT)),
            "up" | "+" => Some(WmCommand::StepBrightness(5)),
            "down" | "-" => Some(WmCommand::StepBrightness(-5)),
            raw_v => {
                let v = raw_v.trim_end_matches('%');
                if v.starts_with('+') || v.starts_with('-') {
                    Some(WmCommand::StepBrightness(v.parse::<i32>().ok()?.clamp(-100, 100)))
                } else {
                    let pct: u32 = v.parse().ok()?;
                    Some(WmCommand::SetBrightness(
                        pct.clamp(BRIGHTNESS_MIN_PCT, BRIGHTNESS_MAX_PCT),
                    ))
                }
            }
        },
        "brightness-step" => {
            let delta: i32 = parts.next()?.trim_end_matches('%').parse().ok()?;
            Some(WmCommand::StepBrightness(delta.clamp(-100, 100)))
        }
        "minimize" | "minimize-window" => Some(WmCommand::MinimizeWindow(parts.next()?.parse().ok()?)),
        "unminimize" | "restore-window" => Some(WmCommand::RestoreWindow(parts.next()?.parse().ok()?)),
        "focus-window" => Some(WmCommand::FocusWindow(parts.next()?.parse().ok()?)),
        "toggle-window" => Some(WmCommand::ToggleWindow(parts.next()?.parse().ok()?)),
        "close-window" => Some(WmCommand::CloseWindow(parts.next()?.parse().ok()?)),
        "workspace" | "switch-workspace" => {
            Some(WmCommand::SwitchWorkspace(parts.next()?.parse().ok()?))
        }
        "workspace-focus" => Some(WmCommand::FocusWorkspaceWindow(
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        )),
        "move-window-workspace" | "workspace-move" => Some(WmCommand::MoveWindowWorkspace(
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        )),
        "workspace-overview" | "workspaces-overview" => Some(WmCommand::ToggleWorkspaceOverview),
        "switcher-step" => {
            let delta: i32 = parts.next()?.parse().ok()?;
            Some(WmCommand::SwitcherStep(delta.clamp(-16, 16)))
        }
        "switcher-select" => Some(WmCommand::SwitcherSelect(parts.next()?.parse().ok()?)),
        "switcher-cancel" => Some(WmCommand::SwitcherCancel),
        "display-refresh" | "displays-refresh" => Some(WmCommand::RefreshDisplays),
        "display-apply" | "displays-apply" => Some(WmCommand::ApplyDisplays),
        "reload" => Some(WmCommand::Reload),
        _ => None,
    }
}

/// Sends a single command datagram to the running BesOS compositor WM IPC socket.
pub fn send_wm_command(cmd: &str) -> std::io::Result<()> {
    let sock_path = wm_socket_path();
    let sock = UnixDatagram::unbound()?;
    sock.set_nonblocking(true)?;
    sock.send_to(cmd.as_bytes(), sock_path)?;
    Ok(())
}

pub fn wm_socket_path() -> PathBuf {
    runtime_file_path_any(&["DRAGON_WM_SOCK", "BESOS_WM_SOCK"], "dragon-wm.sock")
}
