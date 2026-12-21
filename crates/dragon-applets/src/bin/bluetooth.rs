//! BesOS Bluetooth Manager, Device Discovery & Audio Pairing Engine (`bes-bluetooth`).
//!
//! Privacy-first invariant: Bluetooth stays disabled by default (`enabled = false`) to prevent
//! passive MAC address beaconing and unnecessary battery drain. Enabling on demand verifies
//! BlueZ (`bluetoothd`) and PipeWire/WirePlumber A2DP audio readiness, unblocks rfkill, notifies
//! the desktop tray (`SIGUSR1`), and discovers nearby speakers, headphones, and peripherals.

#[path = "bluetooth/config.rs"]
mod config;
#[path = "bluetooth/control.rs"]
mod control;
#[path = "bluetooth/hardware.rs"]
mod hardware;
#[path = "bluetooth/parse.rs"]
mod parse;
#[cfg(test)]
#[path = "bluetooth/tests.rs"]
mod tests;
#[path = "bluetooth/ui.rs"]
mod ui;
#[path = "bluetooth/ui_callbacks.rs"]
mod ui_callbacks;
#[path = "bluetooth/ui_render.rs"]
mod ui_render;

use std::time::Duration;

use clap::Parser;

use config::{sync_tray_state, BluetoothDevice};
use control::{
    connect_bluetooth_device, disable_bluetooth, disconnect_bluetooth_device, enable_bluetooth,
    enforce_default_policy, query_bluetooth_devices, remove_bluetooth_device, toggle_bluetooth,
    ScanSession,
};
use hardware::{
    detect_bluetooth_state, is_audio_bluetooth_stack_ready, is_bluez_daemon_running,
};
use ui::run_gui;

#[derive(Parser, Debug)]
#[command(
    name = "bes-bluetooth",
    author = "BesOS Project",
    version = "0.2.0",
    about = "BesOS Bluetooth: Nearby device discovery, audio pairing & privacy-first radio control"
)]
struct Cli {
    /// Show current Bluetooth hardware, firmware, and radio status
    #[arg(short, long)]
    status: bool,

    /// Turn Bluetooth radio ON (Enable)
    #[arg(long)]
    enable: bool,

    /// Turn Bluetooth radio OFF (Disable — privacy protected)
    #[arg(long)]
    disable: bool,

    /// Toggle between enabled and disabled states
    #[arg(short, long)]
    toggle: bool,

    /// Scan for nearby Bluetooth devices (6 seconds) and print results
    #[arg(long)]
    scan: bool,

    /// List currently known, paired, and connected Bluetooth devices
    #[arg(long)]
    devices: bool,

    /// Pair, trust, and connect to a Bluetooth device by MAC address
    #[arg(long, value_name = "MAC")]
    connect: Option<String>,

    /// Disconnect a Bluetooth device by MAC address
    #[arg(long, value_name = "MAC")]
    disconnect: Option<String>,

    /// Forget/remove a paired Bluetooth device by MAC address
    #[arg(long, value_name = "MAC")]
    forget: Option<String>,

    /// Perform a deep diagnostic check of Bluetooth firmware and driver assets
    #[arg(long)]
    check_firmware: bool,

    /// Enforce the default-disabled privacy policy or persisted setting
    #[arg(long)]
    enforce_default: bool,

    /// Force command-line mode even when graphical display server is active
    #[arg(long)]
    cli: bool,
}

fn print_device_rows(devs: &[BluetoothDevice], empty_msg: &str) {
    if devs.is_empty() {
        println!("{}", empty_msg);
    } else {
        for d in devs {
            println!(
                "  {}  {}  ({})  {}",
                d.mac,
                d.name,
                d.device_type,
                d.status_badge()
            );
        }
    }
}

fn run_cli_interactive() -> anyhow::Result<()> {
    let state = detect_bluetooth_state();
    println!("=== BesOS Bluetooth Manager (Command-Line Mode) ===");
    println!("Privacy Standard: Disabled by default");
    println!(
        "Radio Status:     {}",
        if state.enabled {
            "ENABLED (Radio Active)"
        } else {
            "DISABLED (Radio Off)"
        }
    );
    println!(
        "Hardware Status:  {}",
        if state.hardware_present {
            "Detected"
        } else {
            "None Detected"
        }
    );
    println!(
        "BlueZ Daemon:     {}",
        if is_bluez_daemon_running() {
            "Active"
        } else {
            "Inactive"
        }
    );
    println!(
        "Audio Stack:      {}",
        if is_audio_bluetooth_stack_ready() {
            "PipeWire + WirePlumber A2DP Ready"
        } else {
            "Standby"
        }
    );

    if let Some(a) = state.adapters.first() {
        println!("  • Controller:   {}", a.name);
        println!("  • Type:         {}", a.adapter_type);
        println!("  • Bus:          {}", a.bus);
        if let Some(ref addr) = a.address {
            println!("  • Address:      {}", addr);
        }
        println!(
            "  • Soft Blocked: {}",
            if a.soft_blocked { "Yes (rfkill=1)" } else { "No" }
        );
        println!(
            "  • Hard Blocked: {}",
            if a.hard_blocked { "Yes" } else { "No" }
        );
    }

    if state.enabled {
        let devs = query_bluetooth_devices();
        println!("\nNearby & Connected Devices ({}):", devs.len());
        for d in &devs {
            println!(
                "  • {} ({}) - {} {}",
                d.name,
                d.mac,
                d.device_type,
                d.status_badge()
            );
        }
    }

    println!(
        "\nOptions: Use --enable, --disable, --scan, --devices, --connect <MAC>, or --disconnect <MAC>."
    );
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    if cli.enforce_default {
        enforce_default_policy()?;
        println!("✓ BesOS Bluetooth privacy policy enforced: default is disabled.");
        return Ok(());
    }
    if cli.enable {
        enable_bluetooth()?;
        println!("✓ Bluetooth radio enabled (BlueZ active, tray icon enabled).");
        return Ok(());
    }
    if cli.disable {
        disable_bluetooth()?;
        println!("✓ Bluetooth radio disabled (blocked — privacy protected).");
        return Ok(());
    }
    if cli.toggle {
        if toggle_bluetooth()? {
            println!("✓ Bluetooth toggled ON (enabled).");
        } else {
            println!("✓ Bluetooth toggled OFF (disabled).");
        }
        return Ok(());
    }

    if cli.scan {
        enable_bluetooth()?;
        println!("Scanning for nearby Bluetooth devices (6s)...");
        if let Some(sess) = ScanSession::start() {
            std::thread::sleep(Duration::from_secs(6));
            sess.stop();
        }
        print_device_rows(
            &query_bluetooth_devices(),
            "No nearby Bluetooth devices found.",
        );
        return Ok(());
    }

    if cli.devices {
        print_device_rows(&query_bluetooth_devices(), "No known Bluetooth devices.");
        return Ok(());
    }

    if let Some(mac) = cli.connect {
        let devs = query_bluetooth_devices();
        let existing = devs.iter().find(|d| d.mac.eq_ignore_ascii_case(&mac));
        let name = existing.map(|d| d.name.as_str()).unwrap_or(&mac);
        let paired = existing.is_some_and(|d| d.paired);
        let is_audio = existing.is_none_or(|d| d.is_audio);
        match connect_bluetooth_device(&mac, name, paired, is_audio) {
            Ok(msg) => {
                let conn_cnt = query_bluetooth_devices()
                    .iter()
                    .filter(|d| d.connected)
                    .count() as u32;
                sync_tray_state(true, conn_cnt);
                println!("✓ {}", msg);
            }
            Err(err) => {
                eprintln!("✗ {}", err);
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    if let Some(mac) = cli.disconnect {
        match disconnect_bluetooth_device(&mac, &mac) {
            Ok(msg) => {
                let conn_cnt = query_bluetooth_devices()
                    .iter()
                    .filter(|d| d.connected)
                    .count() as u32;
                sync_tray_state(detect_bluetooth_state().enabled, conn_cnt);
                println!("✓ {}", msg);
            }
            Err(err) => {
                eprintln!("✗ {}", err);
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    if let Some(mac) = cli.forget {
        match remove_bluetooth_device(&mac, &mac) {
            Ok(msg) => println!("✓ {}", msg),
            Err(err) => {
                eprintln!("✗ {}", err);
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    if cli.check_firmware {
        let state = detect_bluetooth_state();
        println!("=== Bluetooth Hardware & Firmware Diagnostics ===");
        println!("Hardware Present:       {}", state.hardware_present);
        println!("BlueZ Daemon Active:    {}", is_bluez_daemon_running());
        println!("PipeWire A2DP Ready:    {}", is_audio_bluetooth_stack_ready());
        println!("Firmware Detected:      {}", state.firmware_info.detected);
        println!("Firmware Vendors:       {:?}", state.firmware_info.vendors);
        println!(
            "Firmware Files Found:   {}",
            state.firmware_info.firmware_files_count
        );
        println!(
            "Loaded Driver Modules:  {:?}",
            state.firmware_info.loaded_driver_modules
        );
        println!("Summary:                {}", state.firmware_info.summary);
        return Ok(());
    }

    if cli.status {
        let state = detect_bluetooth_state();
        println!("BesOS Bluetooth Status:");
        println!(
            "  Radio State:      {}",
            if state.enabled { "Enabled" } else { "Disabled" }
        );
        println!("  Hardware Present: {}", state.hardware_present);
        println!("  BlueZ Daemon:     {}", is_bluez_daemon_running());
        println!("  PipeWire A2DP:    {}", is_audio_bluetooth_stack_ready());
        if let Some(a) = state.adapters.first() {
            println!("  Adapter:          {} ({})", a.name, a.bus);
            println!("  Blocked (rfkill): {}", a.soft_blocked);
        }
        println!(
            "  Firmware:         {}",
            if state.firmware_info.detected {
                "Available"
            } else {
                "Not Found"
            }
        );
        println!("  Default Policy:   Disabled by default");
        return Ok(());
    }

    if cli.cli {
        return run_cli_interactive();
    }

    run_gui(run_cli_interactive)
}
