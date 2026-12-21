//! ==============================================================================
//! Unit Tests for BesOS Desktop Theme Specification
//! ==============================================================================

use crate::theme_model::deploy::deploy_bes_theme_defaults;
use crate::theme_model::generator::{
    generate_bes_terminal_toml, generate_custom_default_background_svg,
};
use crate::theme_model::theme::BesTheme;

#[test]
fn test_bes_dark_theme_toml_contains_invariants() {
    let dark = BesTheme::built_in_presets().into_iter().find(|t| t.id == "solid-dark").unwrap();
    assert!(!dark.is_glass());
    let toml_str = dark.to_bes_theme_toml();
    assert!(toml_str.contains("style = \"flat\""));
    assert!(toml_str.contains("surface = \"solid\""));
    assert!(toml_str.contains("glass = false"));
    assert!(toml_str.contains("corner_radius = 12"));
    assert!(toml_str.contains("button_corner_radius = 8"));
    assert!(toml_str.contains("font_family = \"Bes Sans Serif\""));
    assert!(toml_str.contains("shape = \"squircle\""));
    assert!(toml_str.contains("dynamic_maximize_restore = true"));
}

#[test]
fn test_bes_light_theme_toml_contains_invariants() {
    let light = BesTheme::built_in_presets().into_iter().find(|t| t.id == "solid-light").unwrap();
    assert!(!light.is_glass());
    assert_eq!(light.menu_color, "#E8EAEF");
    let toml_str = light.to_bes_theme_toml();
    assert!(toml_str.contains("style = \"flat\""));
    assert!(toml_str.contains("surface = \"solid\""));
    assert!(toml_str.contains("glass = false"));
    assert!(toml_str.contains("corner_radius = 12"));
    assert!(toml_str.contains("button_corner_radius = 8"));
    assert!(toml_str.contains("font_family = \"Bes Sans Serif\""));
    assert!(toml_str.contains("shape = \"squircle\""));
    assert!(toml_str.contains("dynamic_maximize_restore = true"));
}

#[test]
fn test_four_canonical_solid_and_glass_themes_with_solid_light_default() {
    let presets = BesTheme::built_in_presets();
    let ids: Vec<&str> = presets.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["solid-light", "solid-dark", "glass-light", "glass-dark"]);
    assert_eq!(BesTheme::default().id, "solid-light");
    assert!(!BesTheme::default().is_glass());
    assert!(!BesTheme::default().is_dark());

    assert_eq!(BesTheme::for_mode(false, false).id, "solid-light");
    assert_eq!(BesTheme::for_mode(true, false).id, "solid-dark");
    assert_eq!(BesTheme::for_mode(false, true).id, "glass-light");
    assert_eq!(BesTheme::for_mode(true, true).id, "glass-dark");

    assert!(BesTheme::glass_light().is_glass());
    assert!(!BesTheme::glass_light().is_dark());
    assert!(BesTheme::glass_dark().is_glass());
    assert!(BesTheme::glass_dark().is_dark());
    assert!(BesTheme::glass_dark().to_bes_theme_toml().contains("surface = \"glass\""));
    assert!(BesTheme::glass_light().to_bes_theme_toml().contains("glass = true"));

    assert_eq!(BesTheme::resolve_preset("besos-light").unwrap().id, "solid-light");
    assert_eq!(BesTheme::resolve_preset("besos-dark").unwrap().id, "solid-dark");
    assert_eq!(BesTheme::resolve_preset("glass-light").unwrap().id, "glass-light");
    assert_eq!(BesTheme::resolve_preset("glass-dark").unwrap().id, "glass-dark");
}

#[test]
fn test_bes_terminal_default_toml_opacity() {
    let toml_str = generate_bes_terminal_toml();
    assert!(toml_str.contains("opacity = 1.00"));
    assert!(toml_str.contains("alpha = 100"));
    assert!(toml_str.contains("background = \"#424952\""));
    assert!(toml_str.contains("red = 66"));
}

#[test]
fn test_deploy_bes_theme_defaults_in_temp_dir() {
    let temp_dir = std::env::temp_dir().join(format!("test-bes-theme-{}", std::process::id()));
    deploy_bes_theme_defaults(&temp_dir).expect("deploy must succeed");

    assert!(temp_dir.join("com.system76.CosmicTheme.Dark/v1/theme.toml").exists());
    assert!(temp_dir.join("com.system76.CosmicTheme.Light/v1/theme.toml").exists());
    assert!(temp_dir.join("com.system76.CosmicTheme.Mode/v1/active").exists());
    assert!(temp_dir.join("com.system76.CosmicBackground/v1/all").exists());
    let bg_ron = std::fs::read_to_string(temp_dir.join("com.system76.CosmicBackground/v1/all")).unwrap();
    assert!(bg_ron.contains("besos-wallpaper-dark.svg"));
    assert!(temp_dir.join("com.system76.CosmicTerm/v1/profile").exists());
    assert_eq!(BesTheme::default().id, "solid-light");
    for p in BesTheme::built_in_presets() {
        assert!(p.wallpaper.is_none(), "Preset {} should leave wallpaper independent", p.id);
    }

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_generate_custom_default_background_svg_swaps_colors_without_collision() {
    let svg = generate_custom_default_background_svg("00A896", "#424952").unwrap();
    assert!(svg.contains("<rect width=\"3840\" height=\"2160\" fill=\"#00A896\""));
    assert!(svg.contains("<path stroke=\"#00A896\" stroke-width=\"4\""));
    assert!(svg.contains("<g fill=\"#424952\" stroke=\"#424952\""));
    assert!(generate_custom_default_background_svg("not-a-hex", "#FFFFFF").is_err());
}
