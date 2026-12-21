//! Mounted filesystem enumeration (`findmnt` / `df`) and `/proc/diskstats` sector parsing.

use std::collections::HashSet;
use std::process::Command;

use super::model::{run_c_locale_cmd, FilesystemEntry};

pub(super) fn sample_debian_findmnt(findmnt_bin: &str) -> Option<Vec<FilesystemEntry>> {
    let stdout = run_c_locale_cmd(
        findmnt_bin,
        &[
            "-J",
            "-b",
            "-l",
            "-o",
            "TARGET,SOURCE,FSTYPE,SIZE,USED,AVAIL,USE%,OPTIONS",
        ],
    )?;
    let list = parse_findmnt_json(&stdout);
    (!list.is_empty()).then_some(list)
}

fn is_interesting_filesystem(target: &str, source: &str, fstype: &str, total_bytes: u64) -> bool {
    if total_bytes == 0 {
        return false;
    }
    const IGNORED_TYPES: &[&str] = &[
        "proc",
        "sysfs",
        "devtmpfs",
        "devpts",
        "cgroup",
        "cgroup2",
        "pstore",
        "bpf",
        "tracefs",
        "debugfs",
        "securityfs",
        "configfs",
        "fusectl",
        "mqueue",
        "hugetlbfs",
        "autofs",
        "efivarfs",
        "ramfs",
        "nsfs",
        "rpc_pipefs",
    ];
    if IGNORED_TYPES.contains(&fstype) {
        return false;
    }
    if target.starts_with("/proc")
        || target.starts_with("/sys")
        || target.starts_with("/dev")
        || target.starts_with("/run/user/")
        || target.starts_with("/run/credentials")
        || target.starts_with("/snap/")
        || target.starts_with("/usr/")
        || target.starts_with("/etc/")
        || target.starts_with("/lib")
    {
        return false;
    }
    // Ignore file-level bind mounts (e.g. `/dev/sda2[/etc/hosts]`) unless mounted at standard roots.
    if source.contains('[')
        && !matches!(
            target,
            "/" | "/home" | "/var" | "/boot" | "/boot/efi" | "/tmp" | "/opt"
        )
    {
        return false;
    }
    true
}

/// Parses Debian `util-linux` `findmnt -J -b -l` JSON into filtered, deduplicated [`FilesystemEntry`] rows.
pub fn parse_findmnt_json(raw: &str) -> Vec<FilesystemEntry> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen_targets = HashSet::new();

    fn walk(
        node: &serde_json::Value,
        out: &mut Vec<FilesystemEntry>,
        seen: &mut HashSet<String>,
    ) {
        if let Some(arr) = node.as_array() {
            for item in arr {
                walk(item, out, seen);
            }
            return;
        }
        if let Some(obj) = node.as_object() {
            if let Some(target) = obj.get("target").and_then(|v| v.as_str()) {
                let source = obj
                    .get("source")
                    .and_then(|v| v.as_str())
                    .unwrap_or("virtual")
                    .to_string();
                let fstype = obj
                    .get("fstype")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                let total_bytes = obj.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                let used_bytes = obj.get("used").and_then(|v| v.as_u64()).unwrap_or(0);
                let avail_bytes = obj.get("avail").and_then(|v| v.as_u64()).unwrap_or(0);
                let options = obj.get("options").and_then(|v| v.as_str()).unwrap_or("");
                let read_only = options.split(',').any(|o| o.trim() == "ro");
                let used_pct = obj
                    .get("use%")
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.trim_end_matches('%').parse::<f64>().ok())
                    .unwrap_or_else(|| {
                        if total_bytes > 0 {
                            (used_bytes as f64 * 100.0 / total_bytes as f64).clamp(0.0, 100.0)
                        } else {
                            0.0
                        }
                    });

                if is_interesting_filesystem(target, &source, &fstype, total_bytes)
                    && seen.insert(target.to_string())
                {
                    out.push(FilesystemEntry {
                        target: target.to_string(),
                        source,
                        fstype,
                        total_bytes,
                        used_bytes,
                        avail_bytes,
                        used_pct: used_pct.clamp(0.0, 100.0),
                        read_only,
                    });
                }
            }
            if let Some(children) = obj.get("children") {
                walk(children, out, seen);
            }
        }
    }

    if let Some(fs_arr) = val.get("filesystems") {
        walk(fs_arr, &mut out, &mut seen_targets);
    }

    out.sort_by(|a, b| {
        let rank = |t: &str| -> u8 {
            match t {
                "/" => 0,
                "/home" => 1,
                "/var" => 2,
                "/boot" => 3,
                "/boot/efi" => 4,
                "/tmp" => 5,
                _ => 6,
            }
        };
        rank(&a.target)
            .cmp(&rank(&b.target))
            .then_with(|| a.target.cmp(&b.target))
    });
    out
}

pub(super) fn sample_proc_mounts_fallback() -> Vec<FilesystemEntry> {
    let Ok(out) = Command::new("df").args(["-B1", "-P", "-T"]).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let mut list = Vec::new();
    let mut seen = HashSet::new();
    for line in String::from_utf8_lossy(&out.stdout).lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 7 {
            continue;
        }
        let source = cols[0].to_string();
        let fstype = cols[1].to_string();
        let total_bytes = cols[2].parse::<u64>().unwrap_or(0);
        let used_bytes = cols[3].parse::<u64>().unwrap_or(0);
        let avail_bytes = cols[4].parse::<u64>().unwrap_or(0);
        let target = cols[6].to_string();
        if !is_interesting_filesystem(&target, &source, &fstype, total_bytes)
            || !seen.insert(target.clone())
        {
            continue;
        }
        let used_pct = if total_bytes > 0 {
            (used_bytes as f64 * 100.0 / total_bytes as f64).clamp(0.0, 100.0)
        } else {
            0.0
        };
        list.push(FilesystemEntry {
            target,
            source,
            fstype,
            total_bytes,
            used_bytes,
            avail_bytes,
            used_pct,
            read_only: false,
        });
    }
    list
}

/// Sums read and written 512-byte sectors across physical block devices in `/proc/diskstats`.
pub fn parse_proc_diskstats_sectors(raw: &str) -> (u64, u64) {
    let mut read_sectors = 0u64;
    let mut write_sectors = 0u64;
    for line in raw.lines() {
        let mut it = line.split_whitespace();
        let Some(dev) = it.nth(2) else { continue };
        // Count whole block devices only (avoid double-counting partitions or loop/ram devices).
        let is_whole_disk = (dev.starts_with("sd") && dev.len() == 3)
            || (dev.starts_with("vd") && dev.len() == 3)
            || (dev.starts_with("hd") && dev.len() == 3)
            || (dev.starts_with("nvme") && !dev.contains('p'))
            || (dev.starts_with("mmcblk") && !dev.contains('p'))
            || dev.starts_with("zram");
        if !is_whole_disk {
            continue;
        }
        let Some(r_tok) = it.nth(2) else { continue };
        let Some(w_tok) = it.nth(3) else { continue };
        read_sectors = read_sectors.saturating_add(r_tok.parse::<u64>().unwrap_or(0));
        write_sectors = write_sectors.saturating_add(w_tok.parse::<u64>().unwrap_or(0));
    }
    (read_sectors, write_sectors)
}
