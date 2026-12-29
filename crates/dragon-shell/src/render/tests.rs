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

#[test]
fn test_floating_bar_auto_docks_and_renders_morphing_workspace_pills() {
    use crate::config::compute_panel_dimensions_full;
    use dragon_common::window_layout::{
        TaskbarWindowEntry, WorkspaceEventKind, WorkspaceStateSnapshot, WorkspaceWindowSnapshot,
    };

    unsafe {
        let Some(api) = load_cairo_api() else {
            return;
        };
        let mut wp_api = WallpaperImageApi::empty();
        let theme = BesThemeState::light_default();
        let taskbar = BesTaskbarState::default_floating_bar();
        let status = LiveStatus::default_offline();
        let ws = WorkspaceStateSnapshot {
            current_workspace: 0,
            num_workspaces: 4,
            event_seq: 1,
            event_kind: WorkspaceEventKind::Sync,
            from_workspace: 0,
            slide_dir: 0,
            output_width: 1280,
            output_height: 800,
            windows: vec![WorkspaceWindowSnapshot {
                dsurf_id: 101,
                workspace: 2,
                minimized: false,
                active: false,
                x: 40,
                y: 40,
                width: 600,
                height: 400,
                icon_stem: "icon-terminal".to_string(),
                app_id: "dragon-terminal".to_string(),
                title: "Terminal".to_string(),
            }],
        };

        // 1. Floating state (no maximized window): Medium 56px bar + 10px outer margin + 14px corners.
        let dim_fl = compute_panel_dimensions_full(&taskbar, 1280, 800, false, false, 0, 0, false);
        let stride_fl = dim_fl.pw * 4;
        let mut buf_fl = vec![0u8; (stride_fl * dim_fl.ph) as usize];
        let layout_fl = render_panel_buffer(
            &api, &mut wp_api, buf_fl.as_mut_ptr(), stride_fl, dim_fl, 1, 1280, 800,
            &theme, AronnaxIconColor::Default, &taskbar, false, status, -1, false, false,
            &[], &[], 0, &ws, None, false, false, 1.0,
        );
        let alpha_fl = |x: i32, y: i32| buf_fl[(y * stride_fl + x * 4 + 3) as usize];
        assert_eq!(alpha_fl(0, dim_fl.ph - 2), 0, "floating outer margin corner must remain transparent");
        assert!(alpha_fl(640, 28) > 220, "floating bar body must be painted");

        assert_eq!(layout_fl.ws_pills.len(), 4);
        let (id0, x0_a, y0_a, x1_a, y1_a) = layout_fl.ws_pills[0];
        let (id1, x0_b, _, x1_b, _) = layout_fl.ws_pills[1];
        assert_eq!(id0, 0);
        assert_eq!(id1, 1);
        assert!(
            (x1_a - x0_a) > (x1_b - x0_b) + 8.0,
            "active workspace capsule must be elongated compared to inactive dots"
        );
        assert_eq!(
            hit_test_workspace_pill(&layout_fl.ws_pills, ((x0_a + x1_a) * 0.5) as i32, ((y0_a + y1_a) * 0.5) as i32),
            Some(0)
        );
        assert_eq!(occupied_workspace_mask(&ws), 1u32 << 2);
        assert_eq!(step_workspace_index(0, 4, -1), 0);
        assert_eq!(step_workspace_index(0, 4, 1), 1);
        assert_eq!(step_workspace_index(3, 4, 1), 3);

        // 2. Auto-docked state (maximized window active): flush edge-to-edge, 0px outer margin.
        let windows = vec![
            TaskbarWindowEntry {
                dsurf_id: 201,
                title: "Dragon Terminal".to_string(),
                app_id: "dragon-terminal".to_string(),
                icon_stem: "icon-terminal".to_string(),
                minimized: false,
                active: true,
                maximized: true,
                workspace: 0,
            },
            TaskbarWindowEntry {
                dsurf_id: 202,
                title: "Aronnax".to_string(),
                app_id: "aronnax".to_string(),
                icon_stem: "icon-aronnax".to_string(),
                minimized: false,
                active: false,
                maximized: false,
                workspace: 0,
            },
        ];
        let dim_dk = compute_panel_dimensions_full(&taskbar, 1280, 800, false, false, 0, 2, true);
        assert_eq!(dim_dk, crate::config::PanelDimensions { pw: 1280, ph: 56, px: 0, py: 0, dw: 1280, dh: 56 });
        let stride_dk = dim_dk.pw * 4;
        let mut buf_dk = vec![0u8; (stride_dk * dim_dk.ph) as usize];
        let layout_dk = render_panel_buffer(
            &api, &mut wp_api, buf_dk.as_mut_ptr(), stride_dk, dim_dk, 1, 1280, 800,
            &theme, AronnaxIconColor::Default, &taskbar, true, status, -1, false, false,
            &[], &windows, 0, &ws, None, true, false, 1.0,
        );
        assert!(layout_dk.tray.pill.is_some(), "horizontal panel must expose unified status pill rect");
        let px_dk = |x: i32, y: i32| {
            let off = (y * stride_dk + x * 4) as usize;
            (buf_dk[off + 2], buf_dk[off + 1], buf_dk[off], buf_dk[off + 3])
        };
        assert!(px_dk(0, dim_dk.ph - 1).3 > 220, "auto-docked bar must reach flush screen corner");
        assert_eq!(layout_dk.windows.len(), 2);

        // Active window bottom center carries Pine-Teal accent bar (#014D4E).
        let (_, ax0, ay0, ax1, ay1) = layout_dk.windows[0];
        let (ar, ag, ab, _) = px_dk(((ax0 + ax1) * 0.5) as i32, (ay1 - 2.0) as i32);
        assert!(ag > ar + 40 && ab > ar + 40, "expected teal active underline, got rgb=({ar},{ag},{ab})");

        // Unfocused window top edge has NO rectangular outline stroke (matches bar background).
        let (_, ux0, uy0, ux1, _) = layout_dk.windows[1];
        let bg_sample = px_dk(640, 21);
        let un_top = px_dk(((ux0 + ux1) * 0.5) as i32, uy0.round() as i32);
        assert_eq!(un_top, bg_sample, "unfocused taskbar item must be borderless with no box stroke");
        let _ = ay0;
    }
}

#[test]
fn test_floating_start_menu_and_spotlight_cairo_rendering() {
    use crate::menu::{MenuFocusPane, CAT_START_Y, MENU_H, MENU_W, SEARCH_X, SEARCH_Y};
    use crate::spotlight::{SpotlightHit, SPOTLIGHT_H, SPOTLIGHT_LIST_Y, SPOTLIGHT_W};
    use dragon_common::menu_catalog::{MenuAppEntry, MenuCategory};

    unsafe {
        let Some(api) = load_cairo_api() else {
            return;
        };
        let mut wp_api = WallpaperImageApi::empty();
        let light = BesThemeState::light_default();
        let dark = BesThemeState::dark_default();
        let sample = vec![
            MenuAppEntry {
                app_id: "dragon-terminal".to_string(),
                title: "Dragon Terminal".to_string(),
                subtitle: "Wayland command prompt".to_string(),
                command: "/usr/local/bin/dragon-terminal".to_string(),
                args: vec![],
                icon_stem: "icon-terminal".to_string(),
                categories: vec![MenuCategory::Accessories],
                is_favourite: true,
                is_recent_file: false,
                live_only: false,
            },
            MenuAppEntry {
                app_id: "aronnax".to_string(),
                title: "Aronnax".to_string(),
                subtitle: "File Manager".to_string(),
                command: "/usr/local/bin/aronnax".to_string(),
                args: vec![],
                icon_stem: "icon-aronnax".to_string(),
                categories: vec![MenuCategory::Accessories],
                is_favourite: true,
                is_recent_file: false,
                live_only: false,
            },
        ];

        // 1. Modernized 16px-rounded Floating Start Menu (Light).
        let m_stride = MENU_W * 4;
        let mut m_buf = vec![0u8; (m_stride * MENU_H) as usize];
        render_rollout_menu_surface(
            &api,
            &mut wp_api,
            m_buf.as_mut_ptr(),
            m_stride,
            &light,
            AronnaxIconColor::Default,
            crate::config::BES_POS_BOTTOM,
            1.0,
            -1,
            MenuCategory::AllApplications,
            "",
            &sample,
            0,
            Some(0),
            MenuFocusPane::Apps,
            true,
            (8, 222),
        );
        let m_px = |x: i32, y: i32| {
            let off = (y * m_stride + x * 4) as usize;
            (m_buf[off + 2], m_buf[off + 1], m_buf[off], m_buf[off + 3])
        };
        assert_eq!(m_px(0, 0).3, 0, "16px rounded start menu top-left corner must be transparent");
        assert_eq!(m_px(MENU_W - 1, 0).3, 0, "16px rounded start menu top-right corner must be transparent");
        assert!(m_px(SEARCH_X + 60, SEARCH_Y + 18).3 > 230, "top pill search bar must be painted");
        // Active category pill (index 0) carries Pine-Teal accent chroma (#014D4E).
        let (cr, cg, cb, ca) = m_px(130, CAT_START_Y + 14);
        assert!(ca > 220 && cg > cr + 40 && cb > cr + 40, "expected Pine-Teal active category pill, got rgba=({cr},{cg},{cb},{ca})");

        // 2. Centered Dragon Spotlight card (Dark theme).
        let s_stride = SPOTLIGHT_W * 4;
        let mut s_buf = vec![0u8; (s_stride * SPOTLIGHT_H) as usize];
        render_spotlight_surface(
            &api,
            &mut wp_api,
            s_buf.as_mut_ptr(),
            s_stride,
            &dark,
            AronnaxIconColor::Default,
            "term",
            &sample,
            0,
            0,
            SpotlightHit::None,
            (360, 138),
        );
        let s_px = |x: i32, y: i32| {
            let off = (y * s_stride + x * 4) as usize;
            (s_buf[off + 2], s_buf[off + 1], s_buf[off], s_buf[off + 3])
        };
        assert_eq!(s_px(0, 0).3, 0, "16px rounded Spotlight corner must be transparent");
        assert!(s_px(SPOTLIGHT_W / 2, SPOTLIGHT_H / 2).3 > 230, "Spotlight card body must be painted");
        // First selected result row carries Mint-Teal highlight (#00A896) in Dark theme.
        let (sr, sg, sb, sa) = s_px(SPOTLIGHT_W - 80, SPOTLIGHT_LIST_Y + 20);
        assert!(sa > 220 && sg > sr + 80 && sb > sr + 60, "expected Mint-Teal Spotlight selection pill, got rgba=({sr},{sg},{sb},{sa})");
    }
}
