//! Sysfs Bluetooth adapter discovery, RFKill inspection, firmware inventory, and service readiness.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::config::{load_config, BluetoothAdapter, BluetoothFirmwareInfo, BluetoothState};

pub fn run_quiet(bin: &str, args: &[&str]) -> bool {
    Command::new(bin)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn spawn_detached(bin: &str, args: &[&str]) {
    let _ = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn set_rfkill_bt_soft(blocked: bool) {
    let val = if blocked { "1" } else { "0" };
    if let Ok(entries) = fs::read_dir("/sys/class/rfkill") {
        for entry in entries.flatten() {
            let path = entry.path();
            if fs::read_to_string(path.join("type")).is_ok_and(|t| t.trim() == "bluetooth") {
                let _ = fs::write(path.join("soft"), val);
            }
        }
    }
}

/// Checks whether any process matching `needle` is currently running via `/proc`.
pub fn is_process_running(needle: &str) -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    for ent in entries.flatten() {
        let Some(name) = ent.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !name.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Ok(bytes) = fs::read(ent.path().join("cmdline")) {
            if !bytes.is_empty() && String::from_utf8_lossy(&bytes).contains(needle) {
                return true;
            }
        }
    }
    false
}

fn is_virtual_bt_present() -> bool {
    std::env::var("BESOS_VIRTUAL_BLUETOOTH").is_ok_and(|v| !v.is_empty() && v != "none")
}

pub fn is_bluez_daemon_running() -> bool {
    is_virtual_bt_present() || is_process_running("bluetoothd")
}

pub fn is_audio_bluetooth_stack_ready() -> bool {
    is_virtual_bt_present() || (is_process_running("pipewire") && is_process_running("wireplumber"))
}

/// Ensures BlueZ (`bluetoothd`) and PipeWire/WirePlumber are running when enabling Bluetooth.
pub fn ensure_bluetooth_backend_ready() {
    run_quiet(
        "modprobe",
        &[
            "-abq",
            "bluetooth",
            "btusb",
            "btintel",
            "btrtl",
            "btbcm",
            "btmtk",
            "btqca",
            "ath3k",
            "rfcomm",
            "bnep",
            "hidp",
        ],
    );

    if !is_process_running("bluetoothd") {
        run_quiet("systemctl", &["start", "bluetooth.service"]);
        if !is_process_running("bluetoothd") {
            for cand in ["/usr/sbin/bluetoothd", "/usr/libexec/bluetooth/bluetoothd"] {
                if Path::new(cand).exists() {
                    spawn_detached(cand, &["--experimental"]);
                    break;
                }
            }
        }
        // Brief settle wait so bluetoothd claims org.bluez on system D-Bus
        for _ in 0..10 {
            if is_process_running("bluetoothd") {
                std::thread::sleep(Duration::from_millis(120));
                break;
            }
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    // Ensure PipeWire + WirePlumber are active so A2DP Sink UUIDs register for speakers
    if !is_process_running("pipewire") {
        run_quiet(
            "systemctl",
            &["--user", "start", "pipewire", "pipewire-pulse", "wireplumber"],
        );
        if !is_process_running("pipewire") && Path::new("/usr/bin/pipewire").exists() {
            spawn_detached("/usr/bin/pipewire", &[]);
            std::thread::sleep(Duration::from_millis(150));
            if Path::new("/usr/bin/pipewire-pulse").exists() {
                spawn_detached("/usr/bin/pipewire-pulse", &[]);
            }
            if Path::new("/usr/bin/wireplumber").exists() {
                spawn_detached("/usr/bin/wireplumber", &[]);
            }
        }
    } else if !is_process_running("wireplumber") && Path::new("/usr/bin/wireplumber").exists() {
        spawn_detached("/usr/bin/wireplumber", &[]);
    }
}

fn read_u32_flag(path: &Path, default: u32) -> bool {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(default)
        == 1
}

fn check_adapter_rfkill(adapter_path: &Path) -> (bool, bool) {
    if let Ok(entries) = fs::read_dir(adapter_path) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with("rfkill") {
                let p = entry.path();
                return (read_u32_flag(&p.join("soft"), 1), read_u32_flag(&p.join("hard"), 0));
            }
        }
    }
    if let Ok(output) = Command::new("rfkill").args(["list", "bluetooth"]).output() {
        let text = String::from_utf8_lossy(&output.stdout);
        return (
            text.contains("Soft blocked: yes"),
            text.contains("Hard blocked: yes"),
        );
    }
    (true, false)
}

fn virtual_bluetooth_state(mode: &str) -> Option<BluetoothState> {
    match mode {
        "none" => Some(BluetoothState {
            hardware_present: false,
            adapters: Vec::new(),
            firmware_info: BluetoothFirmwareInfo {
                detected: false,
                vendors: Vec::new(),
                firmware_files_count: 0,
                loaded_driver_modules: Vec::new(),
                summary: "No Bluetooth firmware or hardware detected.".to_string(),
            },
            enabled: false,
            default_is_disabled: true,
        }),
        "intel_disabled" => Some(BluetoothState {
            hardware_present: true,
            adapters: vec![BluetoothAdapter {
                name: "hci0".into(),
                address: Some("00:1A:7D:DA:71:13".into()),
                adapter_type: "Primary Controller (BR/EDR/LE)".into(),
                bus: "USB (3-10:1.0)".into(),
                soft_blocked: true,
                hard_blocked: false,
                powered: false,
            }],
            firmware_info: BluetoothFirmwareInfo {
                detected: true,
                vendors: vec!["Intel".into()],
                firmware_files_count: 24,
                loaded_driver_modules: vec!["btusb".into(), "btintel".into(), "bluetooth".into()],
                summary: "Intel Bluetooth firmware found (ibt-*.sfi/ddc). Driver 'btusb' active."
                    .into(),
            },
            enabled: false,
            default_is_disabled: true,
        }),
        "realtek_enabled" => Some(BluetoothState {
            hardware_present: true,
            adapters: vec![BluetoothAdapter {
                name: "hci0".into(),
                address: Some("00:E0:4C:12:34:56".into()),
                adapter_type: "Primary Controller (BR/EDR/LE)".into(),
                bus: "USB (1-4:1.0)".into(),
                soft_blocked: false,
                hard_blocked: false,
                powered: true,
            }],
            firmware_info: BluetoothFirmwareInfo {
                detected: true,
                vendors: vec!["Realtek".into()],
                firmware_files_count: 14,
                loaded_driver_modules: vec!["btusb".into(), "btrtl".into(), "bluetooth".into()],
                summary: "Realtek Bluetooth firmware found (rtl_bt/*.bin). Driver 'btusb' active."
                    .into(),
            },
            enabled: true,
            default_is_disabled: true,
        }),
        _ => None,
    }
}

/// Probes kernel sysfs interfaces, rfkill states, and firmware repositories for a live snapshot.
pub fn detect_bluetooth_state() -> BluetoothState {
    if let Ok(val) = std::env::var("BESOS_VIRTUAL_BLUETOOTH") {
        if let Some(st) = virtual_bluetooth_state(&val) {
            return st;
        }
    }

    let mut adapters = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/bluetooth") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("hci") || name.contains(':') {
                continue;
            }
            let adapter_path = entry.path();
            let address = fs::read_to_string(adapter_path.join("address"))
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let type_num = fs::read_to_string(adapter_path.join("type"))
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok())
                .unwrap_or(1);
            let adapter_type = match type_num {
                1 => "Primary Controller (BR/EDR/LE)".to_string(),
                2 => "AMP (Alternate MAC/PHY)".to_string(),
                _ => format!("Bluetooth Controller (Type {})", type_num),
            };
            let bus = fs::read_link(adapter_path.join("device"))
                .map(|target| {
                    let s = target.to_string_lossy();
                    if s.contains("usb") {
                        "USB Wireless Interface"
                    } else if s.contains("pci") {
                        "PCIe Integrated Bus"
                    } else {
                        "Internal Bus"
                    }
                    .to_string()
                })
                .unwrap_or_else(|_| "System Bus".to_string());
            let (soft_blocked, hard_blocked) = check_adapter_rfkill(&adapter_path);
            adapters.push(BluetoothAdapter {
                name,
                address,
                adapter_type,
                bus,
                soft_blocked,
                hard_blocked,
                powered: !soft_blocked && !hard_blocked,
            });
        }
    }

    if adapters.is_empty() {
        if let Ok(entries) = fs::read_dir("/sys/class/rfkill") {
            for entry in entries.flatten() {
                let path = entry.path();
                if fs::read_to_string(path.join("type")).is_ok_and(|t| t.trim() == "bluetooth") {
                    let name = fs::read_to_string(path.join("name"))
                        .unwrap_or_else(|_| "Bluetooth Adapter".into())
                        .trim()
                        .to_string();
                    let soft = read_u32_flag(&path.join("soft"), 1);
                    let hard = read_u32_flag(&path.join("hard"), 0);
                    adapters.push(BluetoothAdapter {
                        name,
                        address: None,
                        adapter_type: "Wireless Bluetooth Adapter".into(),
                        bus: "RFKill Subsystem".into(),
                        soft_blocked: soft,
                        hard_blocked: hard,
                        powered: !soft && !hard,
                    });
                }
            }
        }
    }

    let hardware_present = !adapters.is_empty();
    let firmware_info = inspect_bluetooth_firmware();
    let enabled = if hardware_present {
        adapters.iter().any(|a| !a.soft_blocked && !a.hard_blocked)
    } else {
        load_config().enabled
    };

    BluetoothState {
        hardware_present,
        adapters,
        firmware_info,
        enabled,
        default_is_disabled: true,
    }
}

/// Scans `/lib/firmware` for vendor Bluetooth blobs and `/sys/module/` for active drivers.
pub fn inspect_bluetooth_firmware() -> BluetoothFirmwareInfo {
    let mut vendors = Vec::new();
    let mut firmware_files_count = 0usize;

    let fw_root = Path::new("/lib/firmware");
    type FwSpec = (&'static str, &'static str, fn(&str) -> bool);
    let specs: &[FwSpec] = &[
        ("Intel", "intel", |n| n.starts_with("ibt-")),
        ("Realtek", "rtl_bt", |_| true),
        ("Broadcom", "brcm", |n| n.contains("BCM") || n.contains("bt")),
        ("MediaTek", "mediatek", |n| n.starts_with("BT_")),
        ("Qualcomm", "qca", |_| true),
    ];
    for &(vendor, subdir, matches) in specs {
        if let Ok(entries) = fs::read_dir(fw_root.join(subdir)) {
            let count = entries
                .flatten()
                .filter(|e| matches(&e.file_name().to_string_lossy()))
                .count();
            if count > 0 {
                vendors.push(vendor.to_string());
                firmware_files_count += count;
            }
        }
    }

    const CANDIDATE_MODULES: &[&str] = &[
        "btusb", "btintel", "btrtl", "btbcm", "btmtk", "btqca", "bluetooth",
    ];
    let loaded_driver_modules: Vec<String> = CANDIDATE_MODULES
        .iter()
        .filter(|m| Path::new("/sys/module").join(m).exists())
        .map(|m| (*m).to_string())
        .collect();

    let detected = !vendors.is_empty() || !loaded_driver_modules.is_empty();
    let summary = if detected {
        let v_str = if vendors.is_empty() {
            "Standard Driver".to_string()
        } else {
            vendors.join(", ")
        };
        let m_str = if loaded_driver_modules.is_empty() {
            "no modules active".to_string()
        } else {
            loaded_driver_modules.join(", ")
        };
        format!(
            "Firmware assets available for: {} ({} files). Active drivers: {}.",
            v_str, firmware_files_count, m_str
        )
    } else {
        "No Bluetooth firmware packages or active driver modules detected.".to_string()
    };

    BluetoothFirmwareInfo {
        detected,
        vendors,
        firmware_files_count,
        loaded_driver_modules,
        summary,
    }
}
