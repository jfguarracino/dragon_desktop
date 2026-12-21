//! Terminal emulator, GTK stylesheet, BesOS theme, and boot-time session synchronization.

use std::fs;
use std::path::Path;

use dragon_ui::system_status::{
    generate_besos_gtk_css, load_active_background, load_taskbar_config_from_disk,
    sync_weston_ini_file_for_session, write_file_atomic,
};
use dragon_ui::theme_model::{BesTheme, ComponentType};

use super::storage::{get_config_dir, is_besos_environment, load_active_theme};

fn format_alacritty_toml(terminal_color: &str) -> String {
    format!(
        "# BesOS Terminal Appearance Configuration (100% Solid Opaque)\n\
         [window]\n\
         opacity = 1.00\n\
         \n\
         [colors.primary]\n\
         background = \"{terminal_color}\"\n"
    )
}

/// Synchronizes terminal emulator palettes and environment variables while strictly
/// enforcing BesOS's 100% solid opaque terminal invariant.
pub fn sync_terminal_emulators(theme: &BesTheme) -> anyhow::Result<()> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let home_path = Path::new(&home);
    let term_rgb = theme.get_component_color(ComponentType::Terminal);

    let script_path = get_config_dir().join("terminal-colors.sh");
    let script_content = format!(
        "#!/bin/sh\n\
         # BesOS Terminal Appearance Environment Variables (100% Solid Opaque)\n\
         export BESOS_TERM_BACKGROUND=\"{}\"\n\
         export BESOS_TERM_RED={}\n\
         export BESOS_TERM_GREEN={}\n\
         export BESOS_TERM_BLUE={}\n\
         export BESOS_TERM_ALPHA=100\n\
         export BESOS_TERM_OPACITY=1.00\n",
        theme.terminal_color, term_rgb.r, term_rgb.g, term_rgb.b
    );
    let _ = fs::write(script_path, script_content);

    let alacritty_toml = format_alacritty_toml(&theme.terminal_color);
    if is_besos_environment() {
        let bes_term_dir = home_path.join(".config/besos");
        if fs::create_dir_all(&bes_term_dir).is_ok() {
            let _ = fs::write(
                bes_term_dir.join("terminal-profile.ron"),
                theme.to_bes_terminal_profile_ron(),
            );
        }

        let alacritty_dir = home_path.join(".config/alacritty");
        if fs::create_dir_all(&alacritty_dir).is_ok() {
            let _ = fs::write(alacritty_dir.join("alacritty.toml"), &alacritty_toml);
        }

        let foot_dir = home_path.join(".config/foot");
        if fs::create_dir_all(&foot_dir).is_ok() {
            let clean_hex = theme.terminal_color.trim_start_matches('#');
            let foot_ini = format!(
                "# BesOS Terminal Appearance Configuration (100% Solid Opaque)\n\
                 [colors]\n\
                 background={clean_hex}\n\
                 alpha=1.00\n"
            );
            let _ = fs::write(foot_dir.join("foot.ini"), foot_ini);
        }
    } else {
        let besos_term = get_config_dir().join("terminal");
        if fs::create_dir_all(&besos_term).is_ok() {
            let _ = fs::write(besos_term.join("alacritty.toml"), &alacritty_toml);
        }
    }

    Ok(())
}

/// Generates and installs dynamic GTK-3.0 and GTK-4.0 CSS stylesheets.
pub fn sync_gtk_stylesheets(theme: &BesTheme) -> anyhow::Result<()> {
    let css = generate_besos_gtk_css(theme);

    if is_besos_environment() {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        let home_path = Path::new(&home);
        for sub in &[".config/gtk-3.0", ".config/gtk-4.0"] {
            let dir = home_path.join(sub);
            if fs::create_dir_all(&dir).is_ok() {
                let _ = fs::write(dir.join("gtk.css"), &css);
            }
        }
        for sys_dir in &[
            "/etc/gtk-3.0",
            "/etc/gtk-4.0",
            "/etc/skel/.config/gtk-3.0",
            "/etc/skel/.config/gtk-4.0",
        ] {
            let dir = Path::new(sys_dir);
            if dir.exists() {
                let _ = fs::write(dir.join("gtk.css"), &css);
            }
        }
    } else {
        let besos_gtk = get_config_dir().join("gtk");
        if fs::create_dir_all(&besos_gtk).is_ok() {
            let _ = fs::write(besos_gtk.join("gtk-3.0.css"), &css);
            let _ = fs::write(besos_gtk.join("gtk-4.0.css"), &css);
        }
    }

    Ok(())
}

fn update_gtk_dark_setting(settings_path: &Path, sys_fallback: &str, dark_val: &str) {
    if let Some(parent) = settings_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut content = fs::read_to_string(settings_path)
        .or_else(|_| fs::read_to_string(sys_fallback))
        .unwrap_or_else(|_| "[Settings]\n".to_string());
    if !content.contains("[Settings]") {
        content = format!("[Settings]\n{content}");
    }
    if content.contains("gtk-application-prefer-dark-theme") {
        content = content
            .lines()
            .map(|line| {
                if line
                    .trim_start()
                    .starts_with("gtk-application-prefer-dark-theme")
                {
                    format!("gtk-application-prefer-dark-theme={dark_val}")
                } else {
                    line.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
    } else {
        if !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(&format!("gtk-application-prefer-dark-theme={dark_val}\n"));
    }
    let _ = write_file_atomic(settings_path, &content);
}

/// Synchronizes BesOS desktop theme mode, `theme.toml`, and GTK dark preference settings.
pub fn sync_bes_theme(theme: &BesTheme) -> anyhow::Result<()> {
    let is_dark = theme.is_dark();
    let mode_str = if is_dark { "Dark" } else { "Light" };

    if !is_besos_environment() {
        let mode_dir = get_config_dir().join("Mode");
        if fs::create_dir_all(&mode_dir).is_ok() {
            let _ = fs::write(mode_dir.join("active"), format!("{mode_str}\n"));
        }
        return Ok(());
    }

    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let home_path = Path::new(&home);

    let mode_dir = home_path.join(".config/besos/Mode");
    if fs::create_dir_all(&mode_dir).is_ok() {
        let _ = fs::write(mode_dir.join("active"), format!("{mode_str}\n"));
    }

    let target_dir = home_path.join(".config/besos");
    if fs::create_dir_all(&target_dir).is_ok() {
        let _ = fs::write(target_dir.join("theme.toml"), theme.to_bes_theme_toml());
    }

    let dark_val = if is_dark { "1" } else { "0" };
    for (sub, sys_fallback) in &[
        (".config/gtk-3.0", "/etc/gtk-3.0/settings.ini"),
        (".config/gtk-4.0", "/etc/gtk-4.0/settings.ini"),
    ] {
        update_gtk_dark_setting(&home_path.join(sub).join("settings.ini"), sys_fallback, dark_val);
    }
    for (sys_dir, sys_fallback) in &[
        ("/etc/gtk-3.0", "/etc/gtk-3.0/settings.ini"),
        ("/etc/gtk-4.0", "/etc/gtk-4.0/settings.ini"),
        ("/etc/skel/.config/gtk-3.0", "/etc/gtk-3.0/settings.ini"),
        ("/etc/skel/.config/gtk-4.0", "/etc/gtk-4.0/settings.ini"),
    ] {
        let dir = Path::new(sys_dir);
        if dir.exists() {
            update_gtk_dark_setting(&dir.join("settings.ini"), sys_fallback, dark_val);
        }
    }

    Ok(())
}

/// Reconciles runtime session files (`weston.ini`, GTK3/GTK4 CSS & `settings.ini`,
/// Xft DPI, and terminal themes) from persisted `$HOME/.config/besos/*.toml` on boot.
pub fn restore_session_settings() -> anyhow::Result<()> {
    let active_theme = load_active_theme();
    let taskbar_cfg = load_taskbar_config_from_disk();
    let bg = load_active_background();

    sync_terminal_emulators(&active_theme)?;
    sync_gtk_stylesheets(&active_theme)?;
    sync_bes_theme(&active_theme)?;

    let saved_disp = crate::display::load_display_config();
    let primary_scale = saved_disp
        .as_ref()
        .and_then(|cfg| {
            cfg.displays
                .iter()
                .find(|d| d.is_primary)
                .or_else(|| cfg.displays.first())
                .map(|d| d.scale)
        })
        .unwrap_or_else(dragon_common::display_ipc::load_ui_scale);
    let (_, gtk_xft_dpi, _) =
        dragon_common::display_ipc::resolve_ui_scale_components(primary_scale);

    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            let home_path = Path::new(&home);
            crate::display::update_gtk_xft_dpi(
                &home_path.join(".config/gtk-3.0/settings.ini"),
                gtk_xft_dpi,
            );
            crate::display::update_gtk_xft_dpi(
                &home_path.join(".config/gtk-4.0/settings.ini"),
                gtk_xft_dpi,
            );

            let user_weston = home_path.join(".config/weston.ini");
            let sys_weston = Path::new("/etc/xdg/weston/weston.ini");
            let _ = sync_weston_ini_file_for_session(
                &user_weston,
                sys_weston,
                &active_theme,
                &taskbar_cfg,
                &bg,
            );
            if let Some(ref disp_cfg) = saved_disp {
                if user_weston.exists() {
                    crate::display::sync_weston_ini_outputs(&user_weston, disp_cfg);
                }
            }
        }
    }

    Ok(())
}
