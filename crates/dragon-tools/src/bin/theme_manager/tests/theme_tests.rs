//! Theme model, color math, custom theme persistence, security validation, and background tests.

use dragon_ui::color::ColorRgb;
use dragon_ui::theme_model::{export_bes_theme_templates, BesTheme, ComponentType};

use crate::config::*;
use super::BESOS_ENV_LOCK;

#[test]
fn test_presets_exist_and_terminal_is_opaque() {
    let presets = BesTheme::built_in_presets();
    assert_eq!(presets.len(), 4);

    for p in presets {
        assert_eq!(p.terminal_opacity, 1.00, "Theme {} terminal must be 100% opaque", p.name);
        assert!(ColorRgb::from_hex(&p.terminal_color).is_ok());
        assert!(ColorRgb::from_hex(&p.window_color).is_ok());
        assert!(ColorRgb::from_hex(&p.taskbar_color).is_ok());
        assert!(ColorRgb::from_hex(&p.menu_color).is_ok());
        assert!(ColorRgb::from_hex(&p.taskbar_accent).is_ok());
        assert!(p.wallpaper.is_none(), "Theme {} must not couple a preset wallpaper", p.name);
    }
}

#[test]
fn test_applying_theme_preserves_independent_background() {
    let _guard = BESOS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let temp_dir = std::env::temp_dir().join(format!("besos_bg_indep_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::env::set_var("BESOS_CONFIG_DIR", &temp_dir);

    assert_eq!(load_active_theme().id, "solid-light");
    assert!(!load_active_theme().is_glass());
    let default_bg = dragon_ui::system_status::load_active_background();
    assert_eq!(
        default_bg.wallpaper,
        dragon_ui::system_status::DEFAULT_BESOS_BACKGROUND_SVG
    );
    assert_eq!(default_bg.color, "#424952");

    let dark = BesTheme::dark();
    apply_theme(&dark).expect("apply dark theme");
    let after_dark_bg = dragon_ui::system_status::load_active_background();
    assert_eq!(after_dark_bg.wallpaper, default_bg.wallpaper);

    let custom_wp = "/usr/share/backgrounds/besos/besos-wallpaper-light.svg";
    save_active_background(custom_wp, None).expect("save background");
    apply_theme(&BesTheme::default()).expect("apply light theme");
    let preserved = dragon_ui::system_status::load_active_background();
    assert_eq!(preserved.wallpaper, custom_wp);
    assert_eq!(preserved.color, "#A3AABE");

    apply_theme(&BesTheme::dark()).expect("apply dark theme again");
    let still_preserved = dragon_ui::system_status::load_active_background();
    assert_eq!(still_preserved.wallpaper, custom_wp);

    std::env::remove_var("BESOS_CONFIG_DIR");
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_custom_default_background_colors_generates_svg_only_and_persists() {
    let _guard = BESOS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let temp_dir = std::env::temp_dir().join(format!("besos_custom_bg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::env::set_var("BESOS_CONFIG_DIR", &temp_dir);

    let saved = save_custom_default_background("#1E293B", "#F59E0B")
        .expect("custom default background save must succeed");
    assert_eq!(saved.color, "#1E293B");
    assert_eq!(saved.logo_color, "#F59E0B");

    let svg_path = temp_dir.join("custom-default-background.svg");
    assert!(svg_path.exists(), "custom SVG wallpaper must be written");
    let svg_text = std::fs::read_to_string(&svg_path).unwrap();
    assert!(svg_text.contains("fill=\"#1E293B\""));
    assert!(svg_text.contains("fill=\"#F59E0B\""));
    assert!(
        saved.wallpaper.ends_with(".svg"),
        "expected native SVG wallpaper with zero PNG duplication, got {}",
        saved.wallpaper
    );
    assert!(std::path::Path::new(&saved.wallpaper).exists());

    let reloaded = dragon_ui::system_status::load_active_background();
    assert_eq!(reloaded.color, "#1E293B");
    assert_eq!(reloaded.logo_color, "#F59E0B");
    assert_eq!(reloaded.wallpaper, saved.wallpaper);

    std::env::remove_var("BESOS_CONFIG_DIR");
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_hex_and_rgb_conversions() {
    let rgb = ColorRgb::from_hex("#424952").unwrap();
    assert_eq!(rgb.r, 66);
    assert_eq!(rgb.g, 73);
    assert_eq!(rgb.b, 82);
    assert_eq!(rgb.to_hex(), "#424952");
    assert_eq!(rgb.rgb_css(), "rgb(66, 73, 82)");

    let rgb_raw = ColorRgb::from_hex("00A896").unwrap();
    assert_eq!(rgb_raw.r, 0);
    assert_eq!(rgb_raw.g, 168);
    assert_eq!(rgb_raw.b, 150);
    assert_eq!(rgb_raw.to_hex(), "#00A896");

    assert!(ColorRgb::from_hex("#ZZZZZZ").is_err());
    assert!(ColorRgb::from_hex("123").is_err());
}

#[test]
fn test_slugify() {
    assert_eq!(BesTheme::slugify("BesOS Dark"), "besos-dark");
    assert_eq!(BesTheme::slugify("Nordic Pine Mint 2026!"), "nordic-pine-mint-2026");
    assert_eq!(BesTheme::slugify("   Spaced   Out   "), "spaced-out");
}

#[test]
fn test_component_color_modification_and_terminal_invariant() {
    let mut theme = BesTheme::default();
    let new_col = ColorRgb::new(10, 20, 30);

    theme.set_component_color(ComponentType::Window, new_col);
    assert_eq!(theme.window_color, "#0A141E");

    theme.set_component_color(ComponentType::Terminal, ColorRgb::new(255, 0, 0));
    assert_eq!(theme.terminal_color, "#FF0000");
    assert_eq!(theme.terminal_opacity, 1.00, "Terminal opacity invariant must remain 100%");

    theme.set_component_color(ComponentType::Accent, ColorRgb::new(0, 168, 150));
    assert_eq!(theme.taskbar_accent, "#00A896");
    assert_eq!(theme.menu_accent, "#00A896");
    assert_eq!(theme.terminal_prompt, "#00A896");
}

#[test]
fn test_is_dark_detection() {
    let light = BesTheme::built_in_presets().into_iter().find(|t| t.id == "solid-light").unwrap();
    assert!(!light.is_dark(), "Solid Light should be recognized as a light theme");
    assert!(!light.is_glass());

    let dark = BesTheme::built_in_presets().into_iter().find(|t| t.id == "solid-dark").unwrap();
    assert!(dark.is_dark(), "Solid Dark should be recognized as a dark theme");
    assert!(!dark.is_glass());

    let glass_light = BesTheme::built_in_presets().into_iter().find(|t| t.id == "glass-light").unwrap();
    assert!(!glass_light.is_dark());
    assert!(glass_light.is_glass());

    let glass_dark = BesTheme::built_in_presets().into_iter().find(|t| t.id == "glass-dark").unwrap();
    assert!(glass_dark.is_dark());
    assert!(glass_dark.is_glass());
}

#[test]
fn test_custom_theme_save_and_delete() {
    let _guard = BESOS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let temp_dir = std::env::temp_dir().join(format!("besos_theme_test_{}", std::process::id()));
    std::env::set_var("BESOS_CONFIG_DIR", &temp_dir);

    let custom = BesTheme {
        name: "Test Delete Me".to_string(),
        id: "test-delete-me".to_string(),
        is_preset: false,
        ..Default::default()
    };

    let path = save_custom_theme(&custom).expect("Failed to save test custom theme");
    assert!(path.exists());

    let res = delete_custom_theme("test-delete-me").expect("Failed to delete test custom theme");
    assert!(res, "delete_custom_theme should return true when file exists");
    assert!(!path.exists(), "Theme file should no longer exist after deletion");

    let res_nonexistent = delete_custom_theme("non-existent-theme-id").expect("Failed on missing theme");
    assert!(!res_nonexistent, "delete_custom_theme should return false for nonexistent theme");

    let _ = std::fs::remove_dir_all(&temp_dir);
    std::env::remove_var("BESOS_CONFIG_DIR");
}

#[test]
fn test_security_validation_theme_id() {
    assert!(validate_theme_id("custom-theme").is_ok());
    assert!(validate_theme_id("my_theme_2026").is_ok());

    assert!(validate_theme_id("../../../etc/shadow").is_err());
    assert!(validate_theme_id("theme/with/slash").is_err());
    assert!(validate_theme_id("theme\\with\\backslash").is_err());
    assert!(validate_theme_id("").is_err());
    assert!(validate_theme_id("theme\0null").is_err());
    assert!(validate_theme_id("theme;rm -rf").is_err());
    assert!(delete_custom_theme("../../secret").is_err());
}

#[test]
fn test_theme_toml_serialization_roundtrip() {
    let theme = BesTheme::default();
    let toml_str = toml::to_string(&theme).expect("Serialization failed");
    let parsed: BesTheme = toml::from_str(&toml_str).expect("Deserialization failed");
    assert_eq!(theme.name, parsed.name);
    assert_eq!(theme.id, parsed.id);
    assert_eq!(theme.terminal_opacity, 1.00);
    assert_eq!(theme.taskbar_accent, parsed.taskbar_accent);
}

#[test]
fn test_export_bes_theme_templates_creates_all_files() {
    let temp_dir = std::env::temp_dir().join("besos_test_export_theme");
    let _ = std::fs::remove_dir_all(&temp_dir);
    let themes_dir = temp_dir.join("themes");
    let layout_dir = temp_dir.join("layout");
    export_bes_theme_templates(&themes_dir, &layout_dir).expect("export must succeed");
    assert!(themes_dir.join("dark.toml").exists());
    assert!(themes_dir.join("light.toml").exists());
    assert!(layout_dir.join("terminal.default.toml").exists());
    assert!(layout_dir.join("background.ron").exists());
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_standalone_svg_wallpaper_stays_svg_without_png_duplication() {
    let _guard = BESOS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = std::env::temp_dir().join(format!("besos_svg_wp_conv_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::env::set_var("BESOS_CONFIG_DIR", &tmp);

    let custom_svg = tmp.join("mountains.svg");
    std::fs::write(
        &custom_svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 90"><rect width="160" height="90" fill="#014D4E"/></svg>"##,
    )
    .unwrap();

    let saved = save_active_background(&custom_svg.to_string_lossy(), None)
        .expect("save standalone SVG wallpaper must succeed");
    assert_eq!(
        saved.wallpaper,
        custom_svg.to_string_lossy(),
        "expected native SVG wallpaper path without PNG duplication"
    );
    assert!(std::path::Path::new(&saved.wallpaper).is_file());
    assert!(
        !std::fs::read_dir(&tmp)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".png")),
        "must not emit duplicate .png wallpaper copies"
    );

    std::env::remove_var("BESOS_CONFIG_DIR");
    let _ = std::fs::remove_dir_all(&tmp);
}
