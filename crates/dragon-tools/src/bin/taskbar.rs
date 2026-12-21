//! # BesOS Taskbar & Dock Manager (`bes-taskbar`)
//!
//! Provides native management and customization of the desktop taskbar and dock.
//! Subdivided into logical submodules:
//! - [`config`]: Configuration persistence and live desktop synchronization.
//! - [`cli`]: Command-line argument definitions and parser.
//! - [`gui`]: Interactive GTK3 customization studio and lightweight bar widget.

#[path = "taskbar/config.rs"]
mod config;
#[path = "taskbar/cli.rs"]
mod cli;
#[path = "taskbar/gui.rs"]
mod gui;
#[path = "taskbar/wm_tab.rs"]
mod wm_tab;

#[cfg(test)]
#[path = "taskbar/tests.rs"]
mod tests;

use std::path::PathBuf;
use clap::Parser;

use dragon_ui::gtk_sys::is_gui_available;
use dragon_ui::taskbar_config::*;

pub use crate::config::*;
pub use crate::cli::Cli;
pub use crate::gui::{launch_gui, launch_native_bar};

/// Main binary entrypoint for the BesOS Taskbar & Dock Manager.
fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let mut config = load_config();

    // Reset requested
    if cli.reset {
        config = TaskbarConfig::default();
        apply_taskbar_configuration(&config)?;
        println!("✓ Reset taskbar and dock settings to factory defaults:");
        println!("  • Mode:       {}", config.mode);
        println!("  • Position:   {}", config.position);
        println!("  • Visibility: Always Visible");
        return Ok(());
    }

    // Apply CLI arguments if provided
    let mut modified = false;

    if let Some(ref mode_str) = cli.mode {
        match mode_str.to_lowercase().as_str() {
            "taskbar" => {
                config.set_mode(TaskbarMode::Taskbar);
                modified = true;
            }
            "dock" => {
                config.set_mode(TaskbarMode::Dock);
                modified = true;
            }
            _ => eprintln!("[!] Unknown mode: {}", mode_str),
        }
    }

    if let Some(ref pos_str) = cli.position {
        match pos_str.to_lowercase().as_str() {
            "bottom" => {
                config.position = ScreenBorder::Bottom;
                modified = true;
            }
            "top" => {
                config.position = ScreenBorder::Top;
                modified = true;
            }
            "left" => {
                config.position = ScreenBorder::Left;
                modified = true;
            }
            "right" => {
                config.position = ScreenBorder::Right;
                modified = true;
            }
            _ => eprintln!("[!] Unknown position: {}", pos_str),
        }
    }

    if let Some(autohide) = cli.autohide {
        config.auto_hide = autohide;
        modified = true;
    }

    if let Some(ref ps_str) = cli.panel_size {
        if let Some(ps) = PanelSize::from_str_lossy(ps_str) {
            config.set_panel_size(ps);
            modified = true;
        } else {
            eprintln!("[!] Unknown panel size: {}", ps_str);
        }
    }

    if let Some(size) = cli.size {
        config.set_custom_size(size);
        modified = true;
    }

    // Status display requested
    if cli.status {
        println!("================================================================================");
        println!("                        BesOS Taskbar & Dock Status                             ");
        println!("================================================================================");
        println!("  • Appearance Mode:     {}", config.mode);
        println!("  • Screen Border:       {}", config.position);
        println!("  • Visibility:          {}", if config.auto_hide { "Auto-hide" } else { "Always Visible" });
        println!("  • Size Preset:         {}", config.panel_size);
        println!("  • Thickness:           {} px", config.size);
        println!("  • Icon Size:           {} px", config.icon_size);
        println!("  • Corner Radius:       {} px", config.corner_radius);
        println!("  • Edge-to-Edge:        {}", if config.expand_to_edges { "Yes" } else { "No (Floating Dock)" });
        println!("  • Config File:         {}", get_config_path().display());
        println!("  • Active Panel RON:    {}", get_bes_panel_path().display());
        println!("================================================================================");
        return Ok(());
    }

    // Deploy all desktop shell layouts
    if let Some(opt_target) = cli.deploy_shell {
        let target = opt_target
            .or(cli.target_dir)
            .unwrap_or_else(|| {
                if let Ok(dir) = std::env::var("BES_CONFIG_DIR") {
                    PathBuf::from(dir)
                } else if let Ok(home) = std::env::var("HOME") {
                    PathBuf::from(home).join(".config").join("besos")
                } else {
                    PathBuf::from("/tmp/bes-shell")
                }
            });
        deploy_bes_shell_layout(&target, &config)?;
        println!("  [✓] Deployed desktop shell layouts (panel, shortcuts, pinned apps, workspaces, window controls) to: {}", target.display());
        return Ok(());
    }

    // Export canonical desktop shell templates
    if let Some(export_dir) = cli.export_defaults {
        export_bes_shell_templates(&export_dir, &config)?;
        println!("  [✓] Exported canonical desktop shell templates to: {}", export_dir.display());
        return Ok(());
    }

    // If modifications were requested via CLI or --apply was given, save and apply
    if modified || cli.apply {
        apply_taskbar_configuration(&config)?;
        println!("✓ Taskbar settings applied successfully:");
        println!("  • Style:      {}", config.mode);
        println!("  • Border:     {}", config.position);
        println!("  • Visibility: {}", if config.auto_hide { "Auto-hide" } else { "Always Visible" });
        return Ok(());
    }

    // Launch standalone bar if requested
    if cli.bar {
        launch_native_bar(config);
        return Ok(());
    }

    // Graphical mode if display is available and not forced to CLI
    if !cli.cli && is_gui_available() {
        launch_gui(config);
    } else {
        println!("BesOS Taskbar & Dock Management Tool");
        println!("Run with --help for command-line options, or connect to a display server for the GUI.");
    }

    Ok(())
}
