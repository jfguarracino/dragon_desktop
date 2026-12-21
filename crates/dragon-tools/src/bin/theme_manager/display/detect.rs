//! Live Weston compositor head probing, DRM/KMS sysfs discovery, and saved-config reconciliation.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use dragon_common::display_ipc::{
    displays_state_path, load_ui_scale, parse_live_displays, send_wm_display_command,
    LiveDisplayHead,
};

use super::model::{
    parse_drm_mode_line, recalculate_positions, refresh_rates_for_resolution, DisplayConfig,
    DisplayInfo, DisplayLayoutMode, DisplayRotation, STANDARD_REFRESH_RATES, STANDARD_RESOLUTIONS,
};
use super::persist::load_display_config;

fn format_make_model(make: &str, model: &str) -> String {
    let mk = make.trim();
    let md = model.trim();
    match (mk.is_empty(), md.is_empty()) {
        (true, true) => String::new(),
        (false, true) => mk.to_string(),
        (true, false) => md.to_string(),
        (false, false) => {
            if md.to_ascii_lowercase().starts_with(&mk.to_ascii_lowercase()) {
                md.to_string()
            } else {
                format!("{mk} {md}")
            }
        }
    }
}

fn default_virtual_display(name: String, is_primary: bool, pos_x: i32, make_model: &str, managed: bool) -> DisplayInfo {
    let res_list: Vec<(u32, u32)> = STANDARD_RESOLUTIONS.iter().map(|&(w, h, _)| (w, h)).collect();
    let modes: Vec<(u32, u32, u32)> = res_list.iter().map(|&(w, h)| (w, h, 60)).collect();
    DisplayInfo {
        name,
        connected: true,
        enabled: true,
        is_primary,
        resolution: (1920, 1080),
        available_resolutions: res_list,
        refresh_rate: 60,
        available_refresh_rates: STANDARD_REFRESH_RATES.to_vec(),
        rotation: DisplayRotation::Normal,
        scale: 1.0,
        position: (pos_x, 0),
        make_model: make_model.to_string(),
        available_modes: modes,
        preferred_resolution: Some((1920, 1080)),
        managed_by_compositor: managed,
    }
}

fn display_info_from_weston_head(h: &LiveDisplayHead) -> DisplayInfo {
    let mut avail_res: Vec<(u32, u32)> = Vec::new();
    let mut avail_rates: Vec<u32> = Vec::new();
    let mut avail_modes: Vec<(u32, u32, u32)> = Vec::new();
    for m in &h.modes {
        let hz = m.refresh_hz();
        if !avail_res.contains(&(m.width, m.height)) {
            avail_res.push((m.width, m.height));
        }
        if !avail_rates.contains(&hz) {
            avail_rates.push(hz);
        }
        if !avail_modes.contains(&(m.width, m.height, hz)) {
            avail_modes.push((m.width, m.height, hz));
        }
    }

    let preferred = avail_res.first().copied();
    let active_res = if h.width > 0 && h.height > 0 {
        (h.width, h.height)
    } else {
        preferred.unwrap_or((1920, 1080))
    };
    let active_hz = if h.refresh_mhz > 0 {
        ((h.refresh_mhz + 500) / 1000).max(1)
    } else {
        avail_rates.first().copied().unwrap_or(60)
    };
    if !avail_res.contains(&active_res) {
        avail_res.insert(0, active_res);
    }
    if !avail_rates.contains(&active_hz) {
        avail_rates.push(active_hz);
    }
    if !avail_modes.contains(&(active_res.0, active_res.1, active_hz)) {
        avail_modes.push((active_res.0, active_res.1, active_hz));
    }
    avail_rates.sort_by(|a, b| b.cmp(a));

    DisplayInfo {
        name: h.name.clone(),
        connected: h.connected || h.enabled,
        enabled: h.enabled,
        is_primary: h.x == 0 && h.y == 0 && h.enabled,
        resolution: active_res,
        available_resolutions: avail_res,
        refresh_rate: active_hz,
        available_refresh_rates: avail_rates,
        rotation: DisplayRotation::from_wl_transform(h.transform),
        scale: (h.scale.max(1)) as f64,
        position: (h.x, h.y),
        make_model: format_make_model(&h.make, &h.model),
        available_modes: avail_modes,
        preferred_resolution: preferred.or(Some(active_res)),
        managed_by_compositor: true,
    }
}

/// Scans a DRM sysfs directory (typically `/sys/class/drm`) for connected display connectors.
pub fn scan_drm_sysfs_dir(drm_path: &Path) -> Vec<DisplayInfo> {
    let mut detected = Vec::new();
    let Ok(entries) = fs::read_dir(drm_path) else {
        return detected;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name().to_string_lossy().to_string();
        if !(file_name.starts_with("card") && file_name.contains('-')) {
            continue;
        }
        let status_path = entry.path().join("status");
        if !status_path.exists() {
            continue;
        }
        let status_lower = fs::read_to_string(&status_path)
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();

        let connector_name = file_name
            .find('-')
            .map(|pos| file_name[pos + 1..].to_string())
            .unwrap_or(file_name);

        let mut modes_list: Vec<(u32, u32)> = Vec::new();
        if let Ok(modes_str) = fs::read_to_string(entry.path().join("modes")) {
            for line in modes_str.lines() {
                if let Some((w, h)) = parse_drm_mode_line(line) {
                    if !modes_list.contains(&(w, h)) {
                        modes_list.push((w, h));
                    }
                }
            }
        }

        let enabled_path = entry.path().join("enabled");
        let is_enabled = if enabled_path.exists() {
            fs::read_to_string(&enabled_path)
                .unwrap_or_default()
                .trim()
                .eq_ignore_ascii_case("enabled")
        } else {
            status_lower == "connected"
        };

        // Older HDMI/VGA/DP bridges may report "unknown" while active or advertising EDID modes.
        let is_connected = status_lower == "connected"
            || (status_lower == "unknown" && (is_enabled || !modes_list.is_empty()));
        if !is_connected || detected.iter().any(|d: &DisplayInfo| d.name == connector_name) {
            continue;
        }

        let preferred = modes_list.first().copied();
        let native_res = preferred.unwrap_or((1920, 1080));
        if modes_list.is_empty() {
            for &(w, h, _) in STANDARD_RESOLUTIONS {
                modes_list.push((w, h));
            }
        }
        let avail_modes = modes_list.iter().map(|&(w, h)| (w, h, 60)).collect();

        detected.push(DisplayInfo {
            name: connector_name,
            connected: true,
            enabled: is_enabled,
            is_primary: false,
            resolution: native_res,
            available_resolutions: modes_list,
            refresh_rate: 60,
            available_refresh_rates: vec![60],
            rotation: DisplayRotation::Normal,
            scale: 1.0,
            position: (0, 0),
            make_model: String::new(),
            available_modes: avail_modes,
            preferred_resolution: preferred.or(Some(native_res)),
            managed_by_compositor: false,
        });
    }
    detected
}

/// Actively asks kernel DRM & Weston to re-probe all HDMI/DP/VGA connectors.
pub fn trigger_hardware_display_reprobe() {
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if fname.starts_with("card") && fname.contains('-') {
                let status_path = entry.path().join("status");
                if status_path.exists() {
                    let _ = fs::write(&status_path, "detect");
                }
            }
        }
    }

    for udevadm in ["/bin/udevadm", "/usr/bin/udevadm"] {
        if Path::new(udevadm).exists() {
            let _ = std::process::Command::new(udevadm)
                .args(["trigger", "--subsystem-match=drm", "--action=change"])
                .output();
            break;
        }
    }

    let state_path = displays_state_path();
    let before_mtime = fs::metadata(&state_path).and_then(|m| m.modified()).ok();
    if send_wm_display_command("display-refresh") {
        let deadline = Instant::now() + Duration::from_millis(250);
        while Instant::now() < deadline {
            if let Ok(mt) = fs::metadata(&state_path).and_then(|m| m.modified()) {
                if before_mtime.is_none_or(|prev| mt > prev) {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Probes live Weston compositor heads and kernel DRM/KMS sysfs to discover connected monitors.
pub fn detect_system_displays() -> DisplayConfig {
    detect_system_displays_with_reprobe(false)
}

/// Same as [`detect_system_displays`], optionally triggering an active kernel DRM + Weston re-probe.
pub fn detect_system_displays_with_reprobe(reprobe: bool) -> DisplayConfig {
    if let Ok(sim_count) = std::env::var("BESOS_VIRTUAL_DISPLAYS") {
        let count: usize = sim_count.parse().unwrap_or(1);
        let detected: Vec<DisplayInfo> = (1..=count)
            .map(|i| {
                default_virtual_display(
                    format!("Virtual-{i}"),
                    i == 1,
                    (i as i32 - 1) * 1920,
                    "Virtual Monitor",
                    true,
                )
            })
            .collect();
        let primary = detected.first().map(|d| d.name.clone()).unwrap_or_default();
        let mode = if detected.len() > 1 {
            DisplayLayoutMode::Expanded
        } else {
            DisplayLayoutMode::Single
        };
        let mut config = DisplayConfig { mode, primary, displays: detected };
        recalculate_positions(&mut config);
        return config;
    }

    if reprobe {
        trigger_hardware_display_reprobe();
    } else if !displays_state_path().exists() {
        let _ = send_wm_display_command("display-refresh");
        std::thread::sleep(Duration::from_millis(60));
    }

    let mut detected: Vec<DisplayInfo> = Vec::new();
    let mut live_mirrored = false;
    if let Ok(raw) = fs::read_to_string(displays_state_path()) {
        let heads = parse_live_displays(&raw);
        let enabled_heads: Vec<&LiveDisplayHead> = heads.iter().filter(|h| h.enabled).collect();
        if enabled_heads.len() > 1 && enabled_heads.iter().all(|h| h.x == 0 && h.y == 0) {
            live_mirrored = true;
        }
        for h in &heads {
            detected.push(display_info_from_weston_head(h));
        }
    }

    for drm_d in scan_drm_sysfs_dir(Path::new("/sys/class/drm")) {
        if let Some(existing) = detected.iter_mut().find(|d| d.name == drm_d.name) {
            if existing.available_resolutions.is_empty() && !drm_d.available_resolutions.is_empty() {
                existing.available_resolutions = drm_d.available_resolutions;
            }
        } else {
            detected.push(drm_d);
        }
    }

    // Sort internal laptop panels (`eDP-*`, `LVDS-*`, `DSI-*`) before external outputs.
    detected.sort_by(|a, b| {
        let prio = |n: &str| {
            u8::from(!(n.starts_with("eDP") || n.starts_with("LVDS") || n.starts_with("DSI")))
        };
        prio(&a.name).cmp(&prio(&b.name)).then_with(|| a.name.cmp(&b.name))
    });

    if detected.is_empty() {
        detected.push(default_virtual_display("Virtual-1".to_string(), true, 0, "", false));
    }

    let saved_ui_scale = load_ui_scale();
    let saved_cfg = load_display_config();

    for d in &mut detected {
        if d.managed_by_compositor {
            if d.scale < 1.5 && saved_ui_scale > 1.05 && saved_ui_scale < 1.85 {
                d.scale = saved_ui_scale;
            } else if let Some(ref saved) = saved_cfg {
                if let Some(sd) = saved.displays.iter().find(|s| s.name == d.name) {
                    if d.scale < 1.5 && sd.scale > 1.05 && sd.scale < 1.85 {
                        d.scale = sd.scale;
                    }
                }
            }
        } else if let Some(ref saved) = saved_cfg {
            if let Some(sd) = saved.displays.iter().find(|s| s.name == d.name) {
                d.enabled = sd.enabled;
                if d.available_resolutions.contains(&sd.resolution) {
                    d.resolution = sd.resolution;
                }
                d.refresh_rate = sd.refresh_rate;
                d.rotation = sd.rotation;
                d.scale = sd.scale;
            }
        }
    }

    let fallback_primary = || {
        detected
            .iter()
            .find(|d| d.enabled && d.position == (0, 0))
            .or_else(|| detected.iter().find(|d| d.enabled))
            .or_else(|| detected.first())
            .map(|d| d.name.clone())
            .unwrap_or_default()
    };
    let primary_name = saved_cfg
        .as_ref()
        .filter(|saved| detected.iter().any(|d| d.name == saved.primary && d.enabled))
        .map(|saved| saved.primary.clone())
        .unwrap_or_else(fallback_primary);

    for d in &mut detected {
        d.is_primary = d.name == primary_name;
    }

    let mode = if detected.len() <= 1 {
        DisplayLayoutMode::Single
    } else if live_mirrored {
        DisplayLayoutMode::Mirrored
    } else if let Some(ref saved) = saved_cfg {
        // Never trap a newly attached second monitor in Single mode.
        match saved.mode {
            DisplayLayoutMode::Mirrored => DisplayLayoutMode::Mirrored,
            DisplayLayoutMode::Expanded | DisplayLayoutMode::Single => DisplayLayoutMode::Expanded,
        }
    } else {
        DisplayLayoutMode::Expanded
    };

    let mut config = DisplayConfig { mode, primary: primary_name, displays: detected };
    recalculate_positions(&mut config);
    config
}

/// Reconciles a previously persisted `DisplayConfig` onto live hardware outputs,
/// guaranteeing at least one connected output remains enabled.
pub fn merge_saved_displays_into_live(
    live: &DisplayConfig,
    saved: &DisplayConfig,
) -> DisplayConfig {
    let mut merged = live.clone();

    for d in &mut merged.displays {
        if let Some(sd) = saved.displays.iter().find(|s| s.name == d.name) {
            d.enabled = sd.enabled;
            if sd.resolution.0 > 0
                && sd.resolution.1 > 0
                && (d.available_resolutions.is_empty()
                    || d.available_resolutions.contains(&sd.resolution))
            {
                d.resolution = sd.resolution;
            }
            if sd.refresh_rate > 0 {
                let rates = refresh_rates_for_resolution(d, d.resolution.0, d.resolution.1);
                if rates.contains(&sd.refresh_rate) {
                    d.refresh_rate = sd.refresh_rate;
                } else if let Some(&best) = rates.first() {
                    d.refresh_rate = best;
                }
            }
            d.rotation = sd.rotation;
            if (0.75..=3.0).contains(&sd.scale) {
                d.scale = sd.scale;
            }
            d.position = sd.position;
        }
    }

    // Safety invariant: never leave all connected displays disabled.
    if !merged.displays.iter().any(|d| d.enabled) {
        if let Some(first) = merged.displays.first_mut() {
            first.enabled = true;
        }
    }

    let primary = if merged
        .displays
        .iter()
        .any(|d| d.name == saved.primary && d.enabled)
    {
        saved.primary.clone()
    } else {
        merged
            .displays
            .iter()
            .find(|d| d.enabled)
            .map(|d| d.name.clone())
            .unwrap_or_default()
    };
    merged.primary = primary.clone();
    for d in &mut merged.displays {
        d.is_primary = d.name == primary;
    }

    let enabled_count = merged.displays.iter().filter(|d| d.enabled).count();
    merged.mode = if enabled_count <= 1 {
        DisplayLayoutMode::Single
    } else {
        match saved.mode {
            DisplayLayoutMode::Mirrored => DisplayLayoutMode::Mirrored,
            DisplayLayoutMode::Expanded | DisplayLayoutMode::Single => DisplayLayoutMode::Expanded,
        }
    };

    recalculate_positions(&mut merged);
    merged
}
