//! Dragon Desktop theme deployment and canonical template export routines.

use std::fs;
use std::path::Path;

use crate::system_status::generate_besos_gtk_css;
use crate::theme_model::generator::{generate_bes_background_ron, generate_bes_terminal_toml};
use crate::theme_model::theme::BesTheme;

/// Deploys all desktop theme and appearance manifests to the target desktop configuration directory.
pub fn deploy_bes_theme_defaults(target_bes_dir: &Path) -> std::io::Result<()> {
    let dark_theme = BesTheme::solid_dark();
    let light_theme = BesTheme::solid_light();

    // 1. Dark Theme
    let dark_dir = target_bes_dir.join("com.system76.CosmicTheme.Dark").join("v1");
    fs::create_dir_all(&dark_dir)?;
    fs::write(dark_dir.join("theme.toml"), dark_theme.to_bes_theme_toml())?;

    // 2. Light Theme
    let light_dir = target_bes_dir.join("com.system76.CosmicTheme.Light").join("v1");
    fs::create_dir_all(&light_dir)?;
    fs::write(light_dir.join("theme.toml"), light_theme.to_bes_theme_toml())?;

    // 3. Active Mode
    let mode_dir = target_bes_dir.join("com.system76.CosmicTheme.Mode").join("v1");
    fs::create_dir_all(&mode_dir)?;
    fs::write(mode_dir.join("active"), "Light\n")?;

    // 4. Background
    let bg_dir = target_bes_dir.join("com.system76.CosmicBackground").join("v1");
    fs::create_dir_all(&bg_dir)?;
    fs::write(bg_dir.join("all"), generate_bes_background_ron(None))?;

    // 5. Terminal Profile
    let term_dir = target_bes_dir.join("com.system76.CosmicTerm").join("v1");
    fs::create_dir_all(&term_dir)?;
    fs::write(term_dir.join("profile"), light_theme.to_bes_terminal_profile_ron())?;

    Ok(())
}

/// Exports canonical theme templates (dark.toml, light.toml, terminal.default.toml, background.ron).
pub fn export_bes_theme_templates(themes_dir: &Path, layout_dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(themes_dir)?;
    fs::create_dir_all(layout_dir)?;

    let dark_theme = BesTheme::solid_dark();
    let light_theme = BesTheme::solid_light();
    let glass_dark_theme = BesTheme::glass_dark();
    let glass_light_theme = BesTheme::glass_light();

    fs::write(themes_dir.join("dark.toml"), dark_theme.to_bes_theme_toml())?;
    fs::write(themes_dir.join("light.toml"), light_theme.to_bes_theme_toml())?;
    fs::write(themes_dir.join("glass-dark.toml"), glass_dark_theme.to_bes_theme_toml())?;
    fs::write(themes_dir.join("glass-light.toml"), glass_light_theme.to_bes_theme_toml())?;
    fs::write(themes_dir.join("gtk-light.css"), generate_besos_gtk_css(&light_theme))?;
    fs::write(themes_dir.join("gtk-dark.css"), generate_besos_gtk_css(&dark_theme))?;
    fs::write(themes_dir.join("gtk-glass-light.css"), generate_besos_gtk_css(&glass_light_theme))?;
    fs::write(themes_dir.join("gtk-glass-dark.css"), generate_besos_gtk_css(&glass_dark_theme))?;

    fs::write(layout_dir.join("terminal.default.toml"), generate_bes_terminal_toml())?;
    fs::write(layout_dir.join("background.ron"), generate_bes_background_ron(None))?;

    Ok(())
}
