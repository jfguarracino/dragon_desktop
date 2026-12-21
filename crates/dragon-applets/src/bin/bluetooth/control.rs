//! Bluetooth radio power control, BlueZ device queries, pairing/connection, and active scanning.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::config::{
    load_config, notify_desktop_shell, save_config, BluetoothDevice, SCAN_DURATION_SECS,
};
use super::hardware::{
    detect_bluetooth_state, ensure_bluetooth_backend_ready, is_process_running, run_quiet,
    set_rfkill_bt_soft,
};
use super::parse::{
    format_bluez_sink_prefix, is_valid_mac, parse_bluetoothctl_devices, parse_bluetoothctl_info,
    sort_bluetooth_devices, strip_ansi_codes,
};

/// Disables Bluetooth transmission across all controllers, persists state, and hides tray icon.
pub fn disable_bluetooth() -> anyhow::Result<()> {
    if is_process_running("bluetoothd") {
        run_quiet("bluetoothctl", &["scan", "off"]);
        run_quiet("bluetoothctl", &["power", "off"]);
    }
    run_quiet("rfkill", &["block", "bluetooth"]);
    set_rfkill_bt_soft(true);

    let mut config = load_config();
    config.enabled = false;
    config.connected_devices = 0;
    config.last_updated = Some(chrono::Utc::now().to_rfc3339());
    save_config(&config)?;
    notify_desktop_shell();
    Ok(())
}

/// Enables Bluetooth transmission across all controllers, starts BlueZ/PipeWire, and shows tray icon.
pub fn enable_bluetooth() -> anyhow::Result<()> {
    ensure_bluetooth_backend_ready();
    run_quiet("rfkill", &["unblock", "bluetooth"]);
    set_rfkill_bt_soft(false);

    // Retry up to ~1.25s while USB/HCI firmware initializes
    if is_process_running("bluetoothd") {
        for attempt in 0..6 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(250));
            }
            if run_quiet("bluetoothctl", &["power", "on"]) {
                run_quiet("bluetoothctl", &["pairable", "on"]);
                break;
            }
        }
    }

    let mut config = load_config();
    config.enabled = true;
    config.last_updated = Some(chrono::Utc::now().to_rfc3339());
    save_config(&config)?;
    notify_desktop_shell();
    Ok(())
}

/// Toggles radio state and returns the resulting boolean (`true` = enabled).
pub fn toggle_bluetooth() -> anyhow::Result<bool> {
    if detect_bluetooth_state().enabled {
        disable_bluetooth()?;
        Ok(false)
    } else {
        enable_bluetooth()?;
        Ok(true)
    }
}

pub fn enforce_default_policy() -> anyhow::Result<()> {
    if !load_config().enabled {
        disable_bluetooth()
    } else {
        enable_bluetooth()
    }
}

/// Queries all known, paired, connected, and recently discovered Bluetooth devices from BlueZ.
pub fn query_bluetooth_devices() -> Vec<BluetoothDevice> {
    if !is_process_running("bluetoothd") {
        return Vec::new();
    }
    let Ok(out) = Command::new("bluetoothctl")
        .arg("devices")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    let pairs = parse_bluetoothctl_devices(&String::from_utf8_lossy(&out.stdout));
    let mut devices = Vec::with_capacity(pairs.len());
    for (mac, name) in pairs {
        let info_out = Command::new("bluetoothctl")
            .args(["info", &mac])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        devices.push(parse_bluetoothctl_info(&mac, &name, &info_out));
    }
    sort_bluetooth_devices(&mut devices);
    devices
}

/// Routes PipeWire/PulseAudio default output sink to a newly connected Bluetooth speaker/headset.
fn route_audio_to_bluetooth_device(mac: &str) {
    let prefix = format_bluez_sink_prefix(mac);
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(250));
        if let Ok(out) = Command::new("pactl")
            .args(["list", "short", "sinks"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if let Some(sink_name) = line.split_whitespace().nth(1) {
                    if sink_name.starts_with(&prefix) {
                        run_quiet("pactl", &["set-default-sink", sink_name]);
                        return;
                    }
                }
            }
        }
    }
}

/// Connects to a Bluetooth device (auto-pairing with `NoInputNoOutput` agent & trusting when needed).
pub fn connect_bluetooth_device(
    mac: &str,
    device_name: &str,
    already_paired: bool,
    is_audio: bool,
) -> Result<String, String> {
    if !is_valid_mac(mac) {
        return Err(format!("Invalid Bluetooth address: {}", mac));
    }
    if !is_process_running("bluetoothd") {
        ensure_bluetooth_backend_ready();
        if !is_process_running("bluetoothd") {
            return Err("BlueZ daemon (bluetoothd) is not running.".to_string());
        }
    }

    let mut child = Command::new("bluetoothctl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to start bluetoothctl: {}", e))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Failed to open bluetoothctl stdin".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to open bluetoothctl stdout".to_string())?;

    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(strip_ansi_codes(&line)).is_err() {
                break;
            }
        }
    });

    let write_cmd = |s: &mut ChildStdin, cmd: &str| {
        let _ = writeln!(s, "{}", cmd);
        let _ = s.flush();
    };

    std::thread::sleep(Duration::from_millis(150));
    for cmd in ["power on", "pairable on", "agent NoInputNoOutput", "default-agent"] {
        write_cmd(&mut stdin, cmd);
    }
    std::thread::sleep(Duration::from_millis(250));
    while rx.try_recv().is_ok() {}

    if !already_paired {
        write_cmd(&mut stdin, &format!("pair {}", mac));
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut pair_err: Option<String> = None;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(line) => {
                    let lower = line.to_ascii_lowercase();
                    if lower.contains("request confirmation") || lower.contains("(yes/no)") {
                        write_cmd(&mut stdin, "yes");
                    } else if lower.contains("pairing successful")
                        || lower.contains("already exists")
                    {
                        break;
                    } else if lower.contains("failed to pair") {
                        pair_err = Some(line.trim().to_string());
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        if let Some(err) = pair_err {
            write_cmd(&mut stdin, "quit");
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("Pairing failed for {}: {}", device_name, err));
        }
    }

    write_cmd(&mut stdin, &format!("trust {}", mac));
    std::thread::sleep(Duration::from_millis(250));
    while rx.try_recv().is_ok() {}

    write_cmd(&mut stdin, &format!("connect {}", mac));
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut connected_ok = false;
    let mut connect_err: Option<String> = None;
    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(line) => {
                let lower = line.to_ascii_lowercase();
                if lower.contains("connection successful") || lower.contains("connected: yes") {
                    connected_ok = true;
                    break;
                } else if lower.contains("failed to connect") {
                    connect_err = Some(line.trim().to_string());
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    write_cmd(&mut stdin, "quit");
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();

    if !connected_ok {
        if let Ok(info) = Command::new("bluetoothctl")
            .args(["info", mac])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
        {
            connected_ok =
                parse_bluetoothctl_info(mac, device_name, &String::from_utf8_lossy(&info.stdout))
                    .connected;
        }
    }

    if connected_ok {
        if is_audio {
            route_audio_to_bluetooth_device(mac);
        }
        Ok(format!("Connected to {}", device_name))
    } else if let Some(err) = connect_err {
        if err.contains("br-connection-profile-unavailable") {
            Err(format!(
                "Audio profile unavailable for {} — ensure speaker is in pairing mode and PipeWire is running.",
                device_name
            ))
        } else {
            Err(format!("Could not connect to {}: {}", device_name, err))
        }
    } else {
        Err(format!(
            "Timed out connecting to {} — make sure the device is powered on and nearby.",
            device_name
        ))
    }
}

pub fn disconnect_bluetooth_device(mac: &str, device_name: &str) -> Result<String, String> {
    if !is_valid_mac(mac) {
        return Err(format!("Invalid Bluetooth address: {}", mac));
    }
    let out = Command::new("bluetoothctl")
        .args(["disconnect", mac])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Failed to invoke bluetoothctl: {}", e))?;
    if out.status.success() {
        Ok(format!("Disconnected from {}", device_name))
    } else {
        let msg = strip_ansi_codes(&String::from_utf8_lossy(&out.stdout));
        Err(format!("Could not disconnect {}: {}", device_name, msg.trim()))
    }
}

pub fn remove_bluetooth_device(mac: &str, device_name: &str) -> Result<String, String> {
    if !is_valid_mac(mac) {
        return Err(format!("Invalid Bluetooth address: {}", mac));
    }
    run_quiet("bluetoothctl", &["untrust", mac]);
    let out = Command::new("bluetoothctl")
        .args(["remove", mac])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Failed to invoke bluetoothctl: {}", e))?;
    if out.status.success() {
        Ok(format!("Forgot {}", device_name))
    } else {
        let msg = strip_ansi_codes(&String::from_utf8_lossy(&out.stdout));
        Err(format!("Could not forget {}: {}", device_name, msg.trim()))
    }
}

pub fn default_virtual_devices() -> Vec<BluetoothDevice> {
    vec![
        BluetoothDevice {
            mac: "E8:EE:CC:41:22:10".into(),
            name: "JBL Flip 6".into(),
            device_type: "Speaker / Audio".into(),
            icon_kind: "audio-card".into(),
            paired: false,
            trusted: false,
            connected: false,
            rssi: Some(-48),
            battery_pct: None,
            is_audio: true,
        },
        BluetoothDevice {
            mac: "94:DB:56:88:19:A2".into(),
            name: "Sony WH-1000XM5".into(),
            device_type: "Headphones / Headset".into(),
            icon_kind: "audio-headphones".into(),
            paired: true,
            trusted: true,
            connected: false,
            rssi: Some(-56),
            battery_pct: Some(85),
            is_audio: true,
        },
        BluetoothDevice {
            mac: "D4:7A:E2:10:9B:33".into(),
            name: "Logitech MX Master 3S".into(),
            device_type: "Mouse".into(),
            icon_kind: "input-mouse".into(),
            paired: false,
            trusted: false,
            connected: false,
            rssi: Some(-62),
            battery_pct: None,
            is_audio: false,
        },
    ]
}

pub struct ScanSession {
    child: Child,
    stdin: Option<ChildStdin>,
    started: Instant,
}

impl ScanSession {
    pub fn start() -> Option<Self> {
        if !is_process_running("bluetoothd") {
            return None;
        }
        let mut child = Command::new("bluetoothctl")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut stdin = child.stdin.take()?;
        for cmd in [
            "power on",
            "pairable on",
            "agent NoInputNoOutput",
            "default-agent",
            "scan on",
        ] {
            let _ = writeln!(stdin, "{}", cmd);
        }
        let _ = stdin.flush();
        Some(Self {
            child,
            stdin: Some(stdin),
            started: Instant::now(),
        })
    }

    pub fn is_expired(&self) -> bool {
        self.started.elapsed() >= Duration::from_secs(SCAN_DURATION_SECS)
    }

    pub fn stop(mut self) {
        if let Some(mut stdin) = self.stdin.take() {
            let _ = writeln!(stdin, "scan off");
            let _ = writeln!(stdin, "quit");
            let _ = stdin.flush();
        }
        std::thread::sleep(Duration::from_millis(80));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
