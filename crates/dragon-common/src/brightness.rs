//! Universal Screen Brightness Controller (`brightness.rs`) shared across BesOS
//! compositor (`libbesos-wm.so`) and Display Settings (`bes-display`).
//!
//! Two-tier brightness architecture ensuring screen brightness works on EVERY computer:
//! 1. **Hardware Backlight (`/sys/class/backlight`)**: Prioritizes native KMS `raw`
//!    controllers (`intel_backlight`, `amdgpu_bl*`, `nvidia_*`) over `platform`
//!    (`dell_backlight`, `thinkpad_screen`, `apple_backlight`) and `firmware` (`acpi_video*`).
//!    Falls back to `brightnessctl` if direct sysfs write is denied by permissions.
//! 2. **Compositor Display Brightness Fallback**: When no writable hardware backlight exists
//!    (external monitors, desktop PCs, VMs/QEMU, `simpledrm`, Safe Graphics `nomodeset`, or
//!    laptops without KMS backlight sysfs), seamlessly drives the compositor's 3-tier
//!    output filter (DRM CRTC gamma LUT -> GLES2 multiply pass -> Pixman scanout LUT)
//!    via `$XDG_RUNTIME_DIR/besos-wm.sock` without conflicting with Redshift color temperature.

use crate::color_temp::{BRIGHTNESS_MAX_PCT, BRIGHTNESS_MIN_PCT};
use crate::config::{
    atomic_write_bytes, besos_user_config_dir, find_besos_config_file, parse_toml_kv,
};
use crate::window_layout::send_wm_command;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Describes which brightness backend is active on the current machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrightnessBackend {
    /// Hardware panel LED backlight under `/sys/class/backlight/<name>`.
    Hardware(String),
    /// Universal compositor brightness via DRM CRTC gamma / GLES2 / Pixman scanout LUT.
    Compositor,
}

impl BrightnessBackend {
    pub fn display_label(&self) -> String {
        match self {
            BrightnessBackend::Hardware(name) => format!("Hardware Backlight ({})", name),
            BrightnessBackend::Compositor => "Display Brightness (Compositor)".to_string(),
        }
    }
}

/// Snapshot of current effective brightness percentage (`10..=100`) and active backend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrightnessInfo {
    pub pct: u32,
    pub backend: BrightnessBackend,
}

/// Discovered sysfs backlight device metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BacklightDevice {
    pub name: String,
    pub path: PathBuf,
    pub max_brightness: i64,
    pub cur_brightness: i64,
    pub type_priority: u8,
    pub writable: bool,
}

impl BacklightDevice {
    pub fn current_pct(&self) -> u32 {
        if self.max_brightness <= 0 {
            return BRIGHTNESS_MAX_PCT;
        }
        let pct = ((self.cur_brightness * 100 + self.max_brightness / 2) / self.max_brightness)
            .clamp(BRIGHTNESS_MIN_PCT as i64, BRIGHTNESS_MAX_PCT as i64);
        pct as u32
    }
}

fn read_trimmed(path: &Path) -> String {
    fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn backlight_type_priority(kind: &str) -> u8 {
    match kind.trim().to_ascii_lowercase().as_str() {
        "raw" => 0,      // Direct KMS GPU PWM (intel_backlight, amdgpu_bl0, nvidia_0)
        "platform" => 1, // Vendor ACPI/WMI (dell_backlight, thinkpad_screen, gmux_backlight)
        "firmware" => 2, // Generic ACPI BIOS (acpi_video0)
        _ => 3,
    }
}

/// Enumerates all valid backlight controllers under `backlight_dir`, sorted by:
/// writable first -> `raw` > `platform` > `firmware` -> deterministic name order.
pub fn list_backlights_in_dir(backlight_dir: &Path) -> Vec<BacklightDevice> {
    let Ok(entries) = fs::read_dir(backlight_dir) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for ent in entries.flatten() {
        let dir = ent.path();
        let name = ent.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let max_v = read_trimmed(&dir.join("max_brightness"))
            .parse::<i64>()
            .unwrap_or(0);
        if max_v <= 0 {
            continue;
        }
        let cur_v = read_trimmed(&dir.join("brightness"))
            .parse::<i64>()
            .or_else(|_| read_trimmed(&dir.join("actual_brightness")).parse::<i64>())
            .unwrap_or(max_v)
            .clamp(0, max_v);
        let kind = read_trimmed(&dir.join("type"));
        let br_path = dir.join("brightness");
        let writable = OpenOptions::new().write(true).open(&br_path).is_ok();

        list.push(BacklightDevice {
            name,
            path: dir,
            max_brightness: max_v,
            cur_brightness: cur_v,
            type_priority: backlight_type_priority(&kind),
            writable,
        });
    }

    list.sort_by(|a, b| {
        b.writable
            .cmp(&a.writable)
            .then_with(|| a.type_priority.cmp(&b.type_priority))
            .then_with(|| a.name.cmp(&b.name))
    });
    list
}

/// Returns the best available hardware backlight controller under `backlight_dir`.
pub fn find_best_backlight_in_dir(backlight_dir: &Path) -> Option<BacklightDevice> {
    list_backlights_in_dir(backlight_dir).into_iter().next()
}

/// Sets hardware backlight percentage (`10..=100`) on the highest-priority writable controller
/// under `backlight_dir`. Returns `Some((controller_name, actual_pct))` on success.
pub fn set_backlight_pct_in_dir(backlight_dir: &Path, target_pct: u32) -> Option<(String, u32)> {
    let pct = target_pct.clamp(BRIGHTNESS_MIN_PCT, BRIGHTNESS_MAX_PCT);
    let devices = list_backlights_in_dir(backlight_dir);
    for dev in &devices {
        if !dev.writable {
            continue;
        }
        let min_v = ((dev.max_brightness * 5) / 100).max(1);
        let raw = ((dev.max_brightness * pct as i64 + 50) / 100).clamp(min_v, dev.max_brightness);
        if fs::write(dev.path.join("brightness"), format!("{}\n", raw)).is_ok() {
            return Some((dev.name.clone(), pct));
        }
    }
    None
}

/// Steps hardware backlight under `backlight_dir` by `delta_pct` (e.g. `-5` or `+5`),
/// clamping minimum brightness to at least 5% raw (or `1`) so the panel never goes pitch black.
/// Returns `Some((controller_name, new_pct))` if a controller was updated.
pub fn step_backlight_pct_in_dir(backlight_dir: &Path, delta_pct: i32) -> Option<(String, u32)> {
    let devices = list_backlights_in_dir(backlight_dir);
    for dev in &devices {
        if !dev.writable {
            continue;
        }
        let step = ((dev.max_brightness * delta_pct.abs() as i64) / 100).max(1);
        let min_v = ((dev.max_brightness * 5) / 100).max(1);
        let next_v = if delta_pct >= 0 {
            (dev.cur_brightness + step).min(dev.max_brightness)
        } else {
            (dev.cur_brightness - step).max(min_v)
        };
        if fs::write(dev.path.join("brightness"), format!("{}\n", next_v)).is_ok() {
            let new_pct = ((next_v * 100 + dev.max_brightness / 2) / dev.max_brightness)
                .clamp(BRIGHTNESS_MIN_PCT as i64, BRIGHTNESS_MAX_PCT as i64)
                as u32;
            return Some((dev.name.clone(), new_pct));
        }
    }
    None
}

fn try_brightnessctl_set(pct: u32) -> bool {
    let bin = Path::new("/usr/bin/brightnessctl");
    if !bin.exists() {
        return false;
    }
    Command::new(bin)
        .args(["-q", "set", &format!("{}%", pct)])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn brightness_config_save_path() -> PathBuf {
    besos_user_config_dir()
        .map(|d| d.join("brightness.toml"))
        .unwrap_or_else(|| PathBuf::from("/tmp/besos/brightness.toml"))
}

/// Loads persisted screen brightness (`10..=100`, default `100`) from `brightness.toml`.
pub fn load_saved_brightness_pct() -> u32 {
    let Some((path, _)) = find_besos_config_file("brightness.toml") else {
        return BRIGHTNESS_MAX_PCT;
    };
    let Ok(txt) = fs::read_to_string(path) else {
        return BRIGHTNESS_MAX_PCT;
    };
    for (k, v) in parse_toml_kv(&txt) {
        if k == "brightness" || k == "brightness_pct" {
            if let Ok(n) = v.trim_end_matches('%').parse::<u32>() {
                return n.clamp(BRIGHTNESS_MIN_PCT, BRIGHTNESS_MAX_PCT);
            }
        }
    }
    BRIGHTNESS_MAX_PCT
}

/// Atomically persists screen brightness (`10..=100`) to `brightness.toml`.
pub fn save_brightness_pct(pct: u32) {
    let clamped = pct.clamp(BRIGHTNESS_MIN_PCT, BRIGHTNESS_MAX_PCT);
    let path = brightness_config_save_path();
    let content = format!("brightness = {}\n", clamped);
    if atomic_write_bytes(&path, content.as_bytes(), None, false).is_err() {
        let _ = fs::write(&path, content);
    }
}

/// Returns the current effective screen brightness and which backend controls it.
pub fn get_current_brightness() -> BrightnessInfo {
    let bl_dir = Path::new("/sys/class/backlight");
    if let Some(dev) = find_best_backlight_in_dir(bl_dir) {
        if dev.writable || Path::new("/usr/bin/brightnessctl").exists() {
            return BrightnessInfo {
                pct: dev.current_pct(),
                backend: BrightnessBackend::Hardware(dev.name),
            };
        }
    }
    BrightnessInfo {
        pct: load_saved_brightness_pct(),
        backend: BrightnessBackend::Compositor,
    }
}

/// Applies screen brightness (`10..=100%`) using hardware backlight if available & writable,
/// otherwise seamlessly applying compositor brightness via IPC (never double-dimming).
pub fn apply_screen_brightness(target_pct: u32) -> BrightnessInfo {
    let pct = target_pct.clamp(BRIGHTNESS_MIN_PCT, BRIGHTNESS_MAX_PCT);
    let bl_dir = Path::new("/sys/class/backlight");

    if let Some((name, actual_pct)) = set_backlight_pct_in_dir(bl_dir, pct) {
        save_brightness_pct(actual_pct);
        // Keep compositor brightness neutral (100%) so hardware + software never double-dim
        let _ = send_wm_command("brightness 100");
        return BrightnessInfo {
            pct: actual_pct,
            backend: BrightnessBackend::Hardware(name),
        };
    }

    if let Some(dev) = find_best_backlight_in_dir(bl_dir) {
        if try_brightnessctl_set(pct) {
            save_brightness_pct(pct);
            let _ = send_wm_command("brightness 100");
            return BrightnessInfo {
                pct,
                backend: BrightnessBackend::Hardware(dev.name),
            };
        }
    }

    // Universal fallback: compositor-level brightness (DRM CRTC gamma / GLES2 / Pixman LUT)
    save_brightness_pct(pct);
    let _ = send_wm_command(&format!("brightness {}", pct));
    BrightnessInfo {
        pct,
        backend: BrightnessBackend::Compositor,
    }
}

/// Adjusts screen brightness relative to current level (`delta_pct`, e.g. `-5` or `+5`).
pub fn step_screen_brightness(delta_pct: i32) -> BrightnessInfo {
    let cur = get_current_brightness();
    let target = (cur.pct as i32 + delta_pct).clamp(BRIGHTNESS_MIN_PCT as i32, BRIGHTNESS_MAX_PCT as i32) as u32;
    apply_screen_brightness(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_backlight_priority_prefers_raw_over_platform_and_firmware() {
        let tmp = std::env::temp_dir().join(format!("bes_bl_prio_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let acpi = tmp.join("acpi_video0");
        let dell = tmp.join("dell_backlight");
        let intel = tmp.join("intel_backlight");
        fs::create_dir_all(&acpi).unwrap();
        fs::create_dir_all(&dell).unwrap();
        fs::create_dir_all(&intel).unwrap();

        fs::write(acpi.join("type"), "firmware\n").unwrap();
        fs::write(acpi.join("max_brightness"), "15\n").unwrap();
        fs::write(acpi.join("brightness"), "15\n").unwrap();

        fs::write(dell.join("type"), "platform\n").unwrap();
        fs::write(dell.join("max_brightness"), "15\n").unwrap();
        fs::write(dell.join("brightness"), "15\n").unwrap();

        fs::write(intel.join("type"), "raw\n").unwrap();
        fs::write(intel.join("max_brightness"), "1000\n").unwrap();
        fs::write(intel.join("brightness"), "800\n").unwrap();

        let best = find_best_backlight_in_dir(&tmp).unwrap();
        assert_eq!(best.name, "intel_backlight");
        assert_eq!(best.current_pct(), 80);

        // Setting brightness updates intel_backlight only, leaving acpi_video0 untouched
        let (name, pct) = set_backlight_pct_in_dir(&tmp, 50).unwrap();
        assert_eq!(name, "intel_backlight");
        assert_eq!(pct, 50);
        assert_eq!(read_trimmed(&intel.join("brightness")), "500");
        assert_eq!(read_trimmed(&acpi.join("brightness")), "15");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_step_backlight_clamps_safely_and_handles_small_ranges() {
        let tmp = std::env::temp_dir().join(format!("bes_bl_step_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let bl = tmp.join("intel_backlight");
        fs::create_dir_all(&bl).unwrap();
        fs::write(bl.join("type"), "raw\n").unwrap();
        fs::write(bl.join("max_brightness"), "1000\n").unwrap();
        fs::write(bl.join("brightness"), "100\n").unwrap();

        let (_, p1) = step_backlight_pct_in_dir(&tmp, 5).unwrap();
        assert_eq!(p1, 15);
        assert_eq!(read_trimmed(&bl.join("brightness")), "150");

        fs::write(bl.join("brightness"), "60\n").unwrap();
        let _ = step_backlight_pct_in_dir(&tmp, -5).unwrap();
        assert_eq!(read_trimmed(&bl.join("brightness")), "50");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_save_and_load_brightness_config_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("bes_bl_cfg_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        std::env::set_var("BESOS_CONFIG_DIR", &tmp);

        assert_eq!(load_saved_brightness_pct(), 100);
        save_brightness_pct(65);
        assert_eq!(load_saved_brightness_pct(), 65);
        // Minimum clamp protection against black screen
        save_brightness_pct(0);
        assert_eq!(load_saved_brightness_pct(), BRIGHTNESS_MIN_PCT);

        std::env::remove_var("BESOS_CONFIG_DIR");
        let _ = fs::remove_dir_all(&tmp);
    }
}
