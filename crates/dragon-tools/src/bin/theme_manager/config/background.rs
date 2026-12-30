//! Independent desktop background persistence and custom default SVG generation.

use std::fs;
use std::path::Path;
use serde::Serialize;

use dragon_ui::color::ColorRgb;
use dragon_ui::system_status::{
    infer_background_color_for_path, infer_logo_color_for_path, load_taskbar_config_from_disk,
    normalize_wallpaper_path, sync_live_weston_shell, write_file_atomic, DesktopBackground,
};
use dragon_ui::theme_model::{
    generate_bes_background_ron, generate_custom_default_background_svg,
};
use dragon_common::sys::current_uid;

use super::storage::{
    get_background_config_path, get_config_dir, is_besos_environment, load_active_theme,
};

fn persist_desktop_background(bg: DesktopBackground) -> anyhow::Result<DesktopBackground> {
    let config_dir = get_config_dir();
    fs::create_dir_all(&config_dir)?;

    #[derive(Serialize)]
    struct BgWrapper<'a> {
        background: &'a DesktopBackground,
    }
    let toml_str = toml::to_string_pretty(&BgWrapper { background: &bg })?;
    write_file_atomic(&get_background_config_path(), &toml_str)?;

    if std::env::var_os("DRAGON_CONFIG_DIR").is_none()
        && std::env::var_os("BESOS_CONFIG_DIR").is_none()
    {
        if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
            let legacy_dir = std::path::PathBuf::from(home).join(".config/besos");
            if legacy_dir != config_dir && fs::create_dir_all(&legacy_dir).is_ok() {
                let _ = write_file_atomic(&legacy_dir.join("background.toml"), &toml_str);
            }
        }
    }

    let bg_ron = generate_bes_background_ron(Some(&bg.wallpaper));
    let _ = fs::write(config_dir.join("wallpaper.ron"), &bg_ron);

    if is_besos_environment() {
        let cosmic_bg = config_dir.join("com.system76.CosmicBackground").join("v1");
        if fs::create_dir_all(&cosmic_bg).is_ok() {
            let _ = fs::write(cosmic_bg.join("all"), &bg_ron);
        }
    }

    if current_uid() == 0 {
        for skel_dir in [
            Path::new("/etc/skel/.config/dragon"),
            Path::new("/etc/skel/.config/besos"),
        ] {
            if fs::create_dir_all(skel_dir).is_ok() {
                let _ = write_file_atomic(&skel_dir.join("background.toml"), &toml_str);
                let _ = fs::write(skel_dir.join("wallpaper.ron"), &bg_ron);
            }
        }
    }

    let active_theme = load_active_theme();
    let taskbar_cfg = load_taskbar_config_from_disk();
    sync_live_weston_shell(&active_theme, &taskbar_cfg);

    Ok(bg)
}

/// Normalizes a desktop background path for `libbesos-desktop-icons.so` (preserves native SVG
/// and raster paths verbatim while migrating legacy built-in `.png` paths to `.svg`).
pub fn ensure_weston_compatible_wallpaper(raw_path: &str) -> String {
    normalize_wallpaper_path(raw_path)
}

/// Persists the independent desktop background without touching active theme colors.
pub fn save_active_background(
    wallpaper_path: &str,
    color_override: Option<&str>,
) -> anyhow::Result<DesktopBackground> {
    let clean_wp = wallpaper_path.trim();
    if clean_wp.is_empty()
        || clean_wp.contains('\0')
        || clean_wp.contains('\n')
        || clean_wp.contains('\r')
    {
        anyhow::bail!("Invalid or unsafe desktop background wallpaper path");
    }

    let resolved_wp = ensure_weston_compatible_wallpaper(clean_wp);
    let bg = DesktopBackground {
        wallpaper: resolved_wp,
        color: color_override
            .unwrap_or_else(|| infer_background_color_for_path(clean_wp))
            .to_string(),
        logo_color: infer_logo_color_for_path(clean_wp).to_string(),
    };
    persist_desktop_background(bg)
}

/// Generates and applies a customized SVG version of the BesOS default background
/// with user-specified solid background color and Bearded Dragon logo color.
pub fn save_custom_default_background(
    bg_hex: &str,
    logo_hex: &str,
) -> anyhow::Result<DesktopBackground> {
    let bg_norm = ColorRgb::from_hex(bg_hex)
        .map_err(|e| anyhow::anyhow!("Invalid background hex '{}': {}", bg_hex, e))?
        .to_hex();
    let logo_norm = ColorRgb::from_hex(logo_hex)
        .map_err(|e| anyhow::anyhow!("Invalid logo hex '{}': {}", logo_hex, e))?
        .to_hex();

    let svg_data = generate_custom_default_background_svg(&bg_norm, &logo_norm)
        .map_err(|e| anyhow::anyhow!(e))?;

    let config_dir = get_config_dir();
    fs::create_dir_all(&config_dir)?;

    let svg_path = config_dir.join("custom-default-background.svg");
    write_file_atomic(&svg_path, &svg_data)?;

    // Purge any legacy rasterized PNG wallpaper caches from older versions
    if let Ok(rd) = fs::read_dir(&config_dir) {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().into_owned();
            if (name.starts_with("besos-custom-bg-") || name.starts_with("besos-user-bg-"))
                && name.ends_with(".png")
            {
                let _ = fs::remove_file(ent.path());
            }
        }
    }

    persist_desktop_background(DesktopBackground {
        wallpaper: svg_path.to_string_lossy().into_owned(),
        color: bg_norm,
        logo_color: logo_norm,
    })
}
