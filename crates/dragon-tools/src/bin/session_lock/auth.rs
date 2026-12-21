//! PID lockfile management, session identity, and password verification for `bes-session-lock`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use dragon_common::sys::current_uid;

pub fn pid_file_path() -> PathBuf {
    if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
        let trimmed = runtime_dir.trim();
        if !trimmed.is_empty() && Path::new(trimmed).is_dir() {
            return PathBuf::from(trimmed).join("besos-session-lock.pid");
        }
    }
    PathBuf::from(format!("/tmp/besos-session-lock-{}.pid", current_uid()))
}

pub fn is_already_locked() -> bool {
    let p = pid_file_path();
    let Ok(raw) = fs::read_to_string(&p) else {
        return false;
    };
    let Ok(pid) = raw.trim().parse::<u32>() else {
        return false;
    };
    if let Ok(bytes) = fs::read(format!("/proc/{}/cmdline", pid)) {
        return String::from_utf8_lossy(&bytes).contains("bes-session-lock");
    }
    false
}

pub fn write_pid_file() {
    let _ = fs::write(pid_file_path(), std::process::id().to_string());
}

pub fn cleanup_pid_file() {
    let _ = fs::remove_file(pid_file_path());
}

pub fn current_username() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "besos".to_string())
}

pub fn current_hostname() -> String {
    fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "besos".to_string())
}

fn resolve_sys_op_binary() -> String {
    let installed = "/usr/local/bin/bes-sys-op";
    if Path::new(installed).exists() {
        return installed.to_string();
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("bes-sys-op");
            if sibling.exists() {
                return sibling.to_string_lossy().into_owned();
            }
        }
    }
    installed.to_string()
}

pub fn query_password_required() -> bool {
    let bin = resolve_sys_op_binary();
    if let Ok(out) = Command::new(bin).arg("lock-status").output() {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            return text.trim() != "passwordless";
        }
    }
    true
}

pub fn verify_user_password(candidate: &str) -> Result<(), String> {
    let bin = resolve_sys_op_binary();
    let mut child = Command::new(bin)
        .arg("verify-lock-password")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Unable to verify password ({})", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(candidate.as_bytes());
        let _ = stdin.write_all(b"\n");
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("Authentication error ({})", e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err("Incorrect password — please try again.".to_string())
    }
}

pub fn notify_systemd_lock_session() {
    if Path::new("/run/systemd/system").exists() && Path::new("/bin/loginctl").exists() {
        let _ = Command::new("/bin/loginctl").arg("lock-session").spawn();
    }
}
