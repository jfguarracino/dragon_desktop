use super::*;

#[test]
fn test_work_area_and_anchor_zones_respect_panel_reserve() {
    let work = compute_work_area(0, 0, 1280, 800, PanelReserve::default_bottom_taskbar());
    assert_eq!(work, WmRect { x: 0, y: 0, width: 1280, height: 752 });

    let tl = compute_anchor_rect(AnchorZone::TopLeft, work, 0);
    let tr = compute_anchor_rect(AnchorZone::TopRight, work, 0);
    let bl = compute_anchor_rect(AnchorZone::BottomLeft, work, 0);
    let br = compute_anchor_rect(AnchorZone::BottomRight, work, 0);
    assert_eq!(tl, WmRect { x: 0, y: 0, width: 640, height: 376 });
    assert_eq!(tr, WmRect { x: 640, y: 0, width: 640, height: 376 });
    assert_eq!(bl, WmRect { x: 0, y: 376, width: 640, height: 376 });
    assert_eq!(br, WmRect { x: 640, y: 376, width: 640, height: 376 });
    assert_eq!(compute_anchor_rect(AnchorZone::Left, work, 0).height, 752);
    assert_eq!(compute_anchor_rect(AnchorZone::Maximize, work, 0), work);
}

#[test]
fn test_drag_snap_detection_hits_all_four_sides_and_corners() {
    let work = compute_work_area(0, 0, 1280, 800, PanelReserve::default_bottom_taskbar());
    assert_eq!(detect_drag_snap_zone(10.0, 10.0, 0, 0, 1280, 800, work), Some(AnchorZone::TopLeft));
    assert_eq!(detect_drag_snap_zone(1270.0, 10.0, 0, 0, 1280, 800, work), Some(AnchorZone::TopRight));
    assert_eq!(detect_drag_snap_zone(10.0, 748.0, 0, 0, 1280, 800, work), Some(AnchorZone::BottomLeft));
    assert_eq!(detect_drag_snap_zone(1275.0, 780.0, 0, 0, 1280, 800, work), Some(AnchorZone::BottomRight));
    assert_eq!(detect_drag_snap_zone(6.0, 380.0, 0, 0, 1280, 800, work), Some(AnchorZone::Left));
    assert_eq!(detect_drag_snap_zone(1272.0, 380.0, 0, 0, 1280, 800, work), Some(AnchorZone::Right));
    assert_eq!(detect_drag_snap_zone(640.0, 6.0, 0, 0, 1280, 800, work), Some(AnchorZone::Maximize));
    assert_eq!(detect_drag_snap_zone(640.0, 745.0, 0, 0, 1280, 800, work), Some(AnchorZone::Bottom));
    assert_eq!(detect_drag_snap_zone(640.0, 380.0, 0, 0, 1280, 800, work), None);
}

#[test]
fn test_tile_rects_non_overlapping_for_1_to_6_windows() {
    let work = compute_work_area(0, 0, 1280, 800, PanelReserve::default_bottom_taskbar());
    for count in 1..=6 {
        let rects = compute_tile_rects(count, work, 6);
        assert_eq!(rects.len(), count);
        for (i, a) in rects.iter().enumerate() {
            assert!(a.x >= work.x && a.y >= work.y);
            assert!(a.x + a.width <= work.x + work.width);
            assert!(a.y + a.height <= work.y + work.height);
            for b in &rects[i + 1..] {
                let overlap_x = a.x < b.x + b.width && a.x + a.width > b.x;
                let overlap_y = a.y < b.y + b.height && a.y + a.height > b.y;
                assert!(
                    !(overlap_x && overlap_y),
                    "Overlapping tiles for count={count}: {a:?} vs {b:?}"
                );
            }
        }
    }
}

#[test]
fn test_step_anchor_zone_and_ipc_command_parsing() {
    let s1 = step_anchor_zone(None, StepDir::Left);
    assert_eq!(s1, Some(AnchorZone::Left));
    let s2 = step_anchor_zone(s1, StepDir::Up);
    assert_eq!(s2, Some(AnchorZone::TopLeft));
    let s3 = step_anchor_zone(s2, StepDir::Right);
    assert_eq!(s3, Some(AnchorZone::TopRight));
    let s4 = step_anchor_zone(Some(AnchorZone::Maximize), StepDir::Down);
    assert_eq!(s4, None);

    assert_eq!(parse_wm_command("anchor top-left"), Some(WmCommand::Anchor(AnchorZone::TopLeft)));
    assert_eq!(parse_wm_command("tile-all"), Some(WmCommand::TileAll));
    assert_eq!(parse_wm_command("auto on"), Some(WmCommand::AutoTileOn));
    assert_eq!(parse_wm_command("float"), Some(WmCommand::Float));
    assert_eq!(parse_wm_command("gap 12"), Some(WmCommand::SetGap(12)));
    assert_eq!(parse_wm_command("gap 99"), Some(WmCommand::SetGap(32)));
    assert_eq!(parse_wm_command("colortemp 4500"), Some(WmCommand::SetColorTemp(4500)));
    assert_eq!(parse_wm_command("colortemp 2500K"), Some(WmCommand::SetColorTemp(2500)));
    assert_eq!(parse_wm_command("redshift off"), Some(WmCommand::SetColorTemp(6500)));
    assert_eq!(parse_wm_command("colortemp 500"), Some(WmCommand::SetColorTemp(1900)));
    assert_eq!(parse_wm_command("brightness 60"), Some(WmCommand::SetBrightness(60)));
    assert_eq!(parse_wm_command("brightness 5%"), Some(WmCommand::SetBrightness(10)));
    assert_eq!(parse_wm_command("brightness reset"), Some(WmCommand::SetBrightness(100)));
    assert_eq!(parse_wm_command("brightness +5"), Some(WmCommand::StepBrightness(5)));
    assert_eq!(parse_wm_command("brightness -10%"), Some(WmCommand::StepBrightness(-10)));
    assert_eq!(parse_wm_command("brightness-step -5"), Some(WmCommand::StepBrightness(-5)));
    assert_eq!(parse_wm_command("minimize 42"), Some(WmCommand::MinimizeWindow(42)));
    assert_eq!(parse_wm_command("restore-window 42"), Some(WmCommand::RestoreWindow(42)));
    assert_eq!(parse_wm_command("unminimize 99"), Some(WmCommand::RestoreWindow(99)));
    assert_eq!(parse_wm_command("focus-window 17"), Some(WmCommand::FocusWindow(17)));
    assert_eq!(parse_wm_command("toggle-window 77"), Some(WmCommand::ToggleWindow(77)));
    assert_eq!(parse_wm_command("workspace 2"), Some(WmCommand::SwitchWorkspace(2)));
    assert_eq!(parse_wm_command("workspace-focus 1 404"), Some(WmCommand::FocusWorkspaceWindow(1, 404)));
    assert_eq!(parse_wm_command("move-window-workspace 404 2"), Some(WmCommand::MoveWindowWorkspace(404, 2)));
    assert_eq!(parse_wm_command("workspace-move 88 3"), Some(WmCommand::MoveWindowWorkspace(88, 3)));
    assert_eq!(parse_wm_command("workspace-overview"), Some(WmCommand::ToggleWorkspaceOverview));
    assert_eq!(parse_wm_command("switcher-step 1"), Some(WmCommand::SwitcherStep(1)));
    assert_eq!(parse_wm_command("switcher-step -1"), Some(WmCommand::SwitcherStep(-1)));
    assert_eq!(parse_wm_command("switcher-select 5001"), Some(WmCommand::SwitcherSelect(5001)));
    assert_eq!(parse_wm_command("switcher-cancel"), Some(WmCommand::SwitcherCancel));
    assert_eq!(parse_wm_command("display-refresh"), Some(WmCommand::RefreshDisplays));
    assert_eq!(parse_wm_command("display-apply"), Some(WmCommand::ApplyDisplays));
    assert_eq!(parse_wm_command("reload"), Some(WmCommand::Reload));

    let sw_snap = WindowSwitcherSnapshot {
        active: true,
        seq: 12,
        workspace: 0,
        selected_index: 1,
        windows: vec![
            WindowSwitcherEntry {
                dsurf_id: 901,
                minimized: false,
                icon_stem: "icon-aronnax".to_string(),
                app_id: "aronnax".to_string(),
                title: "Aronnax - Home".to_string(),
            },
            WindowSwitcherEntry {
                dsurf_id: 902,
                minimized: true,
                icon_stem: "icon-editor".to_string(),
                app_id: "bes-editor".to_string(),
                title: "notes.txt".to_string(),
            },
        ],
    };
    let sw_raw = serialize_switcher_state(&sw_snap);
    assert_eq!(parse_switcher_state(&sw_raw), Some(sw_snap));

    let ws_snap = WorkspaceStateSnapshot {
        current_workspace: 1,
        num_workspaces: 4,
        event_seq: 9,
        event_kind: WorkspaceEventKind::Switch,
        from_workspace: 0,
        slide_dir: 1,
        output_width: 1366,
        output_height: 768,
        windows: vec![
            WorkspaceWindowSnapshot {
                dsurf_id: 5001,
                workspace: 0,
                minimized: false,
                active: false,
                x: 80,
                y: 44,
                width: 640,
                height: 480,
                icon_stem: "icon-aronnax".to_string(),
                app_id: "aronnax".to_string(),
                title: "Aronnax - Home".to_string(),
            },
            WorkspaceWindowSnapshot {
                dsurf_id: 5002,
                workspace: 1,
                minimized: true,
                active: false,
                x: 120,
                y: 60,
                width: 720,
                height: 500,
                icon_stem: "icon-terminal".to_string(),
                app_id: "weston-terminal".to_string(),
                title: "BesOS Terminal".to_string(),
            },
        ],
    };
    let ws_raw = serialize_workspace_state(&ws_snap);
    assert_eq!(parse_workspace_state(&ws_raw), Some(ws_snap));

    assert_eq!(resolve_window_icon_stem("aronnax", "Aronnax - Home"), "icon-aronnax");
    assert_eq!(resolve_window_icon_stem("bes-camera", "Camera"), "icon-camera");
    assert_eq!(resolve_window_icon_stem("bes-editor", "readme.md"), "icon-editor");
    assert_eq!(resolve_window_icon_stem("", "notes.txt — Text Editor"), "icon-editor");
    assert_eq!(resolve_window_icon_stem("bes-system-monitor", "System Monitor"), "icon-system-monitor");
    assert_eq!(resolve_window_icon_stem("weston-terminal", "BesOS Terminal"), "icon-terminal");
    assert_eq!(resolve_window_icon_stem("unknown", "Custom App"), "icon-app-generic");

    let sample = vec![
        TaskbarWindowEntry {
            dsurf_id: 1001,
            title: "Aronnax - Snapshots".to_string(),
            app_id: "aronnax".to_string(),
            icon_stem: "icon-aronnax".to_string(),
            minimized: true,
            active: false,
            maximized: true,
            workspace: 0,
        },
        TaskbarWindowEntry {
            dsurf_id: 2002,
            title: "BesOS Terminal".to_string(),
            app_id: "weston-terminal".to_string(),
            icon_stem: "icon-terminal".to_string(),
            minimized: false,
            active: true,
            maximized: false,
            workspace: 0,
        },
    ];
    let raw = serialize_taskbar_windows(&sample);
    assert_eq!(parse_taskbar_windows(&raw), sample);
    assert!(
        !has_visible_maximized_window(&sample),
        "minimized maximized window must not trigger panel auto-dock"
    );

    let mut visible_max = sample.clone();
    visible_max[1].maximized = true;
    assert!(has_visible_maximized_window(&visible_max));

    // Legacy 7-column TSV without maximized column parses cleanly with maximized = false.
    let legacy = "3003\t0\t1\t0\ticon-terminal\tweston-terminal\tLegacy Term\n";
    let parsed_legacy = parse_taskbar_windows(legacy);
    assert_eq!(parsed_legacy.len(), 1);
    assert_eq!(parsed_legacy[0].dsurf_id, 3003);
    assert!(!parsed_legacy[0].maximized);
    assert_eq!(parsed_legacy[0].title, "Legacy Term");

    // Default omitted panel_size uses Medium (56px floating + 10px margin = 66px; 56px docked).
    assert_eq!(parse_panel_reserve_toml("mode = \"floating\"\nposition = \"bottom\"\n", false).bottom, 66);
    assert_eq!(parse_panel_reserve_toml("mode = \"floating\"\nposition = \"bottom\"\n", true).bottom, 56);
    // Explicit small still collapses cleanly too.
    let fl_toml = "mode = \"floating\"\nposition = \"bottom\"\npanel_size = \"small\"\nsize = 42\n";
    assert_eq!(parse_panel_reserve_toml(fl_toml, false).bottom, 50);
    assert_eq!(parse_panel_reserve_toml(fl_toml, true).bottom, 42);
    let tb_toml = "mode = \"taskbar\"\nposition = \"bottom\"\npanel_size = \"small\"\nsize = 48\n";
    assert_eq!(parse_panel_reserve_toml(tb_toml, false).bottom, 48);
    assert_eq!(parse_panel_reserve_toml(tb_toml, true).bottom, 48);
}

#[test]
fn test_compute_clamped_window_pos_keeps_right_buttons_accessible() {
    let work = compute_work_area(0, 0, 1280, 800, PanelReserve::default_bottom_taskbar());
    let right = compute_anchor_rect(AnchorZone::Right, work, 0);
    assert_eq!(right, WmRect { x: 640, y: 0, width: 640, height: 752 });

    assert_eq!(
        compute_clamped_window_pos(right, work, Some(AnchorZone::Right), 640, 752),
        (640, 0)
    );

    // Wide window whose min width exceeds half-screen expands leftward so right edge stays flush.
    let (rx, ry) = compute_clamped_window_pos(right, work, Some(AnchorZone::Right), 880, 752);
    assert_eq!((rx, ry), (400, 0));
    assert_eq!(rx + 880, work.x + work.width);

    let (tx, ty) = compute_clamped_window_pos(right, work, Some(AnchorZone::Right), 634, 744);
    assert_eq!((tx, ty), (646, 0));
    assert_eq!(tx + 634, work.x + work.width);

    // Window wider than entire logical work area (e.g. 200% HiDPI) keeps right edge clickable.
    let hidpi_work = WmRect { x: 0, y: 0, width: 960, height: 552 };
    let hidpi_right = compute_anchor_rect(AnchorZone::Right, hidpi_work, 0);
    let (hx, hy) = compute_clamped_window_pos(hidpi_right, hidpi_work, Some(AnchorZone::Right), 1020, 552);
    assert_eq!((hx, hy), (-60, 0));
    assert_eq!(hx + 1020, hidpi_work.x + hidpi_work.width);

    let br = compute_anchor_rect(AnchorZone::BottomRight, work, 0);
    let (brx, bry) = compute_clamped_window_pos(br, work, Some(AnchorZone::BottomRight), 760, 480);
    assert_eq!((brx, bry), (520, 272));
    assert_eq!(brx + 760, work.x + work.width);
    assert_eq!(bry + 480, work.y + work.height);

    let (_, tall_y) = compute_clamped_window_pos(br, work, Some(AnchorZone::BottomRight), 640, 900);
    assert_eq!(tall_y, work.y);

    let mon2 = WmRect { x: 1920, y: 0, width: 1920, height: 1156 };
    let mon2_r = compute_anchor_rect(AnchorZone::Right, mon2, 0);
    let (m2x, m2y) = compute_clamped_window_pos(mon2_r, mon2, Some(AnchorZone::Right), 1040, 1156);
    assert_eq!((m2x, m2y), (2800, 0));
    assert_eq!(m2x + 1040, mon2.x + mon2.width);

    let tiles = compute_tile_rects(2, work, 6);
    let (t2x, _) = compute_clamped_window_pos(tiles[1], work, None, 820, 744);
    assert!(t2x + 820 <= work.x + work.width);
    assert!(t2x >= work.x);
}

#[test]
fn test_breathable_gap_defaults_maximize_auto_zero_and_spotlight_config() {
    let def = WmConfig::default();
    assert!(!def.auto_tile);
    assert_eq!(def.tile_gap, 8);
    assert!(def.spotlight_enabled, "Dragon Spotlight must always be enabled");

    // Legacy config without spotlight_enabled or with spotlight_enabled = false always enables Spotlight.
    let legacy = parse_wm_config_toml("auto_tile = true\ntile_gap = 10\nspotlight_enabled = false\n");
    assert!(legacy.auto_tile);
    assert_eq!(legacy.tile_gap, 10);
    assert!(legacy.spotlight_enabled);

    let full = WmConfig {
        auto_tile: false,
        tile_gap: 8,
        spotlight_enabled: true,
    };
    assert_eq!(parse_wm_config_toml(&serialize_wm_config_toml(&full)), full);

    let work = compute_work_area(0, 0, 1280, 800, PanelReserve::default_floating_bar(false));
    assert_eq!(effective_anchor_gap(AnchorZone::Maximize, 8), 0);
    assert_eq!(effective_anchor_gap(AnchorZone::Left, 8), 8);
    assert_eq!(effective_anchor_gap(AnchorZone::TopRight, 99), 32);

    // Single maximized tile collapses gap to 0px flush; two-window split preserves 8px gap.
    assert_eq!(compute_anchor_rect(AnchorZone::Maximize, work, 8), work);
    assert_eq!(compute_tile_rects(1, work, 8), vec![work]);
    let pair = compute_tile_rects(2, work, 8);
    assert_eq!(pair[0].x, work.x + 8);
    assert_eq!(pair[1].x - (pair[0].x + pair[0].width), 8);

    assert_eq!(parse_wm_command("spotlight on"), Some(WmCommand::SetSpotlight(true)));
    assert_eq!(parse_wm_command("spotlight off"), Some(WmCommand::SetSpotlight(false)));
    assert_eq!(parse_wm_command("spotlight toggle"), Some(WmCommand::ToggleSpotlightFeature));
    assert_eq!(parse_wm_command("spotlight open"), Some(WmCommand::TriggerSpotlight));
    assert_eq!(parse_wm_command("spotlight-trigger"), Some(WmCommand::TriggerSpotlight));
}
