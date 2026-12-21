//! BesOS Network Settings — Wi-Fi, Ethernet, IPv6 & Firewall Manager (`bes-network`).
//!
//! Core Privacy, Security & Hardware Policies:
//! 1. Wi-Fi OFF by default until explicitly enabled via the master toggle switch.
//! 2. Ethernet priority auto-shutdown: whenever a wired Ethernet cable has carrier,
//!    Wi-Fi is shut down immediately (`nmcli radio wifi off`, `rfkill block wifi`, link down).
//! 3. Explicit new-network persistence choice: "Connect and Remember" vs "Connect This One Time"
//!    (ephemeral `besos-onetime-*` profile purged on disconnect/shutdown).
//! 4. IPv6 by default (`ipv6.method auto`, RFC 4941 `ipv6.ip6-privacy 2`, `ipv6.may-fail yes`).
//! 5. Zero background telemetry (probes off, randomized scan MACs, LLMNR/mDNS off) & `nftables` drop.

#[path = "network/config.rs"]
mod config;
#[path = "network/connect.rs"]
mod connect;
#[path = "network/probe.rs"]
mod probe;
#[path = "network/radio.rs"]
mod radio;
#[path = "network/snapshot.rs"]
mod snapshot;
#[cfg(test)]
#[path = "network/tests.rs"]
mod tests;
#[path = "network/ui.rs"]
mod ui;
#[path = "network/ui_actions.rs"]
mod ui_actions;
#[path = "network/ui_dialog.rs"]
mod ui_dialog;
#[path = "network/ui_events.rs"]
mod ui_events;
#[path = "network/ui_render.rs"]
mod ui_render;

use std::path::Path;
use std::thread;
use std::time::Duration;

use dragon_ui::gtk_sys::is_gui_available;
use clap::Parser;

use config::{load_config, save_config, NetworkSnapshot};
use connect::{connect_wifi_network, disconnect_wifi, forget_wifi_network};
use probe::scan_sysfs_interfaces;
use radio::{
    enable_wifi_hardware, enforce_daemon_tick, enforce_network_policy, shut_down_wifi_hardware,
};
use snapshot::collect_network_snapshot;
use ui::launch_gui;

#[derive(Parser, Debug)]
#[command(
    name = "bes-network",
    author = "BesOS Project",
    version = "0.1.0",
    about = "BesOS Network Settings (Wi-Fi, Ethernet, IPv6 & Firewall Manager)"
)]
struct Cli {
    /// Print current network, Ethernet, Wi-Fi, IPv6, and firewall status
    #[arg(short, long)]
    status: bool,

    /// Turn Wi-Fi radio ON (blocked if an Ethernet cable is plugged in)
    #[arg(long)]
    wifi_on: bool,

    /// Turn Wi-Fi radio OFF (canonical default state)
    #[arg(long)]
    wifi_off: bool,

    /// Scan and list nearby Wi-Fi networks
    #[arg(long)]
    scan: bool,

    /// Connect to a Wi-Fi network SSID
    #[arg(long)]
    connect: Option<String>,

    /// Passphrase for --connect (omit for open networks)
    #[arg(long)]
    password: Option<String>,

    /// Save the network permanently when using --connect ("Connect and Remember")
    #[arg(long)]
    remember: bool,

    /// Use an ephemeral connection when using --connect ("Connect This One Time")
    #[arg(long)]
    one_time: bool,

    /// Disconnect active Wi-Fi connection (and purge if one-time)
    #[arg(long)]
    disconnect: bool,

    /// Forget a remembered Wi-Fi connection by SSID
    #[arg(long)]
    forget: Option<String>,

    /// Apply and enforce startup network/Wi-Fi/Ethernet/firewall policies
    #[arg(long)]
    apply: bool,

    /// Run background policy daemon (auto-disables Wi-Fi on Ethernet plug-in & cleans one-time profiles)
    #[arg(long)]
    daemon: bool,

    /// Force headless CLI status output even if GUI is available
    #[arg(long)]
    cli: bool,
}

fn run_policy_daemon() {
    let mut cfg = load_config();
    let _ = enforce_network_policy(&mut cfg);
    loop {
        thread::sleep(Duration::from_secs(2));
        let mut cur = load_config();
        let _ = enforce_daemon_tick(&mut cur);
    }
}

fn print_status_report(snap: &NetworkSnapshot) {
    println!("================================================================================");
    println!("                        BesOS Network Settings Status                           ");
    println!("================================================================================");
    println!(
        "  Wi-Fi Radio:       {}",
        if snap.ethernet_plugged_in {
            "OFF (Auto-disabled — Ethernet cable plugged in)"
        } else if snap.wifi_radio_on {
            "ON"
        } else {
            "OFF (Default)"
        }
    );
    if let Some(ref ssid) = snap.active_wifi_ssid {
        println!(
            "  Active Wi-Fi:      {}{}",
            ssid,
            if snap.active_wifi_one_time {
                " (One-Time)"
            } else {
                " (Remembered)"
            }
        );
    }
    if snap.ethernet_ifaces.is_empty() {
        println!("  Ethernet Ports:    None detected");
    } else {
        for eth in &snap.ethernet_ifaces {
            let state = if eth.carrier { "CONNECTED" } else { "Unplugged" };
            let spd = eth
                .speed_mbps
                .map(|m| format!(" ({} Mb/s)", m))
                .unwrap_or_default();
            println!("  Ethernet [{}]:   {}{}", eth.name, state, spd);
            if let Some(ref v6) = eth.ipv6 {
                println!("    IPv6:            {}", v6);
            }
            if let Some(ref v4) = eth.ipv4 {
                println!("    IPv4:            {}", v4);
            }
        }
    }
    println!(
        "  IPv6 Default:      {}",
        if snap.ipv6_preferred {
            "ENABLED (RFC 4941 privacy)"
        } else {
            "Disabled"
        }
    );
    println!(
        "  Firewall:          {}",
        if snap.firewall_active {
            "ACTIVE (nftables inet default-drop)"
        } else {
            "Inactive"
        }
    );
    println!(
        "  Zero Telemetry:    {}",
        if snap.zero_telemetry_active {
            "ACTIVE (connectivity probes off, scan MAC randomized)"
        } else {
            "Standard"
        }
    );
    println!("================================================================================");
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let mut cfg = load_config();

    if cli.daemon {
        run_policy_daemon();
        return Ok(());
    }

    if cli.apply {
        let eth_disabled = enforce_network_policy(&mut cfg);
        if eth_disabled {
            println!("Ethernet cable detected — Wi-Fi shut down automatically.");
        } else if !cfg.wifi_enabled {
            println!("Wi-Fi enforced OFF (default policy).");
        }
        return Ok(());
    }

    if cli.wifi_off {
        shut_down_wifi_hardware();
        cfg.wifi_enabled = false;
        save_config(&cfg)?;
        println!("Wi-Fi turned OFF.");
        return Ok(());
    }

    if cli.wifi_on {
        let (eths, _) = scan_sysfs_interfaces(Path::new("/sys/class/net"));
        if eths.iter().any(|e| e.carrier) && cfg.eth_auto_disables_wifi {
            shut_down_wifi_hardware();
            cfg.wifi_enabled = false;
            save_config(&cfg)?;
            println!("Ethernet cable is plugged in — Wi-Fi remains OFF automatically.");
            return Ok(());
        }
        // Save intent before enabling hardware so background daemon never races against toggle
        cfg.wifi_enabled = true;
        save_config(&cfg)?;
        if let Err(e) = enable_wifi_hardware() {
            cfg.wifi_enabled = false;
            let _ = save_config(&cfg);
            return Err(anyhow::anyhow!(e));
        }
        println!("Wi-Fi turned ON.");
        return Ok(());
    }

    if cli.disconnect {
        let (_, wifis) = scan_sysfs_interfaces(Path::new("/sys/class/net"));
        disconnect_wifi(wifis.first().map(String::as_str));
        println!("Disconnected from Wi-Fi.");
        return Ok(());
    }

    if let Some(ssid) = cli.forget {
        if forget_wifi_network(&ssid) {
            println!("Forgot saved Wi-Fi network '{}'.", ssid);
        } else {
            println!("No saved profile found for '{}'.", ssid);
        }
        return Ok(());
    }

    if let Some(ssid) = cli.connect {
        let remember = if cli.one_time { false } else { cli.remember };
        let (_, wifis) = scan_sysfs_interfaces(Path::new("/sys/class/net"));
        match connect_wifi_network(
            &ssid,
            cli.password.as_deref(),
            remember,
            wifis.first().map(String::as_str),
        ) {
            Ok(msg) => println!("{}", msg),
            Err(err) => {
                eprintln!("Error: {}", err);
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    if cli.scan {
        let snap = collect_network_snapshot(true);
        if snap.networks.is_empty() {
            println!(
                "No Wi-Fi networks discovered (Wi-Fi radio {}).",
                if snap.wifi_radio_on { "ON" } else { "OFF" }
            );
        } else {
            for n in &snap.networks {
                let tag = if n.active { "*" } else { " " };
                let rem = if n.one_time {
                    "one-time"
                } else if n.remembered {
                    "remembered"
                } else {
                    "new"
                };
                println!(
                    "{} {:<28} {:>3}%  {:<12} [{}]",
                    tag, n.ssid, n.signal, n.security, rem
                );
            }
        }
        return Ok(());
    }

    if cli.status || cli.cli || !is_gui_available() {
        let snap = collect_network_snapshot(false);
        print_status_report(&snap);
        return Ok(());
    }

    launch_gui();
    Ok(())
}
