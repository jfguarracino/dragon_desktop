//! Clap argument definitions and flag parsing for `dragon-panel` (`bes-taskbar`).

use std::path::PathBuf;
use clap::Parser;

#[derive(Parser, Debug)]
#[command(
    name = "dragon-panel",
    author = "Dragon Desktop Project",
    version = "0.1.0",
    about = "Dragon Panel: Customize panel mode (Floating Bar, Taskbar, Dock), border position, size, and auto-hide"
)]
pub struct Cli {
    /// Show current panel and dock configuration
    #[arg(short, long)]
    pub status: bool,

    /// Set appearance style ("floating" auto-dock bar, "taskbar" edge-to-edge, or "dock" centered island)
    #[arg(short, long, value_parser = ["floating", "taskbar", "dock"])]
    pub mode: Option<String>,

    /// Set screen border placement ("bottom", "top", "left", "right")
    #[arg(short, long, value_parser = ["bottom", "top", "left", "right"])]
    pub position: Option<String>,

    /// Set auto-hide mode (true = auto-hide, false = always visible)
    #[arg(short, long)]
    pub autohide: Option<bool>,

    /// Set size preset ("small", "medium", "large")
    #[arg(long = "panel-size", alias = "scale", value_parser = ["small", "medium", "large"])]
    pub panel_size: Option<String>,

    /// Set panel size / thickness in pixels (32 to 96)
    #[arg(long)]
    pub size: Option<u32>,

    /// Apply configuration and reload desktop panel
    #[arg(long)]
    pub apply: bool,

    /// Reset configuration to default Floating Bottom Bar
    #[arg(long)]
    pub reset: bool,

    /// Run in command-line mode without launching graphical interface
    #[arg(long)]
    pub cli: bool,

    /// Run native lightweight desktop bar widget
    #[arg(long)]
    pub bar: bool,

    /// Deploy all desktop shell layout manifests (panel, shortcuts, pinned apps, workspaces, window controls)
    #[arg(long, num_args = 0..=1, value_name = "TARGET_DIR")]
    pub deploy_shell: Option<Option<PathBuf>>,

    /// Target desktop configuration directory for --deploy-shell (defaults to active user ~/.config/besos)
    #[arg(long)]
    pub target_dir: Option<PathBuf>,

    /// Export canonical desktop shell layout templates into specified directory
    #[arg(long)]
    pub export_defaults: Option<PathBuf>,
}
