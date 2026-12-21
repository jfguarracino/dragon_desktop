//! BesOS Adaptive Start Menu & Launchpad (`bes-start-menu`).
//!
//! Renders a frameless rollout category menu in Taskbar mode and a Launchpad
//! overview with category side pane in Dock mode, plus standalone Application
//! Properties and Uninstall dialogs.

#[path = "start_menu/content.rs"]
mod content;
#[path = "start_menu/context_menu.rs"]
mod context_menu;
#[path = "start_menu/css.rs"]
mod css;
#[path = "start_menu/dialogs.rs"]
mod dialogs;
#[path = "start_menu/navigation.rs"]
mod navigation;
#[path = "start_menu/state.rs"]
mod state;
#[cfg(test)]
#[path = "start_menu/tests.rs"]
mod tests;
#[path = "start_menu/ui.rs"]
mod ui;

use dragon_ui::gtk_sys::{gtk_main, is_gui_available};
use dragon_ui::system_status::{
    load_active_theme_with_fallback, load_taskbar_config_from_disk,
};
use dragon_ui::taskbar_config::TaskbarMode;
use clap::Parser;

use css::apply_launcher_theme;
use dialogs::{build_app_properties_window, build_uninstall_app_window};
use state::{cleanup_pid_file, find_menu_app_by_id, handle_single_instance_toggle};
use ui::launch_launcher_window;

#[derive(Parser, Debug)]
#[command(
    name = "bes-start-menu",
    author = "BesOS Project",
    version = "0.3.0",
    about = "BesOS Adaptive Launcher: Rollout category menu in Taskbar mode, Launchpad overview with category side pane in Dock mode"
)]
struct Cli {
    /// Launcher presentation style ("floating", "taskbar", or "dock"); defaults to active panel config
    #[arg(short, long, value_parser = ["floating", "taskbar", "dock"])]
    mode: Option<String>,

    /// Toggle an already-running launcher instance cleanly
    #[arg(long)]
    toggle: bool,

    /// Open a dedicated Application Properties dialog for the given app ID
    #[arg(long, value_name = "APP_ID")]
    app_properties: Option<String>,

    /// Open an Uninstall confirmation dialog for the given app ID
    #[arg(long, value_name = "APP_ID")]
    uninstall_app: Option<String>,
}

fn main() {
    let cli = Cli::parse();

    if cli.app_properties.is_some() || cli.uninstall_app.is_some() {
        if !is_gui_available() {
            return;
        }
        let active_theme = load_active_theme_with_fallback(false);
        unsafe {
            apply_launcher_theme(&active_theme);
            if let Some(ref app_id) = cli.app_properties {
                if let Some(entry) = find_menu_app_by_id(app_id) {
                    build_app_properties_window(&entry, &active_theme, true);
                    gtk_main();
                }
            } else if let Some(ref app_id) = cli.uninstall_app {
                if let Some(entry) = find_menu_app_by_id(app_id) {
                    build_uninstall_app_window(&entry, &active_theme, true);
                    gtk_main();
                }
            }
        }
        return;
    }

    if handle_single_instance_toggle(cli.toggle) {
        return;
    }

    if !is_gui_available() {
        eprintln!("BesOS Start Menu requires an active graphical session.");
        cleanup_pid_file();
        return;
    }

    let mode = match cli.mode.as_deref() {
        Some("floating") => TaskbarMode::FloatingBar,
        Some("dock") => TaskbarMode::Dock,
        Some("taskbar") => TaskbarMode::Taskbar,
        _ => load_taskbar_config_from_disk().mode,
    };
    let active_theme = load_active_theme_with_fallback(false);
    launch_launcher_window(mode, &active_theme);
    cleanup_pid_file();
}
