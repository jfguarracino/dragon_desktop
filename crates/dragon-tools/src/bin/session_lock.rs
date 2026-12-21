//! BesOS Lock Screen Utility (`bes-session-lock`)
//!
//! Renders a fullscreen BesOS-themed lock screen overlay displaying the
//! current user, live clock, BesOS teal lock emblem, password verification via
//! setuid `bes-sys-op verify-lock-password`, and a direct Power Options trigger.

#[path = "session_lock/auth.rs"]
mod auth;
#[path = "session_lock/ui.rs"]
mod ui;

use dragon_ui::gtk_sys::is_gui_available;
use clap::Parser;

use auth::{
    cleanup_pid_file, current_username, is_already_locked, notify_systemd_lock_session,
    query_password_required, write_pid_file,
};
use ui::launch_lock_ui;

#[derive(Parser, Debug)]
#[command(
    name = "bes-session-lock",
    author = "BesOS Project",
    version = "1.0.0",
    about = "BesOS Lock Screen: locks the desktop session until the user authenticates"
)]
struct Cli {
    /// Preview lock-screen state as JSON without opening the GUI lock overlay
    #[arg(long)]
    dry_run: bool,
}

fn main() {
    let cli = Cli::parse();
    let username = current_username();
    let password_required = query_password_required();

    if cli.dry_run {
        println!(
            "{{\"action\":\"lock-screen\",\"user\":\"{}\",\"password_required\":{}}}",
            username, password_required
        );
        return;
    }

    if is_already_locked() {
        return;
    }
    if !is_gui_available() {
        eprintln!("BesOS Lock Screen requires an active graphical session.");
        return;
    }

    write_pid_file();
    notify_systemd_lock_session();
    launch_lock_ui(username, password_required);
    cleanup_pid_file();
}

#[cfg(test)]
mod tests {
    use super::*;
    use dragon_ui::theme_model::BesTheme;
    use ui::build_lock_css;

    #[test]
    fn test_cli_dry_run_flag_and_css() {
        let cli = Cli::try_parse_from(["bes-session-lock", "--dry-run"]).unwrap();
        assert!(cli.dry_run);
        let css = build_lock_css(&BesTheme::default());
        assert!(css.contains(".lock-card"));
        assert!(css.contains("unlock-btn"));
    }
}
