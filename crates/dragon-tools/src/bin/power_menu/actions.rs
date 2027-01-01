//! Power actions, single-instance PID coordination, and privileged transition execution.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use dragon_common::sys::{current_euid, send_signal};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Cancel,
    Suspend,
    Hibernate,
    Restart,
    ShutDown,
}

impl PowerAction {
    pub fn all() -> [PowerAction; 5] {
        [
            PowerAction::Cancel,
            PowerAction::Suspend,
            PowerAction::Hibernate,
            PowerAction::Restart,
            PowerAction::ShutDown,
        ]
    }

    pub fn from_slug(slug: &str) -> Option<PowerAction> {
        match slug {
            "cancel" => Some(PowerAction::Cancel),
            "suspend" => Some(PowerAction::Suspend),
            "hibernate" => Some(PowerAction::Hibernate),
            "restart" => Some(PowerAction::Restart),
            "shut-down" | "shut-off" => Some(PowerAction::ShutDown),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PowerAction::Cancel => "Cancel",
            PowerAction::Suspend => "Suspend",
            PowerAction::Hibernate => "Hibernate",
            PowerAction::Restart => "Restart",
            PowerAction::ShutDown => "Shut Down",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            PowerAction::Cancel => "Return to desktop session",
            PowerAction::Suspend => "Low-power sleep (keep session in RAM)",
            PowerAction::Hibernate => "Save session to disk and power off",
            PowerAction::Restart => "Close apps and reboot BesOS",
            PowerAction::ShutDown => "Power off computer completely",
        }
    }
}

pub fn pid_file_path() -> PathBuf {
    if let Ok(xdg_rt) = std::env::var("XDG_RUNTIME_DIR") {
        let dir = Path::new(&xdg_rt);
        if dir.exists() {
            return dir.join("besos-power.pid");
        }
    }
    std::env::temp_dir().join(format!("besos-power-{}.pid", current_euid()))
}

pub fn handle_single_instance(toggle: bool) -> bool {
    let pid_path = pid_file_path();
    if let Ok(raw) = fs::read_to_string(&pid_path) {
        if let Ok(existing_pid) = raw.trim().parse::<i32>() {
            if existing_pid > 1 && send_signal(existing_pid, 0) {
                let _ = send_signal(existing_pid, 15);
                if toggle {
                    let _ = fs::remove_file(&pid_path);
                    return true;
                }
            }
        }
    }
    let _ = fs::write(&pid_path, format!("{}\n", std::process::id()));
    false
}

pub fn cleanup_pid_file() {
    let _ = fs::remove_file(pid_file_path());
}

fn is_systemd_running() -> bool {
    Path::new("/run/systemd/system").exists()
}

fn first_existing_bin(candidates: &[&'static str]) -> Option<&'static str> {
    candidates.iter().copied().find(|&path| Path::new(path).exists())
}

/// Returns human-readable planned command descriptions for testing and dry-run diagnostics.
pub fn planned_command_summary(action: PowerAction, systemd: bool) -> Vec<&'static str> {
    match (action, systemd) {
        (PowerAction::Cancel, _) => vec![],
        (PowerAction::Suspend, true) => vec!["systemctl suspend"],
        (PowerAction::Suspend, false) => vec!["sync", "echo mem > /sys/power/state"],
        (PowerAction::Hibernate, true) => vec!["systemctl hibernate"],
        (PowerAction::Hibernate, false) => vec!["sync", "echo disk > /sys/power/state"],
        (PowerAction::Restart, true) => vec!["systemctl reboot"],
        (PowerAction::Restart, false) => vec!["sync", "/bin/busybox reboot -f"],
        (PowerAction::ShutDown, true) => vec!["systemctl poweroff"],
        (PowerAction::ShutDown, false) => vec!["sync", "/bin/busybox poweroff -f"],
    }
}

fn run_sync() {
    let _ = Command::new("/bin/sync").status();
}

fn run_privileged_or_direct(program: &str, args: &[&str]) -> Result<(), String> {
    if current_euid() == 0 {
        let out = Command::new(program)
            .args(args)
            .output()
            .map_err(|e| format!("Failed invoking {}: {}", program, e))?;
        if out.status.success() {
            return Ok(());
        }
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("{} exited with status {}", program, out.status)
        } else {
            err
        });
    }

    let bes_sys_op = Path::new("/usr/local/bin/bes-sys-op");
    if bes_sys_op.is_file() {
        let act_arg = match args {
            ["suspend"] => Some("suspend"),
            ["hibernate"] => Some("hibernate"),
            ["reboot"] | ["reboot", "-f"] => Some("restart"),
            ["poweroff"] | ["poweroff", "-f"] => Some("shutoff"),
            _ => None,
        };
        if let Some(op) = act_arg {
            if Command::new(bes_sys_op)
                .args(["power", op])
                .status()
                .is_ok_and(|s| s.success())
            {
                return Ok(());
            }
        }
    }

    if Command::new("sudo")
        .arg("-n")
        .arg(program)
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
    {
        return Ok(());
    }

    let out = Command::new("pkexec")
        .arg(program)
        .args(args)
        .output()
        .map_err(|e| format!("Authorization failed for {}: {}", program, e))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("Privilege check canceled or failed for {}", program)
        } else {
            err
        })
    }
}

fn write_sys_power_state(target: &str) -> Result<(), String> {
    let sys_path = Path::new("/sys/power/state");
    if !sys_path.exists() {
        return Err("Kernel /sys/power/state interface is unavailable on this host".to_string());
    }
    let supported = fs::read_to_string(sys_path).unwrap_or_default();
    let chosen = if supported.split_whitespace().any(|t| t == target) {
        target
    } else if target == "mem" && supported.split_whitespace().any(|t| t == "freeze") {
        "freeze"
    } else {
        return Err(format!(
            "Power state '{}' unsupported on this hardware/VM (supported: {})",
            target,
            supported.trim()
        ));
    };

    run_sync();
    if current_euid() == 0 {
        fs::write(sys_path, format!("{}\n", chosen))
            .map_err(|e| format!("Failed entering '{}': {}", chosen, e))
    } else {
        let cmd = format!("sync && printf '%s\\n' '{}' > /sys/power/state", chosen);
        run_privileged_or_direct("/bin/sh", &["-c", &cmd])
    }
}

fn run_systemctl_or_fallback(
    systemd: bool,
    systemctl_arg: &str,
    busybox_cmd: Option<&str>,
    fallback_bins: &[&'static str],
    sys_state: Option<&str>,
    ok_label: &str,
    missing_err: &str,
) -> Result<String, String> {
    if systemd {
        if let Some(sys) = first_existing_bin(&["/bin/systemctl", "/usr/bin/systemctl"]) {
            return run_privileged_or_direct(sys, &[systemctl_arg])
                .map(|_| ok_label.to_string());
        }
    }
    if let Some(state) = sys_state {
        return write_sys_power_state(state).map(|_| ok_label.to_string());
    }
    if let Some(bb) = busybox_cmd {
        if Path::new("/bin/busybox").exists() {
            return run_privileged_or_direct("/bin/busybox", &[bb, "-f"])
                .map(|_| ok_label.to_string());
        }
    }
    if let Some(bin) = first_existing_bin(fallback_bins) {
        return run_privileged_or_direct(bin, &[]).map(|_| ok_label.to_string());
    }
    Err(missing_err.to_string())
}

/// Executes a selected system power action safely.
pub fn execute_power_action(action: PowerAction, dry_run: bool) -> Result<String, String> {
    if action == PowerAction::Cancel {
        return Ok("Cancelled".to_string());
    }
    let systemd = is_systemd_running();
    if dry_run {
        let plan = planned_command_summary(action, systemd).join(" && ");
        return Ok(format!("[Dry Run] {} ({})", action.label(), plan));
    }

    match action {
        PowerAction::Cancel => Ok("Cancelled".to_string()),
        PowerAction::Suspend => run_systemctl_or_fallback(
            systemd,
            "suspend",
            None,
            &[],
            Some("mem"),
            "Suspended",
            "Suspend unavailable",
        ),
        PowerAction::Hibernate => run_systemctl_or_fallback(
            systemd,
            "hibernate",
            None,
            &[],
            Some("disk"),
            "Hibernated",
            "Hibernate unavailable",
        ),
        PowerAction::Restart => {
            run_sync();
            run_systemctl_or_fallback(
                systemd,
                "reboot",
                Some("reboot"),
                &["/sbin/reboot", "/usr/sbin/reboot", "/bin/reboot"],
                None,
                "Restarting",
                "No reboot command available",
            )
        }
        PowerAction::ShutDown => {
            run_sync();
            run_systemctl_or_fallback(
                systemd,
                "poweroff",
                Some("poweroff"),
                &["/sbin/poweroff", "/usr/sbin/poweroff", "/bin/poweroff"],
                None,
                "Shutting down",
                "No poweroff command available",
            )
        }
    }
}
