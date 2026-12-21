use std::env;
use std::os::unix::net::UnixDatagram;
use std::process::ExitCode;

use dragon_common::window_layout::{
    load_wm_config, parse_wm_command, save_wm_config, wm_socket_path, WmCommand, WmConfig,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CliAction {
    Help,
    Status,
    GapStatus,
    Command(WmCommand),
}

fn parse_cli_args(args: &[String]) -> Result<CliAction, String> {
    if args.is_empty() {
        return Ok(CliAction::Status);
    }

    let first = args[0].trim();
    if first == "-h" || first == "--help" || first == "help" {
        return Ok(CliAction::Help);
    }
    if first.eq_ignore_ascii_case("status") {
        return Ok(CliAction::Status);
    }
    if first.eq_ignore_ascii_case("auto") && args.get(1).is_some_and(|s| s.eq_ignore_ascii_case("status")) {
        return Ok(CliAction::Status);
    }
    if first.eq_ignore_ascii_case("gap") && (args.len() == 1 || args[1].eq_ignore_ascii_case("status")) {
        return Ok(CliAction::GapStatus);
    }
    if first.eq_ignore_ascii_case("spotlight")
        && args.get(1).is_some_and(|s| s.eq_ignore_ascii_case("status"))
    {
        return Ok(CliAction::Status);
    }

    let joined = args.join(" ");
    parse_wm_command(&joined)
        .map(CliAction::Command)
        .ok_or_else(|| format!("unknown command or zone: '{joined}'"))
}

fn format_status(cfg: &WmConfig, socket_present: bool) -> String {
    format!(
        "auto_tile = {}\ntile_gap = {}\nspotlight_enabled = {}\nsocket = {}\n",
        cfg.auto_tile,
        cfg.tile_gap,
        cfg.spotlight_enabled,
        if socket_present { "connected" } else { "offline" }
    )
}

fn print_usage() {
    println!(
        "Usage: dragon-tile <command>\n\
         \n\
         Commands:\n\
           anchor <zone>     Snap active window (left, right, top, bottom,\n\
                             top-left, top-right, bottom-left, bottom-right,\n\
                             maximize, float)\n\
           float             Restore active window to floating size\n\
           tile-all          Arrange all open windows in a non-overlapping grid\n\
           auto [mode]       Control auto-tiling (on, off, toggle, status)\n\
           gap [px]          Get or set tiling gap in pixels (0..32, default 8; 0 when maximized)\n\
           spotlight [mode]  Control opt-in Super+Space Spotlight (on, off, toggle, open, status)\n\
           reload            Reload tiling configuration in compositor\n\
           status            Print current tiling state"
    );
}

fn send_ipc_command(cmd_wire: &str) -> Result<(), String> {
    let path = wm_socket_path();
    let sock = UnixDatagram::unbound().map_err(|e| format!("failed to open datagram socket: {e}"))?;
    sock.send_to(cmd_wire.as_bytes(), &path)
        .map_err(|e| format!("failed to contact BesOS compositor at {}: {e}", path.display()))?;
    Ok(())
}

fn wire_string(cmd: WmCommand, cfg: &mut WmConfig) -> (&'static str, Option<String>) {
    match cmd {
        WmCommand::Anchor(zone) => ("anchor", Some(format!("anchor {}", zone.as_str()))),
        WmCommand::Float => ("float", None),
        WmCommand::TileAll => ("tile-all", None),
        WmCommand::AutoTileOn => {
            cfg.auto_tile = true;
            let _ = save_wm_config(cfg);
            ("auto on", None)
        }
        WmCommand::AutoTileOff => {
            cfg.auto_tile = false;
            let _ = save_wm_config(cfg);
            ("auto off", None)
        }
        WmCommand::AutoTileToggle => {
            cfg.auto_tile = !cfg.auto_tile;
            let _ = save_wm_config(cfg);
            let wire = if cfg.auto_tile { "auto on" } else { "auto off" };
            (wire, None)
        }
        WmCommand::SetGap(px) => {
            cfg.tile_gap = px.clamp(0, 32);
            let _ = save_wm_config(cfg);
            ("gap", Some(format!("gap {}", cfg.tile_gap)))
        }
        WmCommand::SetSpotlight(enabled) => {
            cfg.spotlight_enabled = enabled;
            let _ = save_wm_config(cfg);
            (if enabled { "spotlight on" } else { "spotlight off" }, None)
        }
        WmCommand::ToggleSpotlightFeature => {
            cfg.spotlight_enabled = !cfg.spotlight_enabled;
            let _ = save_wm_config(cfg);
            (
                if cfg.spotlight_enabled {
                    "spotlight on"
                } else {
                    "spotlight off"
                },
                None,
            )
        }
        WmCommand::TriggerSpotlight => ("spotlight-trigger", None),
        WmCommand::SetColorTemp(k) => ("colortemp", Some(format!("colortemp {k}"))),
        WmCommand::SetBrightness(pct) => ("brightness", Some(format!("brightness {pct}"))),
        WmCommand::StepBrightness(delta) => ("brightness-step", Some(format!("brightness-step {delta}"))),
        WmCommand::MinimizeWindow(id) => ("minimize", Some(format!("minimize {id}"))),
        WmCommand::RestoreWindow(id) => ("restore-window", Some(format!("restore-window {id}"))),
        WmCommand::FocusWindow(id) => ("focus-window", Some(format!("focus-window {id}"))),
        WmCommand::ToggleWindow(id) => ("toggle-window", Some(format!("toggle-window {id}"))),
        WmCommand::CloseWindow(id) => ("close-window", Some(format!("close-window {id}"))),
        WmCommand::SwitchWorkspace(idx) => ("workspace", Some(format!("workspace {idx}"))),
        WmCommand::FocusWorkspaceWindow(ws, id) => {
            ("workspace-focus", Some(format!("workspace-focus {ws} {id}")))
        }
        WmCommand::MoveWindowWorkspace(id, ws) => {
            ("move-window-workspace", Some(format!("move-window-workspace {id} {ws}")))
        }
        WmCommand::ToggleWorkspaceOverview => ("workspace-overview", None),
        WmCommand::SwitcherStep(delta) => ("switcher-step", Some(format!("switcher-step {delta}"))),
        WmCommand::SwitcherSelect(id) => ("switcher-select", Some(format!("switcher-select {id}"))),
        WmCommand::SwitcherCancel => ("switcher-cancel", None),
        WmCommand::RefreshDisplays => ("display-refresh", None),
        WmCommand::ApplyDisplays => ("display-apply", None),
        WmCommand::Reload => ("reload", None),
    }
}

fn is_config_only_persistent(cmd: WmCommand) -> bool {
    matches!(
        cmd,
        WmCommand::AutoTileOn
            | WmCommand::AutoTileOff
            | WmCommand::AutoTileToggle
            | WmCommand::SetGap(_)
            | WmCommand::SetSpotlight(_)
            | WmCommand::ToggleSpotlightFeature
    )
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let action = match parse_cli_args(&args) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("bes-tile: {msg}");
            eprintln!("Try 'bes-tile --help' for usage.");
            return ExitCode::from(2);
        }
    };

    let mut cfg = load_wm_config();
    match action {
        CliAction::Help => {
            print_usage();
            ExitCode::SUCCESS
        }
        CliAction::Status => {
            let connected = wm_socket_path().exists();
            print!("{}", format_status(&cfg, connected));
            ExitCode::SUCCESS
        }
        CliAction::GapStatus => {
            println!("{}", cfg.tile_gap);
            ExitCode::SUCCESS
        }
        CliAction::Command(cmd) => {
            let (base_wire, owned_wire) = wire_string(cmd, &mut cfg);
            let wire = owned_wire.as_deref().unwrap_or(base_wire);
            match send_ipc_command(wire) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) if is_config_only_persistent(cmd) && !wm_socket_path().exists() => {
                    // Saved to tiling.toml so the compositor picks it up on start.
                    let _ = err;
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("bes-tile: {err}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dragon_common::window_layout::AnchorZone;

    fn vec_args(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn test_cli_arg_parsing_covers_anchor_tile_auto_gap_and_status() {
        assert_eq!(parse_cli_args(&[]).unwrap(), CliAction::Status);
        assert_eq!(parse_cli_args(&vec_args(&["--help"])).unwrap(), CliAction::Help);
        assert_eq!(parse_cli_args(&vec_args(&["auto", "status"])).unwrap(), CliAction::Status);
        assert_eq!(parse_cli_args(&vec_args(&["gap"])).unwrap(), CliAction::GapStatus);
        assert_eq!(
            parse_cli_args(&vec_args(&["anchor", "top-right"])).unwrap(),
            CliAction::Command(WmCommand::Anchor(AnchorZone::TopRight))
        );
        assert_eq!(
            parse_cli_args(&vec_args(&["anchor", "float"])).unwrap(),
            CliAction::Command(WmCommand::Float)
        );
        assert_eq!(
            parse_cli_args(&vec_args(&["tile-all"])).unwrap(),
            CliAction::Command(WmCommand::TileAll)
        );
        assert_eq!(
            parse_cli_args(&vec_args(&["auto", "toggle"])).unwrap(),
            CliAction::Command(WmCommand::AutoTileToggle)
        );
        assert_eq!(
            parse_cli_args(&vec_args(&["gap", "12"])).unwrap(),
            CliAction::Command(WmCommand::SetGap(12))
        );
        assert_eq!(
            parse_cli_args(&vec_args(&["spotlight", "on"])).unwrap(),
            CliAction::Command(WmCommand::SetSpotlight(true))
        );
        assert_eq!(
            parse_cli_args(&vec_args(&["spotlight", "status"])).unwrap(),
            CliAction::Status
        );
        assert!(parse_cli_args(&vec_args(&["anchor", "diagonal-center"])).is_err());
    }

    #[test]
    fn test_status_formatting_and_wire_strings() {
        let mut cfg = WmConfig {
            auto_tile: false,
            tile_gap: 8,
            spotlight_enabled: false,
        };
        assert_eq!(
            format_status(&cfg, true),
            "auto_tile = false\ntile_gap = 8\nspotlight_enabled = false\nsocket = connected\n"
        );
        let (base, owned) = wire_string(WmCommand::Anchor(AnchorZone::BottomLeft), &mut cfg);
        assert_eq!(owned.as_deref().unwrap_or(base), "anchor bottom-left");
    }
}
