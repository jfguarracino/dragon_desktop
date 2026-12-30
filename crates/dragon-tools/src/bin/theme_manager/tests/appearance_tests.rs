//! Appearance window routing, image browser, icon color pixbuf, and Cancel/Apply/Save workflow tests.

use dragon_ui::system_status::load_active_background;
use dragon_ui::theme_model::{AccentColor, BesTheme};

use crate::cli::{resolve_gui_mode, GuiMode};
use crate::config::{apply_theme, load_active_theme, save_active_background};
use crate::ui_appearance::{
    format_image_meta, is_supported_image_path, list_directory_images,
    theme_for_appearance_toggles, theme_for_dark_toggle, AppearanceActionState, BrowserItemKind,
};
use super::BESOS_ENV_LOCK;

#[test]
fn test_gui_mode_resolution_by_flags_and_argv0() {
    assert_eq!(resolve_gui_mode(Some("/usr/local/bin/bes-appearance"), false, false), GuiMode::Appearance);
    assert_eq!(resolve_gui_mode(Some("/usr/local/bin/bes-display"), false, false), GuiMode::DisplaySettings);
    assert_eq!(resolve_gui_mode(Some("bes-display"), false, false), GuiMode::DisplaySettings);
    assert_eq!(resolve_gui_mode(Some("/usr/local/bin/bes-theme-manager"), false, false), GuiMode::Appearance);
    assert_eq!(resolve_gui_mode(Some("/usr/local/bin/bes-theme-manager"), false, true), GuiMode::DisplaySettings);
    assert_eq!(resolve_gui_mode(Some("/usr/local/bin/bes-display"), true, false), GuiMode::Appearance);
}

#[test]
fn test_appearance_light_dark_toggle_mapping() {
    let light = theme_for_dark_toggle(false);
    assert_eq!(light.id, "solid-light");
    assert!(!light.is_dark());
    assert!(!light.is_glass());
    assert_eq!(light.terminal_opacity, 1.00);

    let dark = theme_for_dark_toggle(true);
    assert_eq!(dark.id, "solid-dark");
    assert!(dark.is_dark());
    assert!(!dark.is_glass());
    assert_eq!(dark.terminal_opacity, 1.00);

    let sl = theme_for_appearance_toggles(false, false);
    let sd = theme_for_appearance_toggles(true, false);
    let gl = theme_for_appearance_toggles(false, true);
    let gd = theme_for_appearance_toggles(true, true);
    assert_eq!((sl.id.as_str(), sl.is_dark(), sl.is_glass()), ("solid-light", false, false));
    assert_eq!((sd.id.as_str(), sd.is_dark(), sd.is_glass()), ("solid-dark", true, false));
    assert_eq!((gl.id.as_str(), gl.is_dark(), gl.is_glass()), ("glass-light", false, true));
    assert_eq!((gd.id.as_str(), gd.is_dark(), gd.is_glass()), ("glass-dark", true, true));
}

#[test]
fn test_appearance_image_file_browser_filtering_and_sorting() {
    let tmp = std::env::temp_dir().join(format!("besos_img_browser_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("Vacation")).unwrap();
    std::fs::create_dir_all(tmp.join("album")).unwrap();
    std::fs::create_dir_all(tmp.join(".hidden_dir")).unwrap();
    std::fs::write(tmp.join("sunset.JPG"), b"jpg").unwrap();
    std::fs::write(tmp.join("abstract.png"), b"png").unwrap();
    std::fs::write(tmp.join("vector.svg"), b"<svg/>").unwrap();
    std::fs::write(tmp.join("photo.webp"), b"webp").unwrap();
    std::fs::write(tmp.join("notes.txt"), b"ignore").unwrap();
    std::fs::write(tmp.join(".secret.png"), b"ignore").unwrap();

    assert!(is_supported_image_path(&tmp.join("sunset.JPG")));
    assert!(is_supported_image_path(&tmp.join("photo.webp")));
    assert!(!is_supported_image_path(&tmp.join("notes.txt")));

    let all = list_directory_images(&tmp, "");
    let names: Vec<(&str, BrowserItemKind)> = all
        .iter()
        .map(|it| (it.name.as_str(), it.kind))
        .collect();
    assert_eq!(
        names,
        vec![
            ("album", BrowserItemKind::Directory),
            ("Vacation", BrowserItemKind::Directory),
            ("abstract.png", BrowserItemKind::Image),
            ("photo.webp", BrowserItemKind::Image),
            ("sunset.JPG", BrowserItemKind::Image),
            ("vector.svg", BrowserItemKind::Image),
        ]
    );

    let filtered = list_directory_images(&tmp, "sun");
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].name, "sunset.JPG");

    let (fname, detail) = format_image_meta(&tmp.join("abstract.png"), Some((1920, 1080)));
    assert_eq!(fname, "abstract.png");
    assert!(detail.contains("1920 × 1080 px"));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_gtk_pixbuf_recolored_svg_loader_and_aronnax_prefs_integration() {
    use dragon_ui::gtk_sys::{
        g_object_unref, gdk_pixbuf_get_height, gdk_pixbuf_get_pixels, gdk_pixbuf_get_rowstride,
        gdk_pixbuf_get_width, load_scaled_pixbuf_for_icon_color,
    };
    use dragon_common::icon_color::{
        load_aronnax_icon_color, save_aronnax_icon_color_to_path, AronnaxIconColor,
    };

    let _guard = BESOS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = std::env::temp_dir().join(format!("besos_tm_icon_color_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let prefs = tmp.join("preferences.toml");
    std::env::set_var("BESOS_ARONNAX_PREFS_PATH", &prefs);

    save_aronnax_icon_color_to_path(&prefs, AronnaxIconColor::Purple).unwrap();
    assert_eq!(load_aronnax_icon_color(), AronnaxIconColor::Purple);

    let pb = load_scaled_pixbuf_for_icon_color("icon-aronnax", 24, AronnaxIconColor::Purple);
    assert!(!pb.is_null(), "Expected scaled Purple Aronnax pixbuf");
    unsafe {
        assert_eq!(gdk_pixbuf_get_width(pb), 24);
        assert_eq!(gdk_pixbuf_get_height(pb), 24);
        let px = gdk_pixbuf_get_pixels(pb);
        let stride = gdk_pixbuf_get_rowstride(pb) as usize;
        let mut purple_px = 0usize;
        for y in 0..24usize {
            let row = px.add(y * stride);
            for x in 0..24usize {
                let r = *row.add(x * 4);
                let g = *row.add(x * 4 + 1);
                let b = *row.add(x * 4 + 2);
                let a = *row.add(x * 4 + 3);
                if a > 128 && r > g && b > g {
                    purple_px += 1;
                }
            }
        }
        assert!(purple_px > 20, "Expected purple pixels in 24px GdkPixbuf, got {purple_px}");
        g_object_unref(pb);
    }

    std::env::remove_var("BESOS_ARONNAX_PREFS_PATH");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_appearance_preview_cancel_apply_and_save_workflow() {
    let _guard = BESOS_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = std::env::temp_dir().join(format!(
        "besos_tm_cancel_apply_save_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let wp_a = tmp.join("besos-wallpaper-dark.svg");
    let wp_b = tmp.join("besos-wallpaper-light.svg");
    let wp_c = tmp.join("besos-peaceful-nature-wallpaper.jpg");
    std::fs::write(&wp_a, "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    std::fs::write(&wp_b, "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    std::fs::write(&wp_c, b"fake-jpeg-bytes").unwrap();

    std::env::set_var("BESOS_CONFIG_DIR", &tmp);

    let initial_theme = BesTheme::for_mode(false, false);
    apply_theme(&initial_theme).unwrap();
    let initial_bg = save_active_background(&wp_a.to_string_lossy(), Some("#424952")).unwrap();

    let mut state = AppearanceActionState::new(
        initial_theme,
        initial_bg.wallpaper,
        initial_bg.color,
        Some(wp_a.clone()),
    );
    assert!(!state.can_apply(), "Apply starts disabled when nothing changed");
    assert!(state.can_save(), "Save stays enabled for valid selection");

    // 1. Toggling Dark+Glass+ActiveBorder+Accent live-updates the running theme immediately
    //    while keeping saved baseline intact; selecting a new image only previews it.
    assert!(state.apply_live_theme_toggles(true, true, true, AccentColor::Purple).unwrap());
    assert_eq!(load_active_theme().id, "glass-dark");
    assert!(load_active_theme().active_window_border);
    assert_eq!(load_active_theme().accent_color(), AccentColor::Purple);
    assert_eq!(load_active_theme().taskbar_accent, AccentColor::Purple.hex_for_theme(true));
    assert!(state.has_uncommitted_theme_change());
    assert_eq!(state.saved.theme.id, "solid-light");
    assert!(!state.saved.theme.active_window_border);
    assert_eq!(state.saved.accent_color(), AccentColor::Teal);

    state.selected_image = Some(wp_b.clone());
    assert!(state.can_apply());
    assert!(state.can_save());
    assert_eq!(load_active_background().wallpaper, wp_a.to_string_lossy());

    // 2. Clicking Apply writes the previewed wallpaper live while preserving saved baseline for Cancel
    assert!(state.apply_pending().unwrap());
    assert_eq!(load_active_background().wallpaper, wp_b.to_string_lossy());
    assert_eq!(load_active_theme().id, "glass-dark");
    assert!(load_active_theme().active_window_border);
    assert_eq!(load_active_theme().accent_color(), AccentColor::Purple);
    assert!(!state.can_apply(), "Apply disables once pending changes are live");
    assert!(state.can_save(), "Save stays enabled to commit live changes");
    assert_eq!(state.saved.wallpaper, wp_a.to_string_lossy());
    assert_eq!(state.saved.theme.id, "solid-light");
    assert!(!state.saved.theme.active_window_border);

    // 3. Clicking Cancel reverts BOTH live-toggled theme/border/accent AND applied wallpaper back to saved baseline
    assert!(state.cancel_and_revert().unwrap());
    assert_eq!(load_active_background().wallpaper, wp_a.to_string_lossy());
    assert_eq!(load_active_theme().id, "solid-light");
    assert!(!load_active_theme().active_window_border);
    assert_eq!(load_active_theme().accent_color(), AccentColor::Teal);
    assert!(!state.has_uncommitted_theme_change());
    assert!(!state.pending_dark);
    assert!(!state.pending_glass);
    assert!(!state.pending_active_border);
    assert_eq!(state.pending_accent, AccentColor::Teal);

    // 4. Selecting a new background & theme and clicking Save directly applies and commits both
    state.selected_image = Some(wp_c.clone());
    state.pending_dark = true;
    state.pending_glass = false;
    assert!(state.save_and_commit().unwrap());
    assert_eq!(load_active_background().wallpaper, wp_c.to_string_lossy());
    assert_eq!(load_active_theme().id, "solid-dark");
    assert_eq!(state.saved.wallpaper, wp_c.to_string_lossy());
    assert_eq!(state.saved.theme.id, "solid-dark");

    // Cancel after Save is a clean no-op that preserves the saved settings
    assert!(!state.cancel_and_revert().unwrap());
    assert_eq!(load_active_background().wallpaper, wp_c.to_string_lossy());
    assert_eq!(load_active_theme().id, "solid-dark");

    // 5. Unreadable image disables both Apply and Save and refuses to overwrite active wallpaper
    state.selected_image = Some(tmp.join("corrupt.png"));
    state.selected_image_valid = false;
    assert!(!state.can_apply());
    assert!(!state.can_save());
    assert!(state.apply_pending().is_err());
    assert_eq!(load_active_background().wallpaper, wp_c.to_string_lossy());

    std::env::remove_var("BESOS_CONFIG_DIR");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_appearance_switch_css_and_defaults_use_dragon_tonal_palette() {
    let default_theme = BesTheme::default();
    assert!(!default_theme.is_dark(), "Dark Mode must default off");
    assert!(!default_theme.is_glass(), "Glass Mode must default off");
    assert!(!default_theme.active_window_border, "Active Window Border must default off");
    assert_eq!(default_theme.accent_color(), AccentColor::Teal);

    let light_css = crate::ui_appearance::build_appearance_css(false, false, AccentColor::Teal);
    assert!(light_css.contains(".appearance-switch-label"));
    assert!(light_css.contains("color: #0F172A;"));
    assert!(light_css.contains("background-color: #014D4E;"));

    let dark_css = crate::ui_appearance::build_appearance_css(true, false, AccentColor::Teal);
    assert!(dark_css.contains(".appearance-switch-label"));
    assert!(dark_css.contains("color: #F8FAFC;"));
    assert!(dark_css.contains("background-color: #00A896;"));
    assert!(dark_css.contains("color: #000000;"));

    let red_light = crate::ui_appearance::build_appearance_css(false, false, AccentColor::Red);
    assert!(red_light.contains("background-color: #B91C1C;"));
    assert!(red_light.contains("color: #FFFFFF;"));

    let red_dark = crate::ui_appearance::build_appearance_css(true, false, AccentColor::Red);
    assert!(red_dark.contains("background-color: #F87171;"));
    assert!(red_dark.contains("color: #000000;"));
}
