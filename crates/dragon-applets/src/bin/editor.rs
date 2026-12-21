//! # BesOS Plain Text Editor (`bes-editor`)
//!
//! Native Rust/GTK3 graphical plain text editor backed by Debian's
//! `libgtksourceview-4-0` library (multi-step undo/redo, line numbers,
//! current-line highlight, bracket matching, optional syntax highlighting,
//! and incremental Find & Replace) plus Debian `iconv` encoding support.

#[path = "editor/config.rs"]
mod config;
#[path = "editor/document.rs"]
mod document;
#[path = "editor/gui.rs"]
mod gui;
#[path = "editor/sourceview.rs"]
mod sourceview;
#[cfg(test)]
#[path = "editor/tests.rs"]
mod tests;

use std::path::PathBuf;

use dragon_ui::gtk_sys::is_gui_available;
use clap::Parser;

#[derive(Parser, Debug)]
#[command(
    name = "bes-editor",
    author = "BesOS Project",
    version = "0.1.0",
    about = "BesOS Plain Text Editor (Debian GtkSourceView 4 backend + Rust GTK3 frontend)"
)]
struct Cli {
    /// Files to open in editor tabs
    files: Vec<PathBuf>,

    /// Jump to a 1-based line number after opening the first file
    #[arg(short = 'l', long = "line")]
    line: Option<usize>,

    /// Open a fresh blank document (ignores file arguments)
    #[arg(long)]
    new: bool,

    /// Print Debian backend and preference status without opening a GUI window
    #[arg(long, alias = "cli")]
    status: bool,

    /// Output backend and preference status as JSON without opening a GUI window
    #[arg(long)]
    json: bool,
}

fn main() {
    let cli = Cli::parse();
    let cfg = config::load_config();
    let report = document::probe_debian_backend();

    if cli.json {
        let payload = serde_json::json!({
            "app": "bes-editor",
            "backend": report,
            "config": cfg,
        });
        println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
        return;
    }

    if cli.status || !is_gui_available() {
        println!("BesOS Plain Text Editor (bes-editor)");
        println!("  Debian Backend:     {}", report.gtksourceview_library);
        println!(
            "  GtkSourceView Data: {}",
            if report.gtksourceview_data_dir_present {
                "/usr/share/gtksourceview-4 (present)"
            } else {
                "not installed"
            }
        );
        println!(
            "  Encoding Tool:      {}",
            report.iconv_path.as_deref().unwrap_or("built-in fallback")
        );
        println!(
            "  Preferences:        wrap={}, line_numbers={}, syntax={}, font={}pt, tab={}",
            cfg.word_wrap,
            cfg.show_line_numbers,
            cfg.syntax_highlighting,
            cfg.font_size_pt,
            cfg.tab_width
        );
        if !cli.status {
            eprintln!("[!] Graphical display server unavailable. Pass --status or launch inside a Wayland/X11 session.");
        }
        return;
    }

    let files = if cli.new { Vec::new() } else { cli.files };
    gui::launch_editor_gui(&files, cli.line);
}
