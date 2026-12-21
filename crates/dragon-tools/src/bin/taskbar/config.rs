//! Taskbar configuration persistence, atomic saving, live desktop previewing,
//! and active desktop shell synchronization without terminating the settings app.

use std::fs;
use std::path::{Path, PathBuf};

use dragon_ui::system_status::{
    load_active_theme_with_fallback, sync_live_weston_shell,
};
use dragon_ui::taskbar_config::{generate_bes_panel_ron, TaskbarConfig};

/// Determines if the current execution is within an active BesOS session,
/// or if an explicit deployment override is set.
pub fn is_besos_environment() -> bool {
    if std::env::var("BESOS_DEPLOY_HOST").map(|v| v == "1" || v == "true").unwrap_or(false) {
        return true;
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase();
    if desktop.contains("BESOS") {
        return true;
    }
    let session = std::env::var("DESKTOP_SESSION").unwrap_or_default().to_lowercase();
    if session.contains("besos") {
        return true;
    }
    false
}

/// Resolves the base directory where BesOS configuration files are persisted.
pub fn get_config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("BESOS_CONFIG_DIR") {
        PathBuf::from(dir)
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".config").join("besos")
    } else {
        PathBuf::from("/tmp").join("besos")
    }
}

/// Returns the absolute path to the persistent taskbar TOML file (`~/.config/besos/taskbar.toml`).
pub fn get_config_path() -> PathBuf {
    get_config_dir().join("taskbar.toml")
}

/// Resolves the system panel configuration directory where Panel RON manifests reside.
pub fn get_bes_panel_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("BES_CONFIG_DIR") {
        PathBuf::from(dir)
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".config").join("besos")
    } else {
        PathBuf::from("/tmp").join("bes-panel")
    }
}

/// Returns the absolute path to the target panel RON manifest file.
pub fn get_bes_panel_path() -> PathBuf {
    get_bes_panel_dir().join("panel.ron")
}

/// Atomically writes `content` to `path` via a sibling temporary file + `rename`
/// so the live desktop shell (`weston-desktop-shell`) never observes a truncated file.
pub fn write_atomic(path: &Path, content: &str) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config");
    let tmp_path = path.with_file_name(format!(".{}.tmp.{}", file_name, std::process::id()));
    fs::write(&tmp_path, content)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Loads the persistent [`TaskbarConfig`] from disk.
pub fn load_config() -> TaskbarConfig {
    let path = get_config_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(config) = toml::from_str::<TaskbarConfig>(&content) {
                return config;
            }
        }
    }
    TaskbarConfig::default()
}

/// Serializes and atomically saves the [`TaskbarConfig`] to TOML on disk.
pub fn save_config(config: &TaskbarConfig) -> anyhow::Result<()> {
    let mut updated = config.clone();
    updated.last_updated = Some(chrono::Utc::now().to_rfc3339());
    let toml_str = toml::to_string_pretty(&updated)?;
    write_atomic(&get_config_path(), &toml_str)?;
    Ok(())
}

/// Pushes a live desktop preview of `config` to the active user's desktop shell
/// without touching `/etc/skel` templates, so the user can inspect changes in real time
/// before choosing Cancel, Apply, or Accept.
pub fn preview_taskbar_configuration(config: &TaskbarConfig) -> anyhow::Result<()> {
    save_config(config)?;
    let ron_content = generate_bes_panel_ron(config);

    if is_besos_environment() || std::env::var("BES_CONFIG_DIR").is_ok() {
        let panel_path = get_bes_panel_path();
        write_atomic(&panel_path, &ron_content)?;

        let active_theme = load_active_theme_with_fallback(false);
        sync_live_weston_shell(&active_theme, config);
    } else {
        let _ = write_atomic(&get_config_dir().join("panel.ron"), &ron_content);
    }

    Ok(())
}

/// Atomically deploys and commits the generated configuration to active desktop paths
/// (including `/etc/skel/.config/besos` defaults when running as root) and signals
/// `weston-desktop-shell` via `SIGUSR1` without killing `bes-taskbar`.
pub fn apply_taskbar_configuration(config: &TaskbarConfig) -> anyhow::Result<()> {
    // 1. Save persistent user TOML atomically
    save_config(config)?;

    // 2. Generate and write RON file atomically
    let ron_content = generate_bes_panel_ron(config);

    if is_besos_environment() || std::env::var("BES_CONFIG_DIR").is_ok() {
        let panel_path = get_bes_panel_path();
        write_atomic(&panel_path, &ron_content)?;

        // Also persist to user skeleton directory when running as root
        let skel_besos = Path::new("/etc/skel/.config/besos");
        if skel_besos.exists() {
            let _ = write_atomic(&skel_besos.join("panel.ron"), &ron_content);
            let _ = save_config_to_path(config, &skel_besos.join("taskbar.toml"));
        }

        // 3. Synchronize Weston INI & notify `weston-desktop-shell` via SIGUSR1 immediately
        let active_theme = load_active_theme_with_fallback(false);
        sync_live_weston_shell(&active_theme, config);
    } else {
        let _ = write_atomic(&get_config_dir().join("panel.ron"), &ron_content);
    }

    Ok(())
}

fn save_config_to_path(config: &TaskbarConfig, path: &Path) -> anyhow::Result<()> {
    let toml_str = toml::to_string_pretty(config)?;
    write_atomic(path, &toml_str)?;
    Ok(())
}
