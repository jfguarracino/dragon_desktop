//! Persistent display configuration storage, Weston INI / GTK DPI sync, live IPC apply, and XRandR fallback.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dragon_common::display_ipc::{
    display_apply_path, display_result_path, resolve_ui_scale_components, save_ui_scale,
    send_wm_display_command, serialize_display_apply_plan, DisplayApplyPlan, DisplayApplyTarget,
};

use crate::config::get_config_dir;

use super::detect::{detect_system_displays, merge_saved_displays_into_live};
use super::model::{
    recalculate_positions, sanitize_connector_label, DisplayConfig, DisplayRotation,
};

const WESTON_MANAGED_BEGIN: &str = "# BEGIN BESOS MANAGED DISPLAYS";
const WESTON_MANAGED_END: &str = "# END BESOS MANAGED DISPLAYS";

pub fn get_displays_config_path() -> PathBuf {
    get_config_dir().join("displays.toml")
}

pub fn load_display_config() -> Option<DisplayConfig> {
    let path = get_displays_config_path();
    let content = fs::read_to_string(&path).ok()?;
    toml::from_str::<DisplayConfig>(&content).ok()
}

pub fn save_display_config(config: &DisplayConfig) -> anyhow::Result<PathBuf> {
    let dir = get_config_dir();
    fs::create_dir_all(&dir)?;
    let path = get_displays_config_path();
    let toml_str = toml::to_string_pretty(config)?;
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, &toml_str)?;
    fs::rename(&tmp, &path)?;
    Ok(path)
}

/// Generates the `outputs.ron` manifest for compositor compatibility.
pub fn generate_bes_outputs_ron(config: &DisplayConfig) -> String {
    let mut out = String::with_capacity(64 + config.displays.len() * 192);
    out.push_str("// BesOS Desktop Outputs - Managed by Display\n{\n");
    for d in &config.displays {
        let safe_name = sanitize_connector_label(&d.name);
        if safe_name.is_empty() {
            continue;
        }
        let (w, h) = d.resolution;
        let rate = d.refresh_rate as f64;
        let rot_str = match d.rotation {
            DisplayRotation::Normal => "Normal",
            DisplayRotation::Clockwise90 => "Clockwise90",
            DisplayRotation::Inverted180 => "Inverted180",
            DisplayRotation::CounterClockwise270 => "CounterClockwise270",
        };
        let (pos_x, pos_y) = d.position;
        let _ = write!(
            out,
            "    \"{safe_name}\": OutputConfig(\n\
             \x20       mode: ({w}, {h}, {rate:.1}),\n\
             \x20       scale: {:.2},\n\
             \x20       transform: {rot_str},\n\
             \x20       position: ({pos_x}, {pos_y}),\n\
             \x20       enabled: {},\n\
             \x20       xwayland_primary: {},\n\
             \x20   ),\n",
            d.scale, d.enabled, d.is_primary
        );
    }
    out.push_str("}\n");
    out
}

/// Updates `gtk-xft-dpi` inside a GTK `settings.ini` file cleanly while preserving other keys.
pub fn update_gtk_xft_dpi(settings_path: &Path, gtk_xft_dpi: i32) {
    let existing = fs::read_to_string(settings_path).unwrap_or_else(|_| "[Settings]\n".to_string());
    let mut lines: Vec<String> = Vec::new();
    let mut has_settings_header = false;
    let mut replaced = false;

    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("[Settings]") {
            has_settings_header = true;
            lines.push(line.to_string());
            continue;
        }
        if trimmed.starts_with("gtk-xft-dpi") {
            lines.push(format!("gtk-xft-dpi={gtk_xft_dpi}"));
            replaced = true;
            continue;
        }
        lines.push(line.to_string());
    }

    if !has_settings_header {
        lines.insert(0, "[Settings]".to_string());
    }
    if !replaced {
        lines.push(format!("gtk-xft-dpi={gtk_xft_dpi}"));
    }

    if let Some(parent) = settings_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(settings_path, format!("{}\n", lines.join("\n")));
}

/// Generates Weston `[output]` INI blocks for persistent reboot survival.
pub fn generate_weston_outputs_ini(config: &DisplayConfig) -> String {
    let mut out = String::with_capacity(80 + config.displays.len() * 96);
    out.push_str(WESTON_MANAGED_BEGIN);
    out.push('\n');
    for d in &config.displays {
        let safe_name = sanitize_connector_label(&d.name);
        if safe_name.is_empty() {
            continue;
        }
        let (ws_scale, _, _) = resolve_ui_scale_components(d.scale);
        let _ = writeln!(out, "[output]");
        let _ = writeln!(out, "name={safe_name}");
        if !d.enabled {
            out.push_str("mode=off\n");
        } else {
            let _ = writeln!(
                out,
                "mode={}x{}@{}",
                d.resolution.0,
                d.resolution.1,
                d.refresh_rate.max(1)
            );
            let _ = writeln!(out, "transform={}", d.rotation.to_weston_transform_str());
            let _ = writeln!(out, "scale={}", ws_scale.max(1));
        }
        out.push('\n');
    }
    out.push_str(WESTON_MANAGED_END);
    out.push('\n');
    out
}

/// Updates the managed `[output]` block inside a `weston.ini` file idempotently.
pub fn sync_weston_ini_outputs(weston_ini_path: &Path, config: &DisplayConfig) {
    let existing = fs::read_to_string(weston_ini_path).unwrap_or_default();
    let mut cleaned_lines: Vec<&str> = Vec::new();
    let mut inside_managed = false;
    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed == WESTON_MANAGED_BEGIN {
            inside_managed = true;
            continue;
        }
        if trimmed == WESTON_MANAGED_END {
            inside_managed = false;
            continue;
        }
        if !inside_managed {
            cleaned_lines.push(line);
        }
    }
    while cleaned_lines.last().is_some_and(|l| l.trim().is_empty()) {
        cleaned_lines.pop();
    }
    let mut new_content = cleaned_lines.join("\n");
    if !new_content.is_empty() {
        new_content.push_str("\n\n");
    }
    new_content.push_str(&generate_weston_outputs_ini(config));
    if let Some(parent) = weston_ini_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(weston_ini_path, new_content);
}

/// Applies `config` live in Weston (`libbesos-wm.so`), updates GTK DPI & shell scale,
/// persists `displays.toml` + `weston.ini` + `outputs.ron`, and returns the live apply status.
pub fn apply_display_config_detailed(config: &DisplayConfig) -> anyhow::Result<String> {
    let mut normalized = config.clone();
    recalculate_positions(&mut normalized);
    save_display_config(&normalized)?;

    let primary_scale = normalized
        .displays
        .iter()
        .find(|d| d.is_primary)
        .or_else(|| normalized.displays.first())
        .map(|d| d.scale)
        .unwrap_or(1.0);
    let _ = save_ui_scale(primary_scale);
    let (_, gtk_xft_dpi, _) = resolve_ui_scale_components(primary_scale);

    if let Ok(home) = std::env::var("HOME") {
        let home_path = PathBuf::from(&home);
        update_gtk_xft_dpi(&home_path.join(".config/gtk-3.0/settings.ini"), gtk_xft_dpi);
        update_gtk_xft_dpi(&home_path.join(".config/gtk-4.0/settings.ini"), gtk_xft_dpi);

        let bes_dir = home_path.join(".local/state/besos-comp");
        let _ = fs::create_dir_all(&bes_dir);
        let _ = fs::write(bes_dir.join("outputs.ron"), generate_bes_outputs_ron(&normalized));

        let user_weston = home_path.join(".config/weston.ini");
        if user_weston.exists() || Path::new("/etc/xdg/weston/weston.ini").exists() {
            sync_weston_ini_outputs(&user_weston, &normalized);
        }
    }
    let sys_weston = Path::new("/etc/xdg/weston/weston.ini");
    if sys_weston.exists() && fs::OpenOptions::new().write(true).open(sys_weston).is_ok() {
        sync_weston_ini_outputs(sys_weston, &normalized);
    }

    let plan = DisplayApplyPlan {
        mode: normalized.mode.as_ipc_str().to_string(),
        primary: normalized.primary.clone(),
        outputs: normalized
            .displays
            .iter()
            .map(|d| DisplayApplyTarget {
                name: d.name.clone(),
                enabled: d.enabled,
                is_primary: d.is_primary,
                width: d.resolution.0,
                height: d.resolution.1,
                refresh_hz: d.refresh_rate.max(1),
                transform: d.rotation.to_wl_transform(),
                scale_pct: (d.scale * 100.0).round().clamp(100.0, 250.0) as u32,
                x: d.position.0,
                y: d.position.1,
            })
            .collect(),
    };

    let apply_path = display_apply_path();
    let result_path = display_result_path();
    let _ = fs::remove_file(&result_path);
    let tmp_apply = apply_path.with_extension("tsv.tmp");
    let _ = fs::write(&tmp_apply, serialize_display_apply_plan(&plan));
    let _ = fs::rename(&tmp_apply, &apply_path);

    let mut live_status: Option<String> = None;
    if send_wm_display_command("display-apply") {
        let deadline = Instant::now() + Duration::from_millis(900);
        while Instant::now() < deadline {
            if let Ok(res_txt) = fs::read_to_string(&result_path) {
                let trimmed = res_txt.trim();
                if !trimmed.is_empty() {
                    live_status = Some(trimmed.to_string());
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    if std::env::var_os("DISPLAY").is_some() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        apply_xrandr(&normalized);
    }

    let active_count = normalized.displays.iter().filter(|d| d.enabled).count();
    if let Some(status) = live_status {
        if let Some(err_detail) = status.strip_prefix("ERR:") {
            anyhow::bail!("{}", err_detail.trim());
        }
        let ok_detail = status.strip_prefix("OK:").map(|s| s.trim()).unwrap_or(&status);
        Ok(format!("{ok_detail}."))
    } else {
        Ok(format!("Saved display configuration for {active_count} active display(s)."))
    }
}

/// Restores saved display settings from `~/.config/besos/displays.toml` onto live monitors.
pub fn restore_saved_displays() -> anyhow::Result<Option<String>> {
    let Some(saved) = load_display_config() else {
        return Ok(None);
    };
    let live = detect_system_displays();
    let merged = merge_saved_displays_into_live(&live, &saved);
    let status = apply_display_config_detailed(&merged)?;
    Ok(Some(status))
}

/// Dispatches multi-monitor display configuration to Weston (`libbesos-wm.so`) and config storage.
pub fn apply_display_config(config: &DisplayConfig) -> anyhow::Result<()> {
    let _ = apply_display_config_detailed(config)?;
    Ok(())
}

fn apply_xrandr(config: &DisplayConfig) {
    let mut args: Vec<String> = Vec::new();
    for d in &config.displays {
        let name_trimmed = d.name.trim();
        if name_trimmed.is_empty()
            || name_trimmed.starts_with('-')
            || !name_trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            eprintln!("  [WARN] Skipping unsafe display connector name: '{}'", d.name);
            continue;
        }

        args.push("--output".to_string());
        args.push(name_trimmed.to_string());
        if !d.enabled {
            args.push("--off".to_string());
        } else {
            args.push("--mode".to_string());
            args.push(format!("{}x{}", d.resolution.0, d.resolution.1));
            args.push("--rate".to_string());
            args.push(format!("{}", d.refresh_rate));
            args.push("--rotate".to_string());
            args.push(d.rotation.to_xrandr_str().to_string());
            args.push("--pos".to_string());
            args.push(format!("{}x{}", d.position.0, d.position.1));
            if d.is_primary {
                args.push("--primary".to_string());
            }
        }
    }
    if !args.is_empty() {
        let _ = std::process::Command::new("xrandr").args(&args).output();
    }
}
