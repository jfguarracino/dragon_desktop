use super::desktop_tiles::{desktop_selection_accent, draw_desktop_item_tile};
use super::*;
use crate::config::{BesTaskbarState, BesThemeState};
use crate::desktop_items::{DesktopIconHint, DesktopItem, DesktopItemKind};
use crate::status::LiveStatus;
use crate::test_cairo::load_cairo_api;
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::{CairoMatrix, CAIRO_FORMAT_ARGB32, CAIRO_OPERATOR_SOURCE};
use dragon_common::icon_color::AronnaxIconColor;
use std::path::PathBuf;

#[test]
fn test_rollout_menu_palette_all_four_themes() {
    let mut light = BesThemeState::light_default();
    let sl = rollout_menu_palette(&light);
    assert!(!sl.is_dark);
    assert!(sl.bg.r > 0.99 && sl.bg.g > 0.99 && sl.bg.b > 0.99);
    assert!(sl.fg.r < 0.01 && sl.fg.g < 0.01 && sl.fg.b < 0.01);
    assert!(sl.bg_alpha > 0.98);
    assert!(sl.hover_fg.r > 0.99);

    light.is_glass = true;
    let gl = rollout_menu_palette(&light);
    assert!(!gl.is_dark);
    assert!(gl.bg.r > 0.99 && gl.fg.r < 0.01);
    assert!(gl.bg_alpha > 0.90 && gl.bg_alpha < 0.98);

    let mut dark = BesThemeState::dark_default();
    let sd = rollout_menu_palette(&dark);
    assert!(sd.is_dark);
    assert!(sd.bg.r < 0.01 && sd.bg.g < 0.01 && sd.bg.b < 0.01);
    assert!(sd.fg.r > 0.99 && sd.fg.g > 0.99 && sd.fg.b > 0.99);
    assert!(sd.bg_alpha > 0.98);
    assert!(sd.hover_fg.r < 0.01);

    dark.is_glass = true;
    let gd = rollout_menu_palette(&dark);
    assert!(gd.is_dark);
    assert!(gd.bg.r < 0.01 && gd.fg.r > 0.99);
    assert!(gd.bg_alpha > 0.88 && gd.bg_alpha < 0.96);
}

#[test]
fn test_desktop_selection_accent_adapts_contrast_to_wallpaper_luma() {
    let light_theme = BesThemeState::light_default();
    let dark_theme = BesThemeState::dark_default();

    let light_on_dark = desktop_selection_accent(light_theme.accent, 71.0);
    assert!(
        light_on_dark.luma() > 155.0,
        "expected luminous selection tint on dark bg, got luma={}",
        light_on_dark.luma()
    );
    let light_on_light = desktop_selection_accent(light_theme.accent, 172.0);
    assert!(
        light_on_light.luma() < 80.0,
        "expected deep pine-teal on light bg, got luma={}",
        light_on_light.luma()
    );
    let dark_on_dark = desktop_selection_accent(dark_theme.accent, 71.0);
    let dark_on_light = desktop_selection_accent(dark_theme.accent, 172.0);
    assert!(dark_on_dark.luma() > 155.0);
    assert!(dark_on_light.luma() < 80.0);
}

#[test]
fn test_selected_desktop_icon_draws_no_outer_rectangle() {
    unsafe {
        let Some(api) = load_cairo_api() else {
            return;
        };
        let surf = api.image_surface_create.unwrap()(CAIRO_FORMAT_ARGB32, 180, 180);
        let cr = api.create.unwrap()(surf);
        let mut wp_api = WallpaperImageApi::empty();
        let theme = BesThemeState::light_default();
        let item = DesktopItem {
            id: "path:/tmp/demo-note.txt".to_string(),
            display_name: "demo-note.txt".to_string(),
            label1: "demo-note.txt".to_string(),
            label2: None,
            icon_stem: String::new(),
            icon_primary: String::new(),
            icon_fallback: String::new(),
            icon_hint: DesktopIconHint::TextFile,
            x: 40.0,
            y: 30.0,
            w: 96.0,
            h: 100.0,
            kind: DesktopItemKind::File {
                path: PathBuf::from("/tmp/demo-note.txt"),
            },
        };

        draw_desktop_item_tile(
            &api,
            &mut wp_api,
            cr,
            &theme,
            71.0,
            AronnaxIconColor::Default,
            &item,
            true,
            false,
            false,
        );
        api.surface_flush.unwrap()(surf);

        let data = api.image_surface_get_data.unwrap()(surf);
        let stride = api.image_surface_get_stride.unwrap()(surf) as usize;
        let alpha_at = |px: usize, py: usize| -> u8 { *data.add(py * stride + px * 4 + 3) };

        for (px, py) in [
            (38usize, 30usize),
            (138usize, 30usize),
            (38usize, 130usize),
            (138usize, 130usize),
            (40usize, 128usize),
            (136usize, 128usize),
        ] {
            assert_eq!(
                alpha_at(px, py),
                0,
                "unexpected outer rectangle pixel at ({px}, {py})"
            );
        }

        assert!(
            alpha_at(55, 68) > 0,
            "expected soft circular spotlight glow behind selected icon"
        );
        assert!(
            alpha_at(88, 117) > 0,
            "expected sleek rounded accent underline below selected label"
        );

        api.destroy.unwrap()(cr);
        api.surface_destroy.unwrap()(surf);
    }
}

#[test]
fn test_blit_clean_bg_overwrites_solid_gray_under_scale_and_clip() {
    unsafe {
        let Some(api) = load_cairo_api() else {
            return;
        };
        let clean = api.image_surface_create.unwrap()(CAIRO_FORMAT_ARGB32, 160, 120);
        let cr_clean = api.create.unwrap()(clean);
        api.set_operator.unwrap()(cr_clean, CAIRO_OPERATOR_SOURCE);
        api.set_source_rgba.unwrap()(cr_clean, 0.0, 168.0 / 255.0, 150.0 / 255.0, 1.0);
        api.paint.unwrap()(cr_clean);
        api.surface_flush.unwrap()(clean);
        api.destroy.unwrap()(cr_clean);

        let target = api.image_surface_create.unwrap()(CAIRO_FORMAT_ARGB32, 160, 120);
        let cr = api.create.unwrap()(target);
        api.set_operator.unwrap()(cr, CAIRO_OPERATOR_SOURCE);
        api.set_source_rgba.unwrap()(cr, 66.0 / 255.0, 73.0 / 255.0, 82.0 / 255.0, 1.0);
        api.paint.unwrap()(cr);
        api.scale.unwrap()(cr, 2.0, 2.0);
        api.rectangle.unwrap()(cr, 0.0, 0.0, 10.0, 10.0);
        api.clip.unwrap()(cr);

        assert!(blit_clean_bg_to_context(&api, cr, clean));
        api.surface_flush.unwrap()(target);

        let mut m = CairoMatrix::default();
        api.get_matrix.unwrap()(cr, &mut m);
        assert!((m.xx - 2.0).abs() < 1e-6);

        let data = api.image_surface_get_data.unwrap()(target);
        let stride = api.image_surface_get_stride.unwrap()(target) as usize;
        for (px, py) in [(4usize, 4usize), (80, 60), (155, 115)] {
            let b = *data.add(py * stride + px * 4);
            let g = *data.add(py * stride + px * 4 + 1);
            let r = *data.add(py * stride + px * 4 + 2);
            assert!(
                g > 155 && b > 140 && r < 10,
                "expected wallpaper teal at ({px}, {py}), got rgb=({r},{g},{b})"
            );
        }

        api.destroy.unwrap()(cr);
        api.surface_destroy.unwrap()(target);
        api.surface_destroy.unwrap()(clean);
    }
}

#[test]
fn test_draw_desktop_overlays_scales_icons_at_hidpi_2x() {
    unsafe {
        let Some(api) = load_cairo_api() else {
            return;
        };
        // Logical 200x200 surface at 2x scale = 400x400 physical buffer
        let surf = api.image_surface_create.unwrap()(CAIRO_FORMAT_ARGB32, 400, 400);
        let cr = api.create.unwrap()(surf);
        let mut wp_api = WallpaperImageApi::empty();
        let theme = BesThemeState::light_default();
        let taskbar = BesTaskbarState::default_small_taskbar();
        let status = LiveStatus::default_offline();
        let item = DesktopItem {
            id: "path:/tmp/hidpi.txt".to_string(),
            display_name: "hidpi.txt".to_string(),
            label1: "hidpi.txt".to_string(),
            label2: None,
            icon_stem: String::new(),
            icon_primary: String::new(),
            icon_fallback: String::new(),
            icon_hint: DesktopIconHint::TextFile,
            x: 100.0,
            y: 80.0,
            w: 96.0,
            h: 100.0,
            kind: DesktopItemKind::File {
                path: PathBuf::from("/tmp/hidpi.txt"),
            },
        };

        let _ = draw_desktop_overlays(
            &api,
            &mut wp_api,
            cr,
            200,
            200,
            2,
            &theme,
            71.0,
            AronnaxIconColor::Default,
            &taskbar,
            status,
            &[item],
            Some("path:/tmp/hidpi.txt"),
            None,
            None,
            None,
        );
        api.surface_flush.unwrap()(surf);

        let data = api.image_surface_get_data.unwrap()(surf);
        let stride = api.image_surface_get_stride.unwrap()(surf) as usize;
        let alpha_at = |px: usize, py: usize| -> u8 { *data.add(py * stride + px * 4 + 3) };

        assert!(
            alpha_at(296, 236) > 0,
            "expected 2x-scaled icon pixels near physical (296, 236)"
        );
        assert_eq!(
            alpha_at(148, 118),
            0,
            "icon must not be rendered at unscaled 1x coordinates on a 2x buffer"
        );

        api.destroy.unwrap()(cr);
        api.surface_destroy.unwrap()(surf);
    }
}
