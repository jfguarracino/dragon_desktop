//! # BesOS System Monitor (`bes-system-monitor`)
//!
//! Native Rust/GTK3/Cairo graphical System Monitor powered by a Debian system
//! telemetry backend:
//! - Debian `libproc2-0` (`libproc2.so.0` dynamic C-ABI bridge) + `procps` (`/usr/bin/ps`, `/usr/bin/free`)
//! - Debian `util-linux` (`/usr/bin/findmnt -J`, `/usr/bin/renice`)
//! - Debian `lm-sensors` (`/usr/bin/sensors -j`, `libsensors.so.5`)
//! - Debian `iproute2` (`/usr/bin/ss`, `/usr/bin/ip`)
//!
//! Provides live 60-second Cairo resource graphs (CPU overall + per-core bars,
//! Memory & Swap/ZRAM, Network RX/TX, Disk Read/Write), a searchable & sortable
//! interactive Process Manager (End, Force Kill, Pause/Resume, Renice),
//! Mounted File Systems overview, and Network & Hardware Sensors monitoring.

#[path = "system_monitor/backend.rs"]
mod backend;
#[path = "system_monitor/graphs.rs"]
mod graphs;
#[path = "system_monitor/gui.rs"]
mod gui;
#[path = "system_monitor/proc2.rs"]
mod proc2;
#[cfg(test)]
#[path = "system_monitor/tests.rs"]
mod tests;

use dragon_ui::gtk_sys::is_gui_available;
use clap::{Parser, ValueEnum};

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum MonitorTab {
    Resources,
    Processes,
    Filesystems,
    Network,
}

impl MonitorTab {
    pub fn index(self) -> usize {
        match self {
            Self::Resources => 0,
            Self::Processes => 1,
            Self::Filesystems => 2,
            Self::Network => 3,
        }
    }
}

#[derive(Parser, Debug)]
#[command(
    name = "bes-system-monitor",
    author = "BesOS Project",
    version = "0.1.0",
    about = "BesOS System Monitor (Debian procps/libproc2/lm-sensors backend + Rust GTK3/Cairo frontend)"
)]
struct Cli {
    /// Initial active tab when opening the GUI window
    #[arg(long, value_enum, default_value_t = MonitorTab::Resources)]
    tab: MonitorTab,

    /// Refresh interval in milliseconds (500, 1000, or 2000)
    #[arg(long = "interval-ms", default_value_t = 1000)]
    interval_ms: u32,

    /// Print live system telemetry & Debian backend report without opening a GUI window
    #[arg(long, alias = "cli")]
    status: bool,

    /// Output live system telemetry & Debian backend report as JSON without opening a GUI window
    #[arg(long)]
    json: bool,
}

fn main() {
    let cli = Cli::parse();
    let backend_status = backend::probe_debian_backend();

    if cli.json || cli.status || !is_gui_available() {
        let mut sampler = backend::MonitorSampler::new();
        // Perform two brief samples so delta metrics (CPU%, rates) are populated on CLI output.
        let _ = sampler.sample();
        std::thread::sleep(std::time::Duration::from_millis(160));
        let snap = sampler.sample();

        if cli.json {
            let payload = serde_json::json!({
                "app": "bes-system-monitor",
                "backend": backend_status,
                "snapshot": snap,
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&payload).unwrap_or_default()
            );
            return;
        }

        println!("BesOS System Monitor (bes-system-monitor)");
        println!(
            "  Debian Backend:  {} | ps={} | free={} | findmnt={} | sensors={} | ss={} | renice={}",
            backend_status.libproc2_library,
            backend_status.ps_path.as_deref().unwrap_or("fallback"),
            backend_status.free_path.as_deref().unwrap_or("fallback"),
            backend_status.findmnt_path.as_deref().unwrap_or("fallback"),
            backend_status.sensors_path.as_deref().unwrap_or("thermal-sysfs"),
            backend_status.ss_path.as_deref().unwrap_or("none"),
            backend_status.renice_path.as_deref().unwrap_or("none"),
        );
        println!(
            "  Host & Uptime:   {} | Up {} | Load {:.2}, {:.2}, {:.2}",
            snap.hostname,
            backend::format_uptime(snap.uptime_secs),
            snap.load_avg.0,
            snap.load_avg.1,
            snap.load_avg.2
        );
        println!(
            "  CPU:             {:.1}% ({} logical cores, {})",
            snap.cpu_total_pct,
            snap.cpu_cores_pct.len(),
            snap.cpu_model
        );
        println!(
            "  Memory:          {} / {} ({:.1}%), Available {}, Cache {}",
            backend::format_bytes(snap.mem.used_bytes),
            backend::format_bytes(snap.mem.total_bytes),
            snap.mem.used_pct,
            backend::format_bytes(snap.mem.available_bytes),
            backend::format_bytes(snap.mem.cached_bytes),
        );
        println!(
            "  Swap / ZRAM:     {} / {} ({:.1}%){}",
            backend::format_bytes(snap.mem.swap_used_bytes),
            backend::format_bytes(snap.mem.swap_total_bytes),
            snap.mem.swap_used_pct,
            snap.mem
                .zram_summary
                .as_deref()
                .map(|z| format!(" [{}]", z))
                .unwrap_or_default()
        );
        println!(
            "  Processes:       {} total ({} running, {} threads)",
            snap.processes.len(),
            snap.running_processes,
            snap.total_threads
        );
        println!(
            "  Filesystems:     {} mounted | Disk R {} / W {}",
            snap.filesystems.len(),
            backend::format_rate(snap.disk_read_bps),
            backend::format_rate(snap.disk_write_bps)
        );
        println!(
            "  Network/Sensors: RX {} / TX {} | TCP {} (Listen {}), UDP {} | {} sensors",
            backend::format_rate(snap.net_rx_bps),
            backend::format_rate(snap.net_tx_bps),
            snap.sockets.tcp_established,
            snap.sockets.tcp_listen,
            snap.sockets.udp_total,
            snap.sensors.len()
        );
        if !cli.status {
            eprintln!(
                "[!] Graphical display server unavailable. Pass --status or --json, or launch inside a Wayland/X11 session."
            );
        }
        return;
    }

    let clamped_ms = match cli.interval_ms {
        0..=750 => 500,
        751..=1500 => 1000,
        _ => 2000,
    };
    gui::launch_monitor_gui(cli.tab, clamped_ms);
}
