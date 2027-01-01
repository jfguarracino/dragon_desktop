//! BesOS System Power Options Dialog (`bes-power`).
//!
//! Renders a BesOS-themed modal window offering:
//! Cancel, Suspend, Hibernate, Restart, and Shut Down (red independently of theme).

#[path = "power_menu/actions.rs"]
mod actions;
#[path = "power_menu/render.rs"]
mod render;
#[path = "power_menu/ui.rs"]
mod ui;

use clap::Parser;

use actions::{cleanup_pid_file, execute_power_action, handle_single_instance, PowerAction};
use ui::launch_power_dialog;

#[derive(Parser, Debug)]
#[command(
    name = "bes-power",
    author = "BesOS Project",
    version = "1.0.0",
    about = "BesOS Power Options Window: Cancel, Suspend, Hibernate, Restart, Shut Down"
)]
struct Cli {
    /// Toggle an open Power Options window closed cleanly
    #[arg(long)]
    toggle: bool,

    /// Simulate power transitions without altering host/VM power state
    #[arg(long)]
    dry_run: bool,

    /// Execute a single action directly from CLI (cancel, suspend, hibernate, restart, shut-down)
    #[arg(long, value_parser = ["cancel", "suspend", "hibernate", "restart", "shut-down", "shut-off"])]
    action: Option<String>,
}

fn main() {
    let cli = Cli::parse();
    if let Some(ref slug) = cli.action {
        if let Some(act) = PowerAction::from_slug(slug) {
            match execute_power_action(act, cli.dry_run) {
                Ok(msg) => println!("{}", msg),
                Err(err) => {
                    eprintln!("Error: {}", err);
                    std::process::exit(1);
                }
            }
        }
        return;
    }

    if handle_single_instance(cli.toggle) {
        return;
    }

    launch_power_dialog(cli.dry_run);
    cleanup_pid_file();
}

#[cfg(test)]
mod tests {
    use super::actions::{execute_power_action, planned_command_summary, PowerAction};
    use super::render::build_power_css;
    use dragon_ui::theme_model::BesTheme;

    #[test]
    fn test_power_actions_match_required_five_options() {
        let labels: Vec<&str> = PowerAction::all().iter().map(|a| a.label()).collect();
        assert_eq!(
            labels,
            vec!["Cancel", "Suspend", "Hibernate", "Restart", "Shut Down"]
        );
        assert_eq!(PowerAction::from_slug("shut-down"), Some(PowerAction::ShutDown));
        assert_eq!(PowerAction::from_slug("shut-off"), Some(PowerAction::ShutDown));
    }

    #[test]
    fn test_shut_down_button_is_red_independently_of_theme() {
        for theme in BesTheme::built_in_presets() {
            let css = build_power_css(&theme);
            assert!(
                css.contains("button.shut-down-btn") && css.contains("#DC2626"),
                "Shut Down CSS must enforce red #DC2626 for theme {}",
                theme.id
            );
            assert!(
                css.contains("#FFFFFF"),
                "Shut Down CSS must keep high-contrast white label on {}",
                theme.id
            );
            if !theme.is_dark() {
                let power_section = css.split(".power-card").nth(1).unwrap_or("");
                if theme.is_glass() {
                    assert!(
                        power_section.contains("background-color: rgba(244, 248, 254, 0.72);"),
                        "Glass light theme power window card must use frosted light glass"
                    );
                } else {
                    assert!(
                        power_section.contains("background-color: #FFFFFF;"),
                        "Solid light theme power window card must use pure white elevated card #FFFFFF"
                    );
                }
            }
        }
    }

    #[test]
    fn test_dry_run_power_execution_never_kills_host() {
        for action in PowerAction::all() {
            let res = execute_power_action(action, true);
            assert!(res.is_ok(), "Dry-run failed for {:?}: {:?}", action, res);
        }
    }

    #[test]
    fn test_planned_command_summary_covers_systemd_and_live_busybox() {
        assert!(planned_command_summary(PowerAction::Suspend, true)[0].contains("suspend"));
        assert!(planned_command_summary(PowerAction::Hibernate, true)[0].contains("hibernate"));
        assert!(planned_command_summary(PowerAction::Restart, false)
            .iter()
            .any(|s| s.contains("busybox reboot -f")));
        assert!(planned_command_summary(PowerAction::ShutDown, false)
            .iter()
            .any(|s| s.contains("busybox poweroff -f")));
    }
}
