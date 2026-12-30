//! Theme persistence, active theme loading/saving, and security validation.

use std::fs;
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};

use dragon_ui::system_status::{
    load_taskbar_config_from_disk, signal_processes_matching, sync_live_weston_shell,
    write_file_atomic,
};
use dragon_ui::theme_model::{BesTheme, ComponentType};
use dragon_common::sys::current_uid;

use super::sync::{sync_bes_theme, sync_gtk_stylesheets, sync_terminal_emulators};

#[derive(Deserialize)]
struct ThemeWrapper {
    theme: Option<BesTheme>,
}

#[derive(Serialize)]
struct ThemeWrapperRef<'a> {
    theme: &'a BesTheme,
}

fn parse_theme_toml(content: &str) -> Option<BesTheme> {
    if let Ok(w) = toml::from_str::<ThemeWrapper>(content) {
        if let Some(mut t) = w.theme {
            t.terminal_opacity = 1.00;
            return Some(t);
        }
    }
    toml::from_str::<BesTheme>(content).ok().map(|mut t| {
        t.terminal_opacity = 1.00;
        t
    })
}

fn format_terminal_toml(header_comment: &str, theme: &BesTheme) -> String {
    let rgb = theme.get_component_color(ComponentType::Terminal);
    format!(
        "# {header_comment}\n\
         [terminal]\n\
         background = \"{}\"\n\
         red = {}\n\
         green = {}\n\
         blue = {}\n\
         alpha = 100\n\
         opacity = 1.00\n",
        theme.terminal_color, rgb.r, rgb.g, rgb.b
    )
}

pub fn get_config_dir() -> PathBuf {
    dragon_common::paths::user_config_dir().unwrap_or_else(|| PathBuf::from("/etc/dragon"))
}

pub fn get_themes_dir() -> PathBuf {
    get_config_dir().join("themes")
}

pub fn get_active_theme_path() -> PathBuf {
    get_config_dir().join("active-theme.toml")
}

pub fn get_terminal_config_path() -> PathBuf {
    get_config_dir().join("terminal.toml")
}

pub fn get_background_config_path() -> PathBuf {
    get_config_dir().join("background.toml")
}

/// Determines if execution is within an active Dragon/BesOS session or explicit deploy override.
pub fn is_besos_environment() -> bool {
    dragon_common::paths::is_dragon_session_active()
}

/// Loads all available themes (official presets plus user custom themes).
pub fn load_all_themes() -> Vec<BesTheme> {
    let mut themes = BesTheme::built_in_presets();
    let themes_dir = get_themes_dir();
    if let Ok(entries) = fs::read_dir(&themes_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("toml") {
                continue;
            }
            if let Ok(content) = fs::read_to_string(&path) {
                if let Some(t) = parse_theme_toml(&content) {
                    if !themes.iter().any(|existing| existing.id == t.id) {
                        themes.push(t);
                    }
                }
            }
        }
    }
    themes
}

/// Loads the currently active theme from `~/.config/besos/active-theme.toml`, falling back
/// to [`BesTheme::default()`] while enforcing the 100% solid terminal opacity invariant.
pub fn load_active_theme() -> BesTheme {
    let active_path = get_active_theme_path();
    if let Ok(content) = fs::read_to_string(&active_path) {
        if let Some(t) = parse_theme_toml(&content) {
            return t;
        }
    }
    BesTheme::default()
}

/// Validates a theme identifier to prevent path traversal, null injection, and arbitrary writes.
///
/// Restricts characters strictly to ASCII alphanumeric, `-`, and `_`.
pub fn validate_theme_id(id: &str) -> anyhow::Result<()> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Theme ID cannot be empty");
    }
    if trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        anyhow::bail!("Path traversal sequence or path separator detected in theme ID '{}'", id);
    }
    for c in trimmed.chars() {
        if !c.is_ascii_alphanumeric() && c != '-' && c != '_' {
            anyhow::bail!(
                "Invalid character '{}' in theme ID '{}'. Only alphanumeric, '-', and '_' are permitted.",
                c,
                id
            );
        }
    }
    Ok(())
}

/// Saves a custom theme profile in `~/.config/besos/themes/<id>.toml`.
pub fn save_custom_theme(theme: &BesTheme) -> anyhow::Result<PathBuf> {
    validate_theme_id(&theme.id)?;
    let dir = get_themes_dir();
    fs::create_dir_all(&dir)?;

    let mut to_save = theme.clone();
    to_save.is_preset = false;
    to_save.terminal_opacity = 1.00;

    let file_path = dir.join(format!("{}.toml", to_save.id));
    let toml_str = toml::to_string_pretty(&ThemeWrapperRef { theme: &to_save })?;
    fs::write(&file_path, toml_str)?;
    Ok(file_path)
}

/// Safely removes a custom theme profile using lexical validation plus canonical path verification.
pub fn delete_custom_theme(id: &str) -> anyhow::Result<bool> {
    validate_theme_id(id)?;
    let dir = get_themes_dir();
    let file_path = dir.join(format!("{}.toml", id));
    if !file_path.exists() {
        return Ok(false);
    }
    let canonical_file = file_path.canonicalize()?;
    let canonical_dir = dir.canonicalize().unwrap_or(dir);
    if !canonical_file.starts_with(&canonical_dir) {
        anyhow::bail!("Path traversal attempt detected: target file is outside themes directory");
    }
    fs::remove_file(file_path)?;
    Ok(true)
}

/// Persists the active theme atomically and synchronizes terminal configs, GTK stylesheets,
/// BesOS desktop theme files, `/etc/skel` (when root), and the live Weston shell.
/// Desktop background (`background.toml`) remains completely independent of theme selection.
pub fn apply_theme(theme: &BesTheme) -> anyhow::Result<()> {
    let config_dir = get_config_dir();
    fs::create_dir_all(&config_dir)?;

    let mut active = theme.clone();
    active.terminal_opacity = 1.00;
    active.wallpaper = None;

    let toml_str = toml::to_string_pretty(&ThemeWrapperRef { theme: &active })?;
    write_file_atomic(&get_active_theme_path(), &toml_str)?;

    let term_toml = format_terminal_toml(
        "BesOS Terminal Configuration (Synchronized via Theme Manager)",
        &active,
    );
    write_file_atomic(&get_terminal_config_path(), &term_toml)?;

    // Keep legacy ~/.config/besos mirror synchronized so BesOS-native apps (e.g. bes-store,
    // bes-install) always read the exact active accent & theme written by dragon-appearance.
    // Skip mirroring when explicit config-dir overrides are set (e.g. unit tests or ISO staging).
    if std::env::var_os("DRAGON_CONFIG_DIR").is_none()
        && std::env::var_os("BESOS_CONFIG_DIR").is_none()
    {
        if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
            let legacy_dir = PathBuf::from(home).join(".config/besos");
            if legacy_dir != config_dir && fs::create_dir_all(&legacy_dir).is_ok() {
                let _ = write_file_atomic(&legacy_dir.join("active-theme.toml"), &toml_str);
                let _ = write_file_atomic(&legacy_dir.join("terminal.toml"), &term_toml);
            }
        }
    }

    sync_terminal_emulators(&active)?;
    sync_gtk_stylesheets(&active)?;
    sync_bes_theme(&active)?;

    if current_uid() == 0 {
        for skel_dir in [
            Path::new("/etc/skel/.config/dragon"),
            Path::new("/etc/skel/.config/besos"),
        ] {
            if fs::create_dir_all(skel_dir).is_ok() {
                let _ = write_file_atomic(&skel_dir.join("active-theme.toml"), &toml_str);
                let skel_term = format_terminal_toml(
                    "BesOS Terminal Default Appearance Configuration",
                    &active,
                );
                let _ = write_file_atomic(&skel_dir.join("terminal.toml"), &skel_term);
                let _ = write_file_atomic(&skel_dir.join("theme.toml"), &active.to_bes_theme_toml());
            }
        }
    }

    let taskbar_cfg = load_taskbar_config_from_disk();
    sync_live_weston_shell(&active, &taskbar_cfg);

    if is_besos_environment() {
        const SIGWINCH: i32 = 28;
        let _ = signal_processes_matching("weston-terminal", SIGWINCH);
    }

    Ok(())
}
