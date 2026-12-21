//! CPU, hostname, memory, swap, and ZRAM telemetry parsers and readers.

use std::collections::HashMap;
use std::fs;

use super::model::{run_c_locale_cmd, CpuJiffies, MemorySnapshot};

pub(super) fn read_hostname() -> String {
    fs::read_to_string("/etc/hostname")
        .or_else(|_| fs::read_to_string("/proc/sys/kernel/hostname"))
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "besos".to_string())
}

pub(super) fn read_cpu_model() -> String {
    if let Ok(raw) = fs::read_to_string("/proc/cpuinfo") {
        for line in raw.lines() {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim() == "model name" {
                    let clean = v.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !clean.is_empty() {
                        return clean;
                    }
                }
            }
        }
    }
    "x86_64 Processor".to_string()
}

pub(super) fn read_cpu_freq_mhz() -> Option<f64> {
    if let Ok(raw) = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq") {
        if let Ok(khz) = raw.trim().parse::<f64>() {
            if khz > 0.0 {
                return Some(khz / 1000.0);
            }
        }
    }
    if let Ok(raw) = fs::read_to_string("/proc/cpuinfo") {
        for line in raw.lines() {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim() == "cpu MHz" {
                    if let Ok(mhz) = v.trim().parse::<f64>() {
                        if mhz > 0.0 {
                            return Some(mhz);
                        }
                    }
                }
            }
        }
    }
    None
}

pub fn parse_proc_stat_jiffies(raw: &str) -> (Option<CpuJiffies>, Vec<CpuJiffies>) {
    let mut total = None;
    let mut cores = Vec::new();
    for line in raw.lines() {
        let mut it = line.split_whitespace();
        let Some(label) = it.next() else { continue };
        if !label.starts_with("cpu") {
            continue;
        }
        let mut count = 0usize;
        let mut sum = 0u64;
        let mut idle = 0u64;
        for tok in it {
            let Ok(v) = tok.parse::<u64>() else { continue };
            sum = sum.saturating_add(v);
            if count == 3 || count == 4 {
                idle = idle.saturating_add(v);
            }
            count += 1;
        }
        if count < 4 {
            continue;
        }
        let jf = CpuJiffies { total: sum, idle };
        if label == "cpu" {
            total = Some(jf);
        } else if label[3..].bytes().all(|b| b.is_ascii_digit()) {
            cores.push(jf);
        }
    }
    (total, cores)
}

pub(super) fn read_proc_stat_jiffies() -> (Option<CpuJiffies>, Vec<CpuJiffies>) {
    let raw = fs::read_to_string("/proc/stat").unwrap_or_default();
    parse_proc_stat_jiffies(&raw)
}

pub(super) fn sample_debian_free(free_bin: &str) -> Option<MemorySnapshot> {
    let stdout = run_c_locale_cmd(free_bin, &["-b"])?;
    parse_debian_free_output(&stdout)
}

/// Parses Debian `procps` `free -b` output into a structured [`MemorySnapshot`].
pub fn parse_debian_free_output(raw: &str) -> Option<MemorySnapshot> {
    let mut snap = MemorySnapshot::default();
    let mut saw_mem = false;
    for line in raw.lines() {
        let mut it = line.split_whitespace();
        let Some(tag) = it.next() else { continue };
        if tag.starts_with("Mem:") {
            snap.total_bytes = it.next()?.parse().ok()?;
            snap.used_bytes = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            snap.free_bytes = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            snap.shared_bytes = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            snap.cached_bytes = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            snap.available_bytes = it.next()?.parse().unwrap_or(0);
            if snap.total_bytes > 0 {
                snap.used_pct =
                    (snap.used_bytes as f64 * 100.0 / snap.total_bytes as f64).clamp(0.0, 100.0);
            }
            saw_mem = true;
        } else if tag.starts_with("Swap:") {
            let Some(stotal) = it.next().and_then(|s| s.parse().ok()) else { continue };
            let Some(sused) = it.next().and_then(|s| s.parse().ok()) else { continue };
            let Some(sfree) = it.next().and_then(|s| s.parse().ok()) else { continue };
            snap.swap_total_bytes = stotal;
            snap.swap_used_bytes = sused;
            snap.swap_free_bytes = sfree;
            if snap.swap_total_bytes > 0 {
                snap.swap_used_pct = (snap.swap_used_bytes as f64 * 100.0
                    / snap.swap_total_bytes as f64)
                    .clamp(0.0, 100.0);
            }
        }
    }
    saw_mem.then_some(snap)
}

pub(super) fn sample_proc_meminfo() -> MemorySnapshot {
    let raw = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut map: HashMap<&str, u64> = HashMap::new();
    for line in raw.lines() {
        if let Some((k, rest)) = line.split_once(':') {
            if let Some(kb) = rest.split_whitespace().next().and_then(|v| v.parse::<u64>().ok()) {
                map.insert(k.trim(), kb.saturating_mul(1024));
            }
        }
    }
    let total = *map.get("MemTotal").unwrap_or(&0);
    let free = *map.get("MemFree").unwrap_or(&0);
    let buffers = *map.get("Buffers").unwrap_or(&0);
    let cached = *map.get("Cached").unwrap_or(&0);
    let sreclaim = *map.get("SReclaimable").unwrap_or(&0);
    let shmem = *map.get("Shmem").unwrap_or(&0);
    let avail = map
        .get("MemAvailable")
        .copied()
        .unwrap_or_else(|| free.saturating_add(buffers).saturating_add(cached));
    let used = total.saturating_sub(avail);
    let swap_total = *map.get("SwapTotal").unwrap_or(&0);
    let swap_free = *map.get("SwapFree").unwrap_or(&0);
    let swap_used = swap_total.saturating_sub(swap_free);
    MemorySnapshot {
        total_bytes: total,
        used_bytes: used,
        free_bytes: free,
        shared_bytes: shmem,
        cached_bytes: buffers.saturating_add(cached).saturating_add(sreclaim),
        available_bytes: avail,
        used_pct: if total > 0 {
            (used as f64 * 100.0 / total as f64).clamp(0.0, 100.0)
        } else {
            0.0
        },
        swap_total_bytes: swap_total,
        swap_used_bytes: swap_used,
        swap_free_bytes: swap_free,
        swap_used_pct: if swap_total > 0 {
            (swap_used as f64 * 100.0 / swap_total as f64).clamp(0.0, 100.0)
        } else {
            0.0
        },
        zram_summary: None,
    }
}

pub(super) fn read_zram_summary() -> Option<String> {
    let swaps = fs::read_to_string("/proc/swaps").ok()?;
    if !swaps.lines().any(|l| l.contains("zram")) {
        return None;
    }
    let algo = fs::read_to_string("/sys/block/zram0/comp_algorithm")
        .ok()
        .and_then(|s| {
            s.split_whitespace()
                .find(|t| t.starts_with('[') && t.ends_with(']'))
                .map(|t| t.trim_matches(&['[', ']'][..]).to_string())
        })
        .unwrap_or_else(|| "zstd".to_string());
    if let Ok(mm) = fs::read_to_string("/sys/block/zram0/mm_stat") {
        let nums: Vec<u64> = mm
            .split_whitespace()
            .filter_map(|s| s.parse::<u64>().ok())
            .collect();
        if nums.len() >= 2 && nums[0] > 0 && nums[1] > 0 {
            let ratio = nums[0] as f64 / nums[1] as f64;
            return Some(format!("ZRAM {algo} {ratio:.1}x"));
        }
    }
    Some(format!("ZRAM {algo}"))
}
