//! Stateful live telemetry sampler maintaining previous kernel counters and 60-tick ring buffers.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::proc2::{query_clock_hertz, query_cpu_count, query_loadavg, query_uptime_secs};

use super::cpu_mem::{
    read_cpu_freq_mhz, read_cpu_model, read_hostname, read_proc_stat_jiffies, read_zram_summary,
    sample_debian_free, sample_proc_meminfo,
};
use super::fs_disk::{
    parse_proc_diskstats_sectors, sample_debian_findmnt, sample_proc_mounts_fallback,
};
use super::model::{
    probe_debian_backend, CpuJiffies, DebianBackendStatus, FilesystemEntry, MonitorSnapshot,
    NetInterfaceEntry, ProcessEntry, SensorEntry, SocketSummary, HISTORY_CAPACITY,
};
use super::net_sensors::{
    classify_net_interface, parse_proc_net_dev, sample_debian_ip_addrs, sample_debian_ss,
    sample_ipv4_getifaddrs_fallback, sample_sensors,
};
use super::process::{
    read_pid_cmdline, read_pid_cpu_ticks, sample_debian_ps, sample_proc_processes_fallback,
};

/// Stateful live system telemetry sampler maintaining previous counters & 60-tick histories.
pub struct MonitorSampler {
    backend: DebianBackendStatus,
    hostname: String,
    cpu_model: String,
    clock_hz: u64,
    cpu_count: usize,
    prev_total_cpu: Option<CpuJiffies>,
    prev_core_cpu: Vec<CpuJiffies>,
    prev_pid_ticks: HashMap<u32, u64>,
    prev_net_bytes: HashMap<String, (u64, u64)>,
    prev_disk_sectors: Option<(u64, u64)>,
    prev_sample_time: Option<Instant>,
    slow_tick_counter: u32,
    cached_filesystems: Vec<FilesystemEntry>,
    cached_sensors: Vec<SensorEntry>,
    cached_sockets: SocketSummary,
    cached_ipv4: HashMap<String, String>,
    cpu_history: VecDeque<f64>,
    mem_history: VecDeque<f64>,
    swap_history: VecDeque<f64>,
    net_rx_history: VecDeque<f64>,
    net_tx_history: VecDeque<f64>,
    disk_read_history: VecDeque<f64>,
    disk_write_history: VecDeque<f64>,
}

impl MonitorSampler {
    pub fn new() -> Self {
        let zero_ring = || VecDeque::from(vec![0.0; HISTORY_CAPACITY]);
        Self {
            backend: probe_debian_backend(),
            hostname: read_hostname(),
            cpu_model: read_cpu_model(),
            clock_hz: query_clock_hertz().max(1),
            cpu_count: query_cpu_count().max(1),
            prev_total_cpu: None,
            prev_core_cpu: Vec::new(),
            prev_pid_ticks: HashMap::new(),
            prev_net_bytes: HashMap::new(),
            prev_disk_sectors: None,
            prev_sample_time: None,
            slow_tick_counter: 0,
            cached_filesystems: Vec::new(),
            cached_sensors: Vec::new(),
            cached_sockets: SocketSummary::default(),
            cached_ipv4: HashMap::new(),
            cpu_history: zero_ring(),
            mem_history: zero_ring(),
            swap_history: zero_ring(),
            net_rx_history: zero_ring(),
            net_tx_history: zero_ring(),
            disk_read_history: zero_ring(),
            disk_write_history: zero_ring(),
        }
    }

    pub fn backend_status(&self) -> &DebianBackendStatus {
        &self.backend
    }

    fn push_history(buf: &mut VecDeque<f64>, val: f64) {
        if buf.len() >= HISTORY_CAPACITY {
            buf.pop_front();
        }
        buf.push_back(if val.is_finite() { val.max(0.0) } else { 0.0 });
    }

    /// Collects one fresh snapshot across CPU, memory, swap/ZRAM, processes,
    /// filesystems, disk I/O, network interfaces, active sockets, and sensors.
    pub fn sample(&mut self) -> MonitorSnapshot {
        let now = Instant::now();
        let elapsed_secs = self
            .prev_sample_time
            .map(|t| now.saturating_duration_since(t).as_secs_f64())
            .unwrap_or(0.0);
        self.prev_sample_time = Some(now);

        let (curr_total, curr_cores) = read_proc_stat_jiffies();
        let cpu_total_pct = match (self.prev_total_cpu, curr_total) {
            (Some(prev), Some(curr)) => CpuJiffies::delta_pct(prev, curr),
            _ => 0.0,
        };
        let mut cpu_cores_pct = Vec::with_capacity(curr_cores.len().max(self.cpu_count));
        if curr_cores.len() == self.prev_core_cpu.len() && !curr_cores.is_empty() {
            for (prev, curr) in self.prev_core_cpu.iter().zip(curr_cores.iter()) {
                cpu_cores_pct.push(CpuJiffies::delta_pct(*prev, *curr));
            }
        } else {
            cpu_cores_pct.resize(curr_cores.len().max(self.cpu_count), 0.0);
        }
        self.prev_total_cpu = curr_total;
        self.prev_core_cpu = curr_cores;

        let mut mem = self
            .backend
            .free_path
            .as_deref()
            .and_then(sample_debian_free)
            .unwrap_or_else(sample_proc_meminfo);
        mem.zram_summary = read_zram_summary();

        let load_avg = query_loadavg();
        let uptime_secs = query_uptime_secs();
        let cpu_freq_mhz = read_cpu_freq_mhz();

        if self.slow_tick_counter == 0 || self.slow_tick_counter.is_multiple_of(3) {
            self.cached_filesystems = self
                .backend
                .findmnt_path
                .as_deref()
                .and_then(sample_debian_findmnt)
                .unwrap_or_else(sample_proc_mounts_fallback);
            self.cached_sensors = sample_sensors(self.backend.sensors_path.as_deref());
            self.cached_sockets = self
                .backend
                .ss_path
                .as_deref()
                .and_then(sample_debian_ss)
                .unwrap_or_default();
            self.cached_ipv4 = self
                .backend
                .ip_path
                .as_deref()
                .and_then(sample_debian_ip_addrs)
                .filter(|m| !m.is_empty())
                .unwrap_or_else(sample_ipv4_getifaddrs_fallback);
        }
        self.slow_tick_counter = self.slow_tick_counter.wrapping_add(1);

        let (net_interfaces, net_rx_bps, net_tx_bps) =
            self.sample_network_interfaces(elapsed_secs);
        let (disk_read_bps, disk_write_bps) = self.sample_disk_io(elapsed_secs);
        let processes = self.sample_processes(mem.total_bytes, elapsed_secs);
        let running_processes = processes.iter().filter(|p| p.state.starts_with('R')).count();
        let total_threads: u64 = processes.iter().map(|p| p.threads as u64).sum();

        Self::push_history(&mut self.cpu_history, cpu_total_pct);
        Self::push_history(&mut self.mem_history, mem.used_pct);
        Self::push_history(&mut self.swap_history, mem.swap_used_pct);
        Self::push_history(&mut self.net_rx_history, net_rx_bps);
        Self::push_history(&mut self.net_tx_history, net_tx_bps);
        Self::push_history(&mut self.disk_read_history, disk_read_bps);
        Self::push_history(&mut self.disk_write_history, disk_write_bps);

        MonitorSnapshot {
            hostname: self.hostname.clone(),
            cpu_model: self.cpu_model.clone(),
            cpu_freq_mhz,
            uptime_secs,
            load_avg,
            cpu_total_pct,
            cpu_cores_pct,
            mem,
            net_rx_bps,
            net_tx_bps,
            disk_read_bps,
            disk_write_bps,
            processes,
            running_processes,
            total_threads,
            filesystems: self.cached_filesystems.clone(),
            net_interfaces,
            sockets: self.cached_sockets.clone(),
            sensors: self.cached_sensors.clone(),
            cpu_history: self.cpu_history.iter().copied().collect(),
            mem_history: self.mem_history.iter().copied().collect(),
            swap_history: self.swap_history.iter().copied().collect(),
            net_rx_history: self.net_rx_history.iter().copied().collect(),
            net_tx_history: self.net_tx_history.iter().copied().collect(),
            disk_read_history: self.disk_read_history.iter().copied().collect(),
            disk_write_history: self.disk_write_history.iter().copied().collect(),
        }
    }

    fn sample_network_interfaces(&mut self, elapsed_secs: f64) -> (Vec<NetInterfaceEntry>, f64, f64) {
        let raw = fs::read_to_string("/proc/net/dev").unwrap_or_default();
        let parsed = parse_proc_net_dev(&raw);
        let mut out = Vec::with_capacity(parsed.len());
        let mut total_rx = 0.0f64;
        let mut total_tx = 0.0f64;
        let mut next_map = HashMap::with_capacity(parsed.len());

        for (name, rx_bytes, tx_bytes) in parsed {
            let (rx_bps, tx_bps) = if elapsed_secs > 0.05 {
                self.prev_net_bytes
                    .get(&name)
                    .map(|&(prx, ptx)| {
                        (
                            rx_bytes.saturating_sub(prx) as f64 / elapsed_secs,
                            tx_bytes.saturating_sub(ptx) as f64 / elapsed_secs,
                        )
                    })
                    .unwrap_or((0.0, 0.0))
            } else {
                (0.0, 0.0)
            };
            next_map.insert(name.clone(), (rx_bytes, tx_bytes));

            let is_lo = name == "lo";
            if !is_lo {
                total_rx += rx_bps;
                total_tx += tx_bps;
            }
            let oper = fs::read_to_string(format!("/sys/class/net/{name}/operstate"))
                .unwrap_or_default();
            let is_up = oper.trim().eq_ignore_ascii_case("up")
                || (is_lo && oper.trim().eq_ignore_ascii_case("unknown"));
            let kind = classify_net_interface(&name);
            let ipv4 = self.cached_ipv4.get(&name).cloned();

            out.push(NetInterfaceEntry {
                name,
                kind,
                is_up,
                ipv4,
                rx_bps,
                tx_bps,
                rx_total_bytes: rx_bytes,
                tx_total_bytes: tx_bytes,
            });
        }
        self.prev_net_bytes = next_map;
        out.sort_by(|a, b| {
            let rank = |e: &NetInterfaceEntry| -> u8 {
                if e.name == "lo" {
                    2
                } else if e.is_up {
                    0
                } else {
                    1
                }
            };
            rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name))
        });
        (out, total_rx, total_tx)
    }

    fn sample_disk_io(&mut self, elapsed_secs: f64) -> (f64, f64) {
        let raw = fs::read_to_string("/proc/diskstats").unwrap_or_default();
        let (read_sec, write_sec) = parse_proc_diskstats_sectors(&raw);
        let rates = if elapsed_secs > 0.05 {
            self.prev_disk_sectors
                .map(|(pr, pw)| {
                    (
                        read_sec.saturating_sub(pr) as f64 * 512.0 / elapsed_secs,
                        write_sec.saturating_sub(pw) as f64 * 512.0 / elapsed_secs,
                    )
                })
                .unwrap_or((0.0, 0.0))
        } else {
            (0.0, 0.0)
        };
        self.prev_disk_sectors = Some((read_sec, write_sec));
        rates
    }

    fn sample_processes(&mut self, mem_total_bytes: u64, elapsed_secs: f64) -> Vec<ProcessEntry> {
        let mut procs = self
            .backend
            .ps_path
            .as_deref()
            .and_then(|p| sample_debian_ps(p, mem_total_bytes))
            .unwrap_or_else(|| sample_proc_processes_fallback(mem_total_bytes));

        let mut next_ticks = HashMap::with_capacity(procs.len());
        let hz = self.clock_hz.max(1) as f64;
        let max_cpu_pct = (self.cpu_count.max(1) as f64) * 100.0;

        for p in &mut procs {
            if let Some(ticks) = read_pid_cpu_ticks(p.pid) {
                if elapsed_secs > 0.05 {
                    if let Some(&prev) = self.prev_pid_ticks.get(&p.pid) {
                        let dticks = ticks.saturating_sub(prev) as f64;
                        p.cpu_pct = ((dticks / hz) / elapsed_secs * 100.0).clamp(0.0, max_cpu_pct);
                    }
                }
                next_ticks.insert(p.pid, ticks);
            }
            if p.cmdline.is_empty() {
                p.cmdline = read_pid_cmdline(p.pid).unwrap_or_else(|| p.name.clone());
            }
            // Restore full executable basename when kernel TASK_COMM_LEN truncated `comm` at 15 chars.
            if p.name.len() == 15 {
                if let Some(first_arg) = p.cmdline.split_whitespace().next() {
                    let base = Path::new(first_arg)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(first_arg);
                    if base.len() > p.name.len() && base.starts_with(&p.name) {
                        p.name = base.to_string();
                    }
                }
            }
        }
        self.prev_pid_ticks = next_ticks;
        procs
    }
}
