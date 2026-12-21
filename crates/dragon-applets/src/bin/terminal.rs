//! # BesOS Terminal (`bes-terminal`)
//!
//! Native Rust/GTK3 terminal emulator frontend backed by Debian's
//! `libvte-2.91-0` PTY/VT100 engine, GNU `bash` shell (`user@machine`),
//! Debian `apt`/`dpkg` toolchain, and `fastfetch` system info.

#[path = "terminal/config.rs"]
mod config;
#[path = "terminal/gui.rs"]
mod gui;
#[cfg(test)]
#[path = "terminal/tests.rs"]
mod tests;
#[path = "terminal/vte.rs"]
mod vte;

use std::path::PathBuf;

use dragon_ui::gtk_sys::is_gui_available;
use clap::Parser;

#[derive(Parser, Debug)]
#[command(
    name = "bes-terminal",
    author = "BesOS Project",
    version = "0.1.0",
    about = "BesOS Terminal (Debian VTE/Bash backend + Rust GTK3 frontend)"
)]
struct Cli {
    /// Custom shell or command to execute (drop-in compatible with --shell=<cmd>)
    #[arg(long = "shell")]
    shell: Option<String>,

    /// Initial working directory for the terminal session
    #[arg(long = "working-directory", alias = "cwd")]
    working_directory: Option<PathBuf>,

    /// Initial window title override
    #[arg(short = 't', long = "title")]
    title: Option<String>,

    /// Execute a command and its arguments inside the terminal
    #[arg(
        short = 'e',
        long = "command",
        num_args = 1..,
        trailing_var_arg = true,
        allow_hyphen_values = true
    )]
    command: Vec<String>,

    /// Print Debian VTE/Bash/APT/fastfetch backend diagnostics without opening a GUI window
    #[arg(long, alias = "cli")]
    status: bool,

    /// Output backend diagnostics as JSON without opening a GUI window
    #[arg(long)]
    json: bool,
}

fn main() {
    let cli = Cli::parse();
    let cfg = config::load_config();
    let report = vte::probe_debian_backend();

    if cli.json {
        let payload = serde_json::json!({
            "app": "bes-terminal",
            "frontend": "Rust GTK3 CSD",
            "backend": report,
            "config": cfg,
        });
        println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
        return;
    }

    if cli.status || !is_gui_available() {
        println!("BesOS Terminal (bes-terminal)");
        println!("  Frontend:         Rust GTK3 CSD (tabs, zoom, high-contrast menus)");
        println!("  Debian VTE:       {}", report.vte_library);
        println!(
            "  Shell Backend:    {} ({})",
            report.shell_path,
            report.shell_version.as_deref().unwrap_or("unknown")
        );
        println!(
            "  APT Backend:      {}",
            report.apt_version.as_deref().unwrap_or("not installed")
        );
        println!(
            "  Fastfetch:        {}",
            report.fastfetch_version.as_deref().unwrap_or("not installed")
        );
        println!(
            "  Font & Opacity:   {} {}pt, opacity {:.0}% (solid opaque)",
            cfg.font_family,
            cfg.font_size_pt,
            cfg.opacity * 100.0
        );
        if !cli.status {
            eprintln!("[!] Graphical display server unavailable. Pass --status or launch inside a Wayland/X11 session.");
        }
        return;
    }

    let launch_cmd = config::resolve_launch_argv(cli.shell.as_deref(), &cli.command);
    gui::launch_terminal_gui(
        &launch_cmd,
        cli.working_directory.as_deref(),
        cli.title.as_deref(),
    );
}
