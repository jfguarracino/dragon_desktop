//! Process enumeration, filtering, sorting, POSIX signaling, and Debian `renice` control.

use std::collections::HashMap;
use std::fs;
use std::process::Command;

use dragon_common::sys::{current_uid, send_signal};

use super::model::{
    run_c_locale_cmd, ProcessEntry, ProcessScope, ProcessSortColumn, SIGCONT, SIGKILL, SIGSTOP,
    SIGTERM,
};

#[inline]
fn contains_ascii_icase(haystack: &str, needle_lower: &[u8]) -> bool {
    let hb = haystack.as_bytes();
    let nlen = needle_lower.len();
    if nlen == 0 {
        return true;
    }
    if hb.len() < nlen {
        return false;
    }
    hb.windows(nlen).any(|win| {
        win.iter()
            .zip(needle_lower.iter())
            .all(|(&h, &n)| h.to_ascii_lowercase() == n)
    })
}

#[inline]
fn cmp_ascii_icase(a: &str, b: &str) -> std::cmp::Ordering {
    for (&ba, &bb) in a.as_bytes().iter().zip(b.as_bytes().iter()) {
        let ord = ba.to_ascii_lowercase().cmp(&bb.to_ascii_lowercase());
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

#[inline]
fn pid_contains_ascii(mut pid: u32, needle: &[u8]) -> bool {
    let mut buf = [0u8; 10];
    let mut pos = buf.len();
    if pid == 0 {
        pos -= 1;
        buf[pos] = b'0';
    } else {
        while pid > 0 {
            pos -= 1;
            buf[pos] = b'0' + (pid % 10) as u8;
            pid /= 10;
        }
    }
    let digits = &buf[pos..];
    digits.len() >= needle.len() && digits.windows(needle.len()).any(|w| w == needle)
}

/// Filters and sorts processes according to user query, scope, and chosen column.
/// Zero per-process heap allocations during filtering and O(N log N) sorting.
pub fn filter_and_sort_processes<'a>(
    procs: &'a [ProcessEntry],
    search_query: &str,
    scope: ProcessScope,
    current_user: &str,
    sort_col: ProcessSortColumn,
    descending: bool,
) -> Vec<&'a ProcessEntry> {
    let q = search_query.trim().to_ascii_lowercase();
    let q_bytes = q.as_bytes();
    let q_all_digits = !q_bytes.is_empty() && q_bytes.iter().all(u8::is_ascii_digit);
    let mut list: Vec<&ProcessEntry> = procs
        .iter()
        .filter(|p| match scope {
            ProcessScope::All => true,
            ProcessScope::Mine => p.user == current_user,
            ProcessScope::Active => {
                p.cpu_pct >= 0.1 || p.state.starts_with('R') || p.state.starts_with('D')
            }
        })
        .filter(|p| {
            if q_bytes.is_empty() {
                return true;
            }
            contains_ascii_icase(&p.name, q_bytes)
                || contains_ascii_icase(&p.cmdline, q_bytes)
                || contains_ascii_icase(&p.user, q_bytes)
                || (q_all_digits && pid_contains_ascii(p.pid, q_bytes))
        })
        .collect();

    list.sort_by(|a, b| {
        let ord = match sort_col {
            ProcessSortColumn::Cpu => a
                .cpu_pct
                .partial_cmp(&b.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.rss_bytes.cmp(&b.rss_bytes)),
            ProcessSortColumn::Memory => a.rss_bytes.cmp(&b.rss_bytes).then_with(|| {
                a.cpu_pct
                    .partial_cmp(&b.cpu_pct)
                    .unwrap_or(std::cmp::Ordering::Equal)
            }),
            ProcessSortColumn::Pid => a.pid.cmp(&b.pid),
            ProcessSortColumn::Name => cmp_ascii_icase(&a.name, &b.name),
            ProcessSortColumn::Threads => a.threads.cmp(&b.threads),
        };
        let directed = if descending { ord.reverse() } else { ord };
        directed.then_with(|| a.pid.cmp(&b.pid))
    });
    list
}

/// Resolves the current OS username for the "My Processes" scope filter.
pub fn current_username() -> String {
    if let Ok(u) = std::env::var("USER") {
        if !u.trim().is_empty() {
            return u;
        }
    }
    let uid = current_uid();
    if let Ok(passwd) = fs::read_to_string("/etc/passwd") {
        for line in passwd.lines() {
            let mut cols = line.split(':');
            let Some(name) = cols.next() else { continue };
            let _pw = cols.next();
            let Some(u_str) = cols.next() else { continue };
            if u_str.parse::<u32>().ok() == Some(uid) {
                return name.to_string();
            }
        }
    }
    if uid == 0 {
        "root".to_string()
    } else {
        uid.to_string()
    }
}

/// Validates whether a target PID is safe to control from the UI (protects PID 0, PID 1, and self).
pub fn validate_controllable_pid(pid: u32, self_pid: u32) -> Result<(), String> {
    if pid <= 1 {
        return Err("Cannot modify system init process (PID 1).".to_string());
    }
    if pid == self_pid {
        return Err("Cannot signal BesOS System Monitor itself.".to_string());
    }
    Ok(())
}

/// Dispatches a POSIX signal (`SIGTERM`, `SIGKILL`, `SIGSTOP`, `SIGCONT`) to `pid` safely.
pub fn send_process_signal(pid: u32, sig: i32) -> Result<String, String> {
    validate_controllable_pid(pid, std::process::id())?;
    let sig_name = match sig {
        SIGTERM => "SIGTERM (End)",
        SIGKILL => "SIGKILL (Force Kill)",
        SIGSTOP => "SIGSTOP (Pause)",
        SIGCONT => "SIGCONT (Resume)",
        other => return Err(format!("Unsupported signal {other}")),
    };
    if send_signal(pid as i32, sig) {
        Ok(format!("Sent {sig_name} to PID {pid}."))
    } else {
        let err = std::io::Error::last_os_error();
        Err(format!("Failed to send {sig_name} to PID {pid}: {err}"))
    }
}

/// Adjusts a process's scheduling niceness (`-20..=19`) via Debian `/usr/bin/renice`.
pub fn set_process_nice(pid: u32, nice: i32, renice_path: Option<&str>) -> Result<String, String> {
    validate_controllable_pid(pid, std::process::id())?;
    let clamped = nice.clamp(-20, 19);
    let bin = renice_path.unwrap_or("renice");
    let out = Command::new(bin)
        .args(["-n", &clamped.to_string(), "-p", &pid.to_string()])
        .output()
        .map_err(|e| format!("Failed to invoke Debian renice: {e}"))?;
    if out.status.success() {
        Ok(format!("Set priority (nice {clamped:+}) on PID {pid} via renice."))
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            format!("renice exited with status {}", out.status)
        } else {
            stderr
        })
    }
}

pub(super) fn sample_debian_ps(ps_bin: &str, mem_total_bytes: u64) -> Option<Vec<ProcessEntry>> {
    let stdout = run_c_locale_cmd(
        ps_bin,
        &[
            "-eo",
            "pid=,ppid=,user:32=,stat=,pcpu=,rss=,vsz=,nlwp=,nice=,etime=,comm=",
            "--no-headers",
        ],
    )?;
    let list = parse_debian_ps_output(&stdout, mem_total_bytes);
    (!list.is_empty()).then_some(list)
}

/// Parses Debian `procps` `ps -eo pid=,ppid=,user:32=,stat=,pcpu=,rss=,vsz=,nlwp=,nice=,etime=,comm=` output.
pub fn parse_debian_ps_output(raw: &str, mem_total_bytes: u64) -> Vec<ProcessEntry> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Tokenize the first 10 whitespace-aligned columns so trailing `comm` may contain spaces.
        let mut tokens: [&str; 10] = [""; 10];
        let mut rest = trimmed;
        let mut ok = true;
        for slot in &mut tokens {
            rest = rest.trim_start();
            if let Some(idx) = rest.find(char::is_whitespace) {
                *slot = &rest[..idx];
                rest = &rest[idx..];
            } else {
                ok = false;
                break;
            }
        }
        if !ok {
            continue;
        }
        let comm = rest.trim();
        if comm.is_empty() {
            continue;
        }
        let Ok(pid) = tokens[0].parse::<u32>() else { continue };
        let ppid = tokens[1].parse::<u32>().unwrap_or(0);
        let rss_bytes = tokens[5].parse::<u64>().unwrap_or(0).saturating_mul(1024);
        let vsz_bytes = tokens[6].parse::<u64>().unwrap_or(0).saturating_mul(1024);
        let mem_pct = if mem_total_bytes > 0 {
            (rss_bytes as f64 * 100.0 / mem_total_bytes as f64).clamp(0.0, 100.0)
        } else {
            0.0
        };
        out.push(ProcessEntry {
            pid,
            ppid,
            user: tokens[2].to_string(),
            state: tokens[3].to_string(),
            cpu_pct: tokens[4].parse::<f64>().unwrap_or(0.0).max(0.0),
            mem_pct,
            rss_bytes,
            vsz_bytes,
            threads: tokens[7].parse::<u32>().unwrap_or(1).max(1),
            nice: tokens[8].parse::<i32>().unwrap_or(0),
            elapsed: tokens[9].to_string(),
            name: comm.to_string(),
            cmdline: String::new(),
        });
    }
    out
}

pub(super) fn read_pid_cpu_ticks(pid: u32) -> Option<u64> {
    let raw = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rparen = raw.rfind(')')?;
    let after = raw.get(rparen + 2..)?;
    let mut it = after.split_whitespace();
    // Fields after ')': 0=state, ..., 11=utime, 12=stime
    let utime = it.nth(11)?.parse::<u64>().ok()?;
    let stime = it.next()?.parse::<u64>().ok()?;
    Some(utime.saturating_add(stime))
}

pub(super) fn read_pid_cmdline(pid: u32) -> Option<String> {
    let bytes = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let s: String = bytes
        .split(|&b| b == 0)
        .filter(|seg| !seg.is_empty())
        .map(|seg| String::from_utf8_lossy(seg).into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    (!s.is_empty()).then_some(s)
}

pub(super) fn sample_proc_processes_fallback(mem_total_bytes: u64) -> Vec<ProcessEntry> {
    let mut uid_names: HashMap<u32, String> = HashMap::new();
    if let Ok(passwd) = fs::read_to_string("/etc/passwd") {
        for line in passwd.lines() {
            let mut it = line.split(':');
            if let (Some(n), Some(_), Some(u)) = (it.next(), it.next(), it.next()) {
                if let Ok(uid) = u.parse::<u32>() {
                    uid_names.insert(uid, n.to_string());
                }
            }
        }
    }
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else { return out };
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else { continue };
        let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        let (Some(lp), Some(rp)) = (stat.find('('), stat.rfind(')')) else { continue };
        let name = stat[lp + 1..rp].to_string();
        let cols: Vec<&str> = stat[rp + 2..].split_whitespace().collect();
        if cols.len() < 22 {
            continue;
        }
        let rss_bytes = cols[21].parse::<u64>().unwrap_or(0).saturating_mul(4096);
        let mem_pct = if mem_total_bytes > 0 {
            (rss_bytes as f64 * 100.0 / mem_total_bytes as f64).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let user = fs::read_to_string(format!("/proc/{pid}/status"))
            .ok()
            .and_then(|st| {
                st.lines().find_map(|l| {
                    l.strip_prefix("Uid:").and_then(|r| {
                        let uid = r.split_whitespace().next()?.parse::<u32>().ok()?;
                        Some(uid_names.get(&uid).cloned().unwrap_or_else(|| uid.to_string()))
                    })
                })
            })
            .unwrap_or_else(|| "root".to_string());
        let cmdline = read_pid_cmdline(pid).unwrap_or_else(|| name.clone());
        out.push(ProcessEntry {
            pid,
            ppid: cols[1].parse::<u32>().unwrap_or(0),
            user,
            state: cols[0].to_string(),
            cpu_pct: 0.0,
            mem_pct,
            rss_bytes,
            vsz_bytes: cols[20].parse::<u64>().unwrap_or(0),
            threads: cols[17].parse::<u32>().unwrap_or(1).max(1),
            nice: cols[16].parse::<i32>().unwrap_or(0),
            elapsed: "-".to_string(),
            name,
            cmdline,
        });
    }
    out
}
