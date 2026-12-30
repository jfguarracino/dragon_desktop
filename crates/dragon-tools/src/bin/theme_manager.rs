//! # BesOS Appearance & Display Settings (`bes-appearance` / `bes-display` / `bes-theme-manager`)
//!
//! Powers two streamlined standalone BesOS configuration applications:
//! - **Appearance** (`bes-appearance` / `--appearance`): Light/Dark theme switch +
//!   image file browser & live background preview.
//! - **Display Settings** (`bes-display` / `--display-settings`): Multi-monitor
//!   arrangement, primary display, resolution, refresh rate, rotation, and UI scaling.
//!
//! Subdivided into logical submodules:
//! - [`config`]: Theme persistence, active theme loading/saving, and desktop sync.
//! - [`display`]: Multi-monitor topology, detection, and outputs.ron generation.
//! - [`cli`]: Command-line interface definitions and GUI mode routing.
//! - [`ui_appearance`]: Appearance window (Light/Dark switch, image browser, preview).
//! - [`ui_display`]: Multi-monitor preview cards, display arrangement, and rotation callbacks.
//! - [`ui_window`]: Display Settings window construction and GUI mode dispatch.

#[path = "theme_manager/config.rs"]
mod config;
#[path = "theme_manager/display.rs"]
mod display;
#[path = "theme_manager/cli.rs"]
mod cli;
#[path = "theme_manager/ui_appearance.rs"]
mod ui_appearance;
#[path = "theme_manager/ui_display.rs"]
mod ui_display;
#[path = "theme_manager/ui_window.rs"]
mod ui_window;

#[cfg(test)]
#[path = "theme_manager/tests.rs"]
mod tests;

use std::path::PathBuf;
use clap::Parser;

use dragon_ui::color::ColorRgb;
use dragon_ui::system_status::load_active_background;
use dragon_ui::theme_model::{
    deploy_bes_theme_defaults, export_bes_theme_templates, AccentColor, BesTheme, ComponentType,
};
use dragon_common::brightness::{
    apply_screen_brightness, get_current_brightness, step_screen_brightness,
};

pub(crate) use crate::cli::{resolve_gui_mode, Cli};
pub(crate) use crate::config::*;
pub(crate) use crate::display::*;
pub(crate) use crate::ui_window::*;

/// Main binary entrypoint for the BesOS Themes & Display Layout Manager.
fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    // 0. Boot-time session settings restore (reconciles weston.ini, GTK CSS/settings.ini, DPI)
    if cli.restore_session {
        restore_session_settings()?;
        return Ok(());
    }

    // 0b. Post-compositor display configuration restore (applies saved displays.toml live)
    if cli.restore_displays {
        if let Some(status) = restore_saved_displays()? {
            println!("✓ Restored display configuration: {}", status);
        }
        return Ok(());
    }

    // 1. List themes
    if cli.list {
        println!("Available BesOS Themes:");
        let active = load_active_theme();
        for t in load_all_themes() {
            let marker = if t.id == active.id { " (Active)" } else { "" };
            let kind = if t.is_preset { "Preset" } else { "Custom" };
            println!("  • {} [{}] - {}{}", t.name, t.id, kind, marker);
        }
        return Ok(());
    }

    // 2. Status
    if cli.status {
        let active = load_active_theme();
        println!("BesOS Theme Status:");
        println!("  Name:             {}", active.name);
        println!("  ID:               {}", active.id);
        println!("  Surface:          {}", if active.is_glass() { "Glass" } else { "Solid" });
        println!(
            "  Active Border:    {}",
            if active.active_window_border { "On (2px accent)" } else { "Off" }
        );
        println!("  Preset:           {}", active.is_preset);
        println!("  Windows Color:    {}", active.window_color);
        println!("  Taskbar Color:    {}", active.taskbar_color);
        println!("  Menu Color:       {}", active.menu_color);
        println!("  Terminal Color:   {} (Strictly 100% Opaque)", active.terminal_color);
        println!("  Terminal Opacity: {:.2}", active.terminal_opacity);
        println!(
            "  Accent Color:     {} ({})",
            active.accent_color().label(),
            active.taskbar_accent
        );
        let bg = load_active_background();
        println!(
            "  Background:       {} (BG: {}, Logo: {})",
            bg.wallpaper, bg.color, bg.logo_color
        );
        return Ok(());
    }

    // 3. Reset theme to factory default
    if cli.reset {
        let active = load_active_theme();
        let presets = BesTheme::built_in_presets();
        let reset_theme = if let Some(p) = presets.iter().find(|p| p.id == active.id) {
            p.clone()
        } else {
            BesTheme::default()
        };
        apply_theme(&reset_theme)?;
        println!("✓ Successfully reset theme '{}' to factory preset defaults.", reset_theme.name);
        return Ok(());
    }

    // Deploy all desktop theme defaults
    if let Some(opt_target) = cli.deploy_defaults {
        let target = opt_target
            .or(cli.target_dir)
            .unwrap_or_else(|| {
                if let Ok(dir) = std::env::var("BES_CONFIG_DIR") {
                    PathBuf::from(dir)
                } else if let Ok(home) = std::env::var("HOME") {
                    PathBuf::from(home).join(".config").join("besos")
                } else {
                    PathBuf::from("/tmp/bes-theme")
                }
            });
        deploy_bes_theme_defaults(&target)?;
        println!("  [✓] Deployed desktop theme defaults (Dark, Light, Active Mode, Background, Terminal) to: {}", target.display());
        return Ok(());
    }

    // Export canonical theme templates
    if let Some(export_dir) = cli.export_defaults {
        let themes_dir = export_dir.join("themes");
        let layout_dir = export_dir.join("layout");
        export_bes_theme_templates(&themes_dir, &layout_dir)?;
        println!("  [✓] Exported canonical theme templates to: {}", export_dir.display());
        return Ok(());
    }

    // 4. Delete custom theme
    if let Some(target_id) = cli.delete {
        let themes = load_all_themes();
        if let Some(t) = themes.iter().find(|t| t.id == target_id || t.name.to_lowercase() == target_id.to_lowercase()) {
            if t.is_preset {
                eprintln!("✗ Cannot delete built-in preset theme '{}'.", t.name);
                std::process::exit(1);
            }
            delete_custom_theme(&t.id)?;
            println!("✓ Successfully deleted custom theme '{}' ({}).", t.name, t.id);
            return Ok(());
        } else {
            eprintln!("✗ Theme '{}' not found. Run with --list to view available themes.", target_id);
            std::process::exit(1);
        }
    }

    // 5. Set theme (supports solid-light, solid-dark, glass-light, glass-dark, legacy aliases, and custom themes)
    if let Some(target) = cli.set {
        let themes = load_all_themes();
        let target_lower = target.trim().to_lowercase();
        let matched = BesTheme::resolve_preset(&target).or_else(|| {
            themes
                .into_iter()
                .find(|item| {
                    item.id.to_lowercase() == target_lower
                        || item.name.to_lowercase() == target_lower
                })
        });
        if let Some(mut t) = matched {
            if let Some(ref accent_name) = cli.accent {
                let Some(acc) = AccentColor::from_name(accent_name) else {
                    eprintln!("✗ Invalid accent color '{accent_name}'. Valid: teal, red, orange, yellow, green, blue, purple, pink, gray.");
                    std::process::exit(1);
                };
                t = t.with_accent_color(acc);
            }
            apply_theme(&t)?;
            println!(
                "✓ Successfully applied theme '{}' [{}] (Surface: {}, Accent: {}, Terminal opacity: 100%).",
                t.name,
                t.id,
                if t.is_glass() { "Glass" } else { "Solid" },
                t.accent_color().short_label()
            );
            return Ok(());
        } else {
            eprintln!("✗ Theme '{}' not found. Run with --list to view available themes.", target);
            std::process::exit(1);
        }
    }

    // 5a. Set system accent color independently while preserving Light/Dark, Glass, and Border
    if let Some(ref accent_name) = cli.accent {
        let Some(acc) = AccentColor::from_name(accent_name) else {
            eprintln!("✗ Invalid accent color '{accent_name}'. Valid: teal, red, orange, yellow, green, blue, purple, pink, gray.");
            std::process::exit(1);
        };
        let active = load_active_theme();
        let next = BesTheme::for_mode_with_accent(active.is_dark(), active.is_glass(), acc)
            .with_active_window_border(active.active_window_border);
        apply_theme(&next)?;
        println!(
            "✓ Set system accent color to {} ({}) for '{}'.",
            acc.label(),
            next.taskbar_accent,
            next.name
        );
        return Ok(());
    }

    // 5b. Toggle Glass surface style or Light/Dark mode while preserving user preferences
    if let Some(glass_enabled) = cli.glass {
        let active = load_active_theme();
        let next = BesTheme::for_mode_with_accent(
            active.is_dark(),
            glass_enabled,
            active.accent_color(),
        )
        .with_active_window_border(active.active_window_border);
        apply_theme(&next)?;
        println!(
            "✓ Switched theme to '{}' [{}] (Surface: {}).",
            next.name,
            next.id,
            if next.is_glass() { "Glass" } else { "Solid" }
        );
        return Ok(());
    }
    if cli.toggle_mode || cli.toggle_glass {
        let active = load_active_theme();
        let next_dark = if cli.toggle_mode { !active.is_dark() } else { active.is_dark() };
        let next_glass = if cli.toggle_glass { !active.is_glass() } else { active.is_glass() };
        let next = BesTheme::for_mode_with_accent(next_dark, next_glass, active.accent_color())
            .with_active_window_border(active.active_window_border);
        apply_theme(&next)?;
        println!(
            "✓ Switched theme to '{}' [{}] (Surface: {}).",
            next.name,
            next.id,
            if next.is_glass() { "Glass" } else { "Solid" }
        );
        return Ok(());
    }

    // 5c. Toggle opt-in 2px teal active-window focus border
    if let Some(border_enabled) = cli.active_border {
        let mut active = load_active_theme();
        active.active_window_border = border_enabled;
        apply_theme(&active)?;
        println!(
            "✓ Active-window focus border {} for '{}'.",
            if border_enabled { "enabled" } else { "disabled" },
            active.name
        );
        return Ok(());
    }

    // 6. Set desktop background independently of theme
    if cli.bg_color.is_some() || cli.logo_color.is_some() {
        let current_bg = load_active_background();
        let bg_hex = cli.bg_color.as_deref().unwrap_or(&current_bg.color);
        let logo_hex = cli.logo_color.as_deref().unwrap_or(&current_bg.logo_color);
        let bg = save_custom_default_background(bg_hex, logo_hex)?;
        println!(
            "✓ Customized default background (BG: {}, Logo: {}) -> '{}' without altering theme.",
            bg.color, bg.logo_color, bg.wallpaper
        );
        return Ok(());
    }

    if let Some(wp) = cli.wallpaper {
        let bg = save_active_background(&wp, None)?;
        println!("✓ Set desktop background to '{}' ({}) without altering theme.", bg.wallpaper, bg.color);
        return Ok(());
    }

    // 7. Update component color
    if let Some(comp_str) = cli.component {
        let Some(comp) = ComponentType::from_str(&comp_str) else {
            eprintln!("✗ Invalid component '{}'. Valid options: window, taskbar, menu, terminal, accent", comp_str);
            std::process::exit(1);
        };
        let Some(hex_code) = cli.hex else {
            eprintln!("✗ Must specify --hex <HEX_CODE> when updating a component color.");
            std::process::exit(1);
        };
        let color = ColorRgb::from_hex(&hex_code)
            .map_err(|e| anyhow::anyhow!("Invalid hex code: {}", e))?;

        let mut active = load_active_theme();
        active.set_component_color(comp, color.clone());
        apply_theme(&active)?;
        println!(
            "✓ Updated {} color to {} (RGB: {}, {}, {}).",
            comp.display_name(),
            color.to_hex(),
            color.r,
            color.g,
            color.b
        );
        return Ok(());
    }

    // 8. Save as new custom theme
    if let Some(name) = cli.save {
        let mut active = load_active_theme();
        active.name = name.clone();
        active.id = BesTheme::slugify(&name);
        active.is_preset = false;
        active.terminal_opacity = 1.00;

        let path = save_custom_theme(&active)?;
        println!("✓ Saved custom theme '{}' to {}", name, path.display());
        apply_theme(&active)?;
        return Ok(());
    }

    // 9. Display status check
    if cli.displays {
        let config = detect_system_displays();
        let connected_count = config.displays.iter().filter(|d| d.connected).count();
        let bright = get_current_brightness();
        println!("=== BesOS Display Layout ===");
        println!("Connected Displays: {}", connected_count);
        println!("Multi-Display Mode: {}", config.mode.display_name());
        println!("Primary Display:    {}", config.primary);
        println!(
            "Screen Brightness:  {}% ({})",
            bright.pct,
            bright.backend.display_label()
        );
        println!("\nDisplays:");
        for d in &config.displays {
            let prim = if d.is_primary { " [Primary]" } else { "" };
            let active_str = if d.enabled { "Active" } else { "Disabled" };
            println!("  • {} ({}) - {}{}", d.name, active_str, if d.connected { "Connected" } else { "Disconnected" }, prim);
            println!("    - Resolution:   {}x{}", d.resolution.0, d.resolution.1);
            println!("    - Refresh Rate: {} Hz", d.refresh_rate);
            println!("    - Rotation:     {}", d.rotation.display_name());
            println!("    - UI Scale:     {:.0}% ({:.2}x)", d.scale * 100.0, d.scale);
            println!("    - Position:     ({}, {})", d.position.0, d.position.1);
            let avail_modes: Vec<String> = d.available_resolutions.iter().take(6).map(|(w, h)| format!("{}x{}", w, h)).collect();
            println!("    - Available Modes: {}", avail_modes.join(", "));
        }
        return Ok(());
    }

    // 9b. Screen Brightness direct CLI controls
    if let Some(pct) = cli.brightness {
        let info = apply_screen_brightness(pct);
        println!(
            "✓ Screen brightness set to {}% ({}).",
            info.pct,
            info.backend.display_label()
        );
        return Ok(());
    }
    if let Some(delta) = cli.brightness_step {
        let info = step_screen_brightness(delta);
        println!(
            "✓ Screen brightness adjusted to {}% ({}).",
            info.pct,
            info.backend.display_label()
        );
        return Ok(());
    }

    // 10. Display configuration options
    if cli.display_mode.is_some()
        || cli.display.is_some()
        || cli.display_active.is_some()
        || cli.primary.is_some()
        || cli.resolution.is_some()
        || cli.rate.is_some()
        || cli.rotation.is_some()
        || cli.scale.is_some()
        || cli.apply_displays
    {
        let mut config = detect_system_displays();

        if let Some(ref mode_str) = cli.display_mode {
            config.mode = DisplayLayoutMode::from_str(mode_str);
            println!("Set display mode: {}", config.mode.display_name());
        }

        if let Some(ref prim) = cli.primary {
            if config.displays.iter().any(|d| d.name == *prim) {
                config.primary = prim.clone();
                for d in &mut config.displays {
                    d.is_primary = d.name == *prim;
                    if d.is_primary {
                        d.enabled = true;
                    }
                }
                println!("Set primary display: {}", prim);
            } else {
                eprintln!("Warning: Display '{}' not found in detected displays.", prim);
            }
        }

        let target_disp = cli.display.clone().unwrap_or_else(|| config.primary.clone());
        if let Some(d) = config.displays.iter_mut().find(|disp| disp.name == target_disp) {
            if let Some(active) = cli.display_active {
                d.enabled = active;
                println!("Display '{}' active: {}", d.name, active);
            }
            if let Some(ref res_str) = cli.resolution {
                let parts: Vec<&str> = res_str.split('x').collect();
                if parts.len() == 2 {
                    if let (Ok(w), Ok(h)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                        d.resolution = (w, h);
                        println!("Display '{}' resolution set to: {}x{}", d.name, w, h);
                    }
                }
            }
            if let Some(rate) = cli.rate {
                d.refresh_rate = rate;
                println!("Display '{}' refresh rate set to: {} Hz", d.name, rate);
            }
            if let Some(ref rot_str) = cli.rotation {
                d.rotation = DisplayRotation::from_str(rot_str);
                println!("Display '{}' rotation set to: {}", d.name, d.rotation.display_name());
            }
            if let Some(scale) = cli.scale {
                d.scale = scale;
                println!("Display '{}' UI scale set to: {:.2}x", d.name, scale);
            }
        }

        recalculate_positions(&mut config);

        if cli.apply_displays {
            apply_display_config(&config)?;
            println!("✓ Display configuration successfully applied and saved.");
        } else {
            save_display_config(&config)?;
            println!("✓ Display configuration updated in storage. Use --apply-displays to apply live.");
        }

        return Ok(());
    }

    // 11. CLI-only flag
    if cli.cli {
        return run_cli_interactive();
    }

    // 12. GUI Mode (Appearance vs Display Settings)
    let argv0 = std::env::args().next();
    let mode = resolve_gui_mode(argv0.as_deref(), cli.appearance, cli.display_settings);
    run_gui(mode)
}
