use super::*;

#[test]
fn test_taskbar_floating_and_dock_dimensions() {
    let fl = BesTaskbarState::default_floating_bar();
    let d_fl = compute_panel_dimensions_full(&fl, 1280, 800, false, false, 2, 0, false);
    assert_eq!(d_fl, PanelDimensions { pw: 1280, ph: 66, px: 10, py: 0, dw: 1260, dh: 56 });
    let d_docked = compute_panel_dimensions_full(&fl, 1280, 800, false, false, 2, 0, true);
    assert_eq!(d_docked, PanelDimensions { pw: 1280, ph: 56, px: 0, py: 0, dw: 1280, dh: 56 });
    assert_eq!(get_desktop_reserved_margins(&fl), (0, 66, 0, 0));

    let mut fl_top = fl;
    fl_top.position = BES_POS_TOP;
    assert_eq!(
        compute_panel_dimensions_full(&fl_top, 1280, 800, false, false, 2, 0, false),
        PanelDimensions { pw: 1280, ph: 66, px: 10, py: 10, dw: 1260, dh: 56 }
    );

    let tb = BesTaskbarState::default_small_taskbar();
    let d = compute_panel_dimensions(&tb, 1280, 800, false, false);
    assert_eq!(d.pw, 1280);
    assert_eq!(d.ph, 48);
    assert_eq!(d.px, 0);

    // Workspace pills reserve space strictly between slot 0 (Start) and slot 1 (first pinned app).
    let ws_res = workspace_pills_reserve(&fl, 4);
    assert!(ws_res > 70.0);
    let (s0x, _, s0w, _) = get_panel_slot_rect(&fl, 1280, 800, false, false, 0);
    let (s1x, _, _, _) = get_panel_slot_rect(&fl, 1280, 800, false, false, 1);
    assert!((s1x - (s0x + s0w) - ws_res).abs() < 0.01);

    let mut dock = tb;
    dock.mode = BES_MODE_DOCK;
    assert_eq!(workspace_pills_reserve(&dock, 4), 0.0);
    dock.scale = 1.5;
    dock.size_px = 72;
    dock.icon_px = 60;
    let dd = compute_panel_dimensions(&dock, 1280, 800, false, false);
    assert_eq!(dd.pw, 1280);
    assert_eq!(dd.ph, 96); // 72 + 12*2
    assert!(dd.dw < 400);
    assert_eq!(hit_test_panel_slot(&tb, 1280, 800, false, false, 1255, 775), -1);
}

#[test]
fn test_panel_slot_hit_test_covers_launch_aronnax_terminal() {
    let tb = BesTaskbarState::default_small_taskbar();
    for idx in 0..3 {
        let (rx, ry, rw, rh) = get_panel_slot_rect(&tb, 1280, 800, false, false, idx);
        let hit = hit_test_panel_slot(
            &tb,
            1280,
            800,
            false,
            false,
            (rx + rw * 0.5) as i32,
            (ry + rh * 0.5) as i32,
        );
        assert_eq!(hit, idx as i32);
    }
    assert!(is_in_panel_network_tray(&tb, 1280, 800, false, false, 1050, 24));
    assert!(!is_in_panel_network_tray(&tb, 1280, 800, false, false, 100, 24));

    let mut dock = tb;
    dock.mode = BES_MODE_DOCK;
    assert!(is_in_dock_transparent_panel_network_tray(&dock, 1280, 1020, 30));
    assert!(!is_in_dock_transparent_panel_network_tray(&dock, 1280, 100, 30));
    assert!(!is_in_dock_transparent_panel_network_tray(&tb, 1280, 1020, 30));

    assert!(!is_in_panel_bluetooth_tray(&tb, 1280, 800, false, false, false, 965, 24));
    assert!(is_in_panel_bluetooth_tray(&tb, 1280, 800, false, false, true, 965, 24));
    assert!(!is_in_dock_transparent_panel_bluetooth_tray(&dock, 1280, false, 940, 30));
    assert!(is_in_dock_transparent_panel_bluetooth_tray(&dock, 1280, true, 940, 30));

    let rects = TrayHitRects {
        pill: Some((895.0, 4.0, 1260.0, 44.0)),
        bt: Some((900.0, 6.0, 930.0, 42.0)),
        vol: Some((935.0, 6.0, 990.0, 42.0)),
        net: Some((995.0, 6.0, 1070.0, 42.0)),
    };
    assert!(rects.hit_pill(1150, 24));
    assert!(rects.hit_any(1150, 24));
    assert!(rects.hit_bt(915, 24));
    assert!(!rects.hit_vol(915, 24));
    assert!(rects.hit_vol(960, 24));
    assert!(!rects.hit_net(960, 24));
    assert!(rects.hit_net(1030, 24));
    assert!(!rects.hit_bt(1030, 24));
}

#[test]
fn test_shell_configs_default_light_theme_and_dark_background() {
    let mut lt = None;
    let mut lb = None;
    let mut lk = None;
    let tmp = std::env::temp_dir().join(format!("bes_hook_cfg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let prev_home = std::env::var_os("HOME");
    std::env::set_var("HOME", &tmp);
    std::env::set_var("BESOS_CONFIG_DIR", &tmp);

    let (theme, bg, taskbar) = load_shell_configs(true, &mut lt, &mut lb, &mut lk).unwrap();
    assert_eq!(theme.id, "solid-light");
    assert!(!theme.is_glass);
    assert!(theme.window_bg.luma() > 140.0);
    assert_eq!(taskbar.mode, BES_MODE_FLOATING);
    assert_eq!(taskbar.size_px, 56);
    assert_eq!(taskbar.icon_px, 38);
    assert_eq!(taskbar.corner_radius, 14);
    assert_eq!(
        bg.wallpaper_path,
        "/usr/share/backgrounds/besos/besos-wallpaper-dark.svg"
    );
    assert!(bg.color.luma() < 120.0);

    std::fs::write(
        tmp.join("active-theme.toml"),
        "id = \"glass-dark\"\nsurface = \"glass\"\nglass = true\nwindow_color = \"#242B35\"\ntaskbar_color = \"#1E242D\"\n",
    )
    .unwrap();
    let (glass_theme, _, _) = load_shell_configs(true, &mut lt, &mut lb, &mut lk).unwrap();
    assert_eq!(glass_theme.id, "glass-dark");
    assert!(glass_theme.is_glass);
    assert!(glass_theme.window_bg.luma() < 120.0);

    assert_eq!(
        resolve_wallpaper_path("/usr/share/backgrounds/besos/besos-wallpaper-light.svg"),
        "/usr/share/backgrounds/besos/besos-wallpaper-light.svg"
    );
    assert_eq!(
        resolve_wallpaper_path("/usr/share/backgrounds/besos/besos-wallpaper-dark.png"),
        "/usr/share/backgrounds/besos/besos-wallpaper-dark.svg"
    );

    std::env::remove_var("BESOS_CONFIG_DIR");
    if let Some(h) = prev_home {
        std::env::set_var("HOME", h);
    } else {
        std::env::remove_var("HOME");
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
