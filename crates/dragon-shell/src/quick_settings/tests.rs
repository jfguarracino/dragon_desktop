use super::render::render_quick_settings_surface;
use super::*;
use crate::config::{
    compute_panel_dimensions_full, BesTaskbarState, BesThemeState, BES_MODE_DOCK, BES_POS_LEFT,
    BES_POS_TOP,
};
use crate::status::{LiveStatus, NET_WIFI, PWR_CHARGING};
use crate::test_cairo::load_cairo_api;
use crate::wallpaper::WallpaperImageApi;
use dragon_common::cairo::CAIRO_FORMAT_ARGB32;

#[test]
fn test_quick_settings_origin_hit_testing_and_slider_mapping() {
    let fl = BesTaskbarState::default_floating_bar();
    let dim_fl = compute_panel_dimensions_full(&fl, 1280, 800, false, false, 0, 0, false);
    let (bx, by) = compute_quick_settings_origin(&fl, dim_fl, 1280, 800);
    assert!(bx + QS_W <= 1280 - 8 && bx >= 8);
    assert!(by + QS_H <= 800 - dim_fl.ph, "Bottom bar popover must float above panel");

    let mut top = fl;
    top.position = BES_POS_TOP;
    let dim_top = compute_panel_dimensions_full(&top, 1280, 800, false, false, 0, 0, false);
    let (_, ty) = compute_quick_settings_origin(&top, dim_top, 1280, 800);
    assert!(ty >= dim_top.py + dim_top.dh + 8);

    let mut left = fl;
    left.position = BES_POS_LEFT;
    let dim_left = compute_panel_dimensions_full(&left, 1280, 800, false, false, 0, 0, false);
    let (lx, _) = compute_quick_settings_origin(&left, dim_left, 1280, 800);
    assert!(lx >= dim_left.px + dim_left.dw + 8);

    let mut dock = fl;
    dock.mode = BES_MODE_DOCK;
    let dim_dock = compute_panel_dimensions_full(&dock, 1280, 800, false, false, 0, 0, false);
    let (dx, dy) = compute_quick_settings_origin(&dock, dim_dock, 1280, 800);
    assert_eq!((dx, dy), (1280 - QS_W - 18, 56));

    // Verify all 11 interactive hit regions.
    assert_eq!(hit_test_quick_settings(QS_GLASS_CHIP_X + 20, QS_HDR_Y + 12), QsHit::ToggleGlass);
    let expected_tiles = [
        QsHit::ToggleWifi,
        QsHit::ToggleBluetooth,
        QsHit::ToggleNightLight,
        QsHit::ToggleDarkMode,
    ];
    for (idx, exp) in expected_tiles.into_iter().enumerate() {
        let (x, y, w, h) = qs_tile_rect(idx);
        assert_eq!(hit_test_quick_settings(x + w / 2, y + h / 2), exp);
    }
    assert_eq!(hit_test_quick_settings(QS_MUTE_BTN_X + 10, QS_VOL_ROW_Y + 18), QsHit::VolMute);
    assert_eq!(hit_test_quick_settings(QS_SLIDER_X + 100, QS_VOL_ROW_Y + 18), QsHit::VolSlider);
    assert_eq!(
        hit_test_quick_settings(QS_SLIDER_X + 100, QS_BRIGHT_ROW_Y + 18),
        QsHit::BrightSlider
    );
    assert_eq!(
        hit_test_quick_settings(QS_SETTINGS_BTN_X + 16, QS_FOOTER_BTN_Y + 16),
        QsHit::OpenSettings
    );
    assert_eq!(
        hit_test_quick_settings(QS_LOCK_BTN_X + 16, QS_FOOTER_BTN_Y + 16),
        QsHit::LockScreen
    );
    assert_eq!(
        hit_test_quick_settings(QS_POWER_BTN_X + 16, QS_FOOTER_BTN_Y + 16),
        QsHit::PowerMenu
    );
    assert_eq!(hit_test_quick_settings(-5, 20), QsHit::None);

    // Slider percentage clamping boundaries.
    assert_eq!(slider_x_to_pct(QS_SLIDER_X - 40, 0, 100), 0);
    assert_eq!(slider_x_to_pct(QS_SLIDER_X + QS_SLIDER_W + 40, 0, 100), 100);
    assert_eq!(slider_x_to_pct(QS_SLIDER_X + QS_SLIDER_W / 2, 0, 100), 50);
    assert_eq!(slider_x_to_pct(QS_SLIDER_X - 40, 10, 100), 10);
    assert_eq!(slider_x_to_pct(QS_SLIDER_X + QS_SLIDER_W / 2, 10, 100), 55);
}

#[test]
fn test_quick_settings_cairo_renders_solid_and_frosted_glass_cards() {
    unsafe {
        let Some(api) = load_cairo_api() else {
            return;
        };
        let mut wp_api = WallpaperImageApi::empty();
        // Seed a synthetic wallpaper to exercise frosted glass backdrop compositing.
        let bg = (api.image_surface_create.unwrap())(CAIRO_FORMAT_ARGB32, 640, 400);
        let bg_cr = (api.create.unwrap())(bg);
        (api.set_source_rgba.unwrap())(bg_cr, 0.15, 0.45, 0.72, 1.0);
        (api.paint.unwrap())(bg_cr);
        (api.destroy.unwrap())(bg_cr);
        assert!(wp_api.refresh_blurred_backdrop(&api, bg, 1280, 800));

        let status = LiveStatus {
            net_kind: NET_WIFI,
            net_signal: 88,
            wifi_radio_on: true,
            pwr_state: PWR_CHARGING,
            bat_pct: 72,
            bt_on: true,
            bt_connected: true,
            vol_pct: 65,
            vol_muted: false,
        };

        let stride = QS_W * 4;
        let mut buf = vec![0u8; (stride * QS_H) as usize];
        let mut glass_dark = BesThemeState::dark_default();
        glass_dark.is_glass = true;

        render_quick_settings_surface(
            &api,
            &wp_api,
            buf.as_mut_ptr(),
            stride,
            &glass_dark,
            status,
            true,
            80,
            QsHit::ToggleWifi,
            (1280 - QS_W - 8, 800 - QS_H - 58),
        );

        let px = |b: &[u8], x: i32, y: i32| {
            let off = (y * stride + x * 4) as usize;
            (b[off + 2], b[off + 1], b[off], b[off + 3])
        };
        assert_eq!(px(&buf, 0, 0).3, 0, "16px rounded Quick Settings corner must remain transparent");
        assert!(px(&buf, QS_W / 2, QS_H / 2).3 > 230, "frosted Quick Settings body must be composited");

        // Active Wi-Fi toggle tile carries Mint-Teal accent chroma (#00A896).
        let (tx, ty, tw, _) = qs_tile_rect(0);
        let (tr, tg, tb, ta) = px(&buf, tx + tw - 12, ty + 12);
        assert!(
            ta > 220 && tg > tr + 80 && tb > tr + 60,
            "expected Mint-Teal active Wi-Fi tile, got rgba=({tr},{tg},{tb},{ta})"
        );

        // Also render Solid Light mode cleanly with zero errors.
        let light = BesThemeState::light_default();
        render_quick_settings_surface(
            &api,
            &wp_api,
            buf.as_mut_ptr(),
            stride,
            &light,
            status,
            false,
            100,
            QsHit::None,
            (1280 - QS_W - 8, 800 - QS_H - 58),
        );
        assert_eq!(px(&buf, QS_W - 1, 0).3, 0, "16px top-right corner must remain transparent");

        (api.surface_destroy.unwrap())(bg);
    }
}
