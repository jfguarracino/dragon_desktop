//! Shared telemetry data models, constants, Debian backend probing, and command runner.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::proc2::{is_libsensors_available, libproc2_api};

pub const HISTORY_CAPACITY: usize = 60;

pub const SIGTERM: i32 = 15;
pub const SIGKILL: i32 = 9;
pub const SIGSTOP: i32 = 19;
pub const SIGCONT: i32 = 18;

/// Availability report for the Debian monitoring backend stack.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DebianBackendStatus {
    pub libproc2_library: String,
    pub libsensors_available: bool,
    pub ps_path: Option<String>,
    pub free_path: Option<String>,
    pub findmnt_path: Option<String>,
    pub sensors_path: Option<String>,
    pub renice_path: Option<String>,
    pub ss_path: Option<String>,
    pub ip_path: Option<String>,
}

impl DebianBackendStatus {
    pub fn summary_badge(&self) -> String {
        let mut parts = Vec::new();
        if self.libproc2_library.contains("libproc2") || self.ps_path.is_some() {
            parts.push("Debian procps/libproc2");
        } else {
            parts.push("procfs fallback");
        }
        if self.findmnt_path.is_some() {
            parts.push("findmnt");
        }
        if self.sensors_path.is_some() || self.libsensors_available {
            parts.push("lm-sensors");
        }
        if self.ss_path.is_some() {
            parts.push("iproute2/ss");
        }
        if self.renice_path.is_some() {
            parts.push("renice");
        }
        parts.join(" · ")
    }
}

fn find_non_busybox_bin(candidates: &[&str]) -> Option<String> {
    for &path in candidates {
        let p = Path::new(path);
        if !p.exists() {
            continue;
        }
        if let Ok(target) = fs::read_link(p) {
            if target.to_string_lossy().contains("busybox") {
                continue;
            }
        }
        return Some(path.to_string());
    }
    None
}

/// Executes a CLI command under `LC_ALL=C` and returns its UTF-8 stdout on exit status 0.
pub(super) fn run_c_locale_cmd(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin)
        .env("LC_ALL", "C")
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Probes all Debian monitoring libraries and CLI backends installed on the system.
pub fn probe_debian_backend() -> DebianBackendStatus {
    let libproc2_library = libproc2_api()
        .map(|a| a.library_name.to_string())
        .unwrap_or_else(|| "built-in /proc fallback".to_string());
    DebianBackendStatus {
        libproc2_library,
        libsensors_available: is_libsensors_available(),
        ps_path: find_non_busybox_bin(&["/usr/bin/ps", "/bin/ps"]),
        free_path: find_non_busybox_bin(&["/usr/bin/free", "/bin/free"]),
        findmnt_path: find_non_busybox_bin(&["/usr/bin/findmnt", "/bin/findmnt"]),
        sensors_path: find_non_busybox_bin(&["/usr/bin/sensors"]),
        renice_path: find_non_busybox_bin(&["/usr/bin/renice"]),
        ss_path: find_non_busybox_bin(&["/usr/bin/ss", "/sbin/ss", "/usr/sbin/ss"]),
        ip_path: find_non_busybox_bin(&["/usr/bin/ip", "/sbin/ip", "/usr/sbin/ip"]),
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MemorySnapshot {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub shared_bytes: u64,
    pub cached_bytes: u64,
    pub available_bytes: u64,
    pub used_pct: f64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub swap_free_bytes: u64,
    pub swap_used_pct: f64,
    pub zram_summary: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProcessEntry {
    pub pid: u32,
    pub ppid: u32,
    pub user: String,
    pub state: String,
    pub cpu_pct: f64,
    pub mem_pct: f64,
    pub rss_bytes: u64,
    pub vsz_bytes: u64,
    pub threads: u32,
    pub nice: i32,
    pub elapsed: String,
    pub name: String,
    pub cmdline: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FilesystemEntry {
    pub target: String,
    pub source: String,
    pub fstype: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub avail_bytes: u64,
    pub used_pct: f64,
    pub read_only: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetInterfaceEntry {
    pub name: String,
    pub kind: String,
    pub is_up: bool,
    pub ipv4: Option<String>,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub rx_total_bytes: u64,
    pub tx_total_bytes: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SocketSummary {
    pub tcp_established: usize,
    pub tcp_listen: usize,
    pub tcp_other: usize,
    pub udp_total: usize,
    pub listening_ports: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SensorEntry {
    pub chip: String,
    pub label: String,
    pub kind: String,
    pub value: f64,
    pub unit: String,
    pub max_value: Option<f64>,
    pub crit_value: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MonitorSnapshot {
    pub hostname: String,
    pub cpu_model: String,
    pub cpu_freq_mhz: Option<f64>,
    pub uptime_secs: f64,
    pub load_avg: (f64, f64, f64),
    pub cpu_total_pct: f64,
    pub cpu_cores_pct: Vec<f64>,
    pub mem: MemorySnapshot,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    pub processes: Vec<ProcessEntry>,
    pub running_processes: usize,
    pub total_threads: u64,
    pub filesystems: Vec<FilesystemEntry>,
    pub net_interfaces: Vec<NetInterfaceEntry>,
    pub sockets: SocketSummary,
    pub sensors: Vec<SensorEntry>,
    pub cpu_history: Vec<f64>,
    pub mem_history: Vec<f64>,
    pub swap_history: Vec<f64>,
    pub net_rx_history: Vec<f64>,
    pub net_tx_history: Vec<f64>,
    pub disk_read_history: Vec<f64>,
    pub disk_write_history: Vec<f64>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CpuJiffies {
    pub total: u64,
    pub idle: u64,
}

impl CpuJiffies {
    pub fn delta_pct(prev: Self, curr: Self) -> f64 {
        let dt = curr.total.saturating_sub(prev.total);
        if dt == 0 {
            return 0.0;
        }
        let di = curr.idle.saturating_sub(prev.idle).min(dt);
        let busy = dt.saturating_sub(di);
        ((busy as f64) * 100.0 / (dt as f64)).clamp(0.0, 100.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessScope {
    All,
    Mine,
    Active,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessSortColumn {
    Cpu,
    Memory,
    Pid,
    Name,
    Threads,
}
