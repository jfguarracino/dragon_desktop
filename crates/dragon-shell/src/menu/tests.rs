use super::*;
use crate::xdg_kbd::MenuKeyAction;
use dragon_common::menu_catalog::{MenuAppEntry, MenuCategory};
use std::path::Path;

#[test]
fn test_rollout_menu_categories_search_power_and_rows() {
    assert_eq!(MenuCategory::ALL.len(), 11);
    for idx in 0..MenuCategory::ALL.len() {
        let cy = CAT_START_Y + (idx as i32) * CAT_STEP_Y + 12;
        assert_eq!(
            hit_test_rollout_menu(MenuCategory::AllApplications, false, 8, 60, cy),
            HIT_CAT_BASE + idx as i32
        );
    }

    const {
        assert!(LOCK_BTN_X + LOCK_BTN_W < POWER_BTN_X);
    }
    assert_eq!(
        hit_test_rollout_menu(
            MenuCategory::AllApplications,
            false,
            8,
            LOCK_BTN_X + LOCK_BTN_W / 2,
            BOTTOM_BTN_Y + 18
        ),
        HIT_LOCK_SCREEN
    );
    assert_eq!(
        hit_test_rollout_menu(
            MenuCategory::AllApplications,
            false,
            8,
            POWER_BTN_X + 20,
            BOTTOM_BTN_Y + 18
        ),
        HIT_POWER
    );

    assert_eq!(
        hit_test_rollout_menu(
            MenuCategory::AllApplications,
            false,
            8,
            SEARCH_X + 40,
            SEARCH_Y + 16
        ),
        HIT_SEARCH_BOX
    );
    // Full-width top search bar spans across both the left category rail and right app list.
    assert_eq!(
        hit_test_rollout_menu(
            MenuCategory::AllApplications,
            false,
            8,
            LEFT_PANE_W / 2,
            SEARCH_Y + 16
        ),
        HIT_SEARCH_BOX
    );
    assert_eq!(
        hit_test_rollout_menu(
            MenuCategory::AllApplications,
            true,
            8,
            SEARCH_CLEAR_X + 8,
            SEARCH_Y + 16
        ),
        HIT_SEARCH_CLEAR
    );

    assert_eq!(
        hit_test_rollout_menu(
            MenuCategory::AllApplications,
            false,
            8,
            LEFT_PANE_W + 40,
            LIST_START_Y + 10
        ),
        0
    );
    assert_eq!(
        hit_test_rollout_menu(
            MenuCategory::AllApplications,
            false,
            8,
            LEFT_PANE_W + 40,
            LIST_START_Y + 2 * ROW_STEP_Y + 10
        ),
        2
    );

    assert_eq!(
        hit_test_rollout_menu(MenuCategory::Games, false, 0, LEFT_PANE_W + 40, LIST_START_Y + 65),
        HIT_OPEN_BES_STORE
    );
}

#[test]
fn test_desktop_ctx_rollout_menu_hit_test_and_clamping() {
    assert_eq!(
        hit_test_desktop_ctx_menu(CTX_PAD_X + 20, CTX_PAD_Y + 20),
        CTX_HIT_APPEARANCE
    );
    assert_eq!(
        hit_test_desktop_ctx_menu(CTX_PAD_X + 20, CTX_PAD_Y + CTX_ROW_H + 2),
        CTX_HIT_NONE
    );
    assert_eq!(
        hit_test_desktop_ctx_menu(CTX_PAD_X + 20, CTX_PAD_Y + CTX_ROW_H + CTX_ROW_GAP + 20),
        CTX_HIT_DISPLAY
    );
    assert_eq!(hit_test_desktop_ctx_menu(-1, 20), CTX_HIT_NONE);
    assert_eq!(hit_test_desktop_ctx_menu(CTX_MENU_W + 5, 20), CTX_HIT_NONE);

    let (x, y, up) = compute_desktop_ctx_menu_origin(500, 300, 1280, 800, (0, 44, 0, 0));
    assert_eq!((x, y, up), (500, 300, false));

    let (bx, by, bup) = compute_desktop_ctx_menu_origin(1240, 740, 1280, 800, (0, 44, 0, 0));
    assert!(bup, "near-bottom right click should roll upward");
    assert!(bx + CTX_MENU_W <= 1280 - 8);
    assert!(by + CTX_MENU_H <= 800 - 44 - 8);
}

#[test]
fn test_rollout_menu_four_way_arrow_navigation() {
    let mut pane = MenuFocusPane::Apps;
    let mut cat = MenuCategory::AllApplications;
    let mut scroll = 0usize;
    let mut row = Some(0usize);

    for _ in 0..11 {
        assert_eq!(
            apply_rollout_menu_nav(
                &mut pane,
                &mut cat,
                &mut scroll,
                &mut row,
                12,
                false,
                MenuKeyAction::MoveDown
            ),
            MenuNavOutcome::Redraw
        );
    }
    assert_eq!(scroll, 2);
    assert_eq!(row, Some(9));
    assert_eq!(
        apply_rollout_menu_nav(
            &mut pane,
            &mut cat,
            &mut scroll,
            &mut row,
            12,
            false,
            MenuKeyAction::Confirm
        ),
        MenuNavOutcome::ActivateApp(11)
    );

    assert_eq!(
        apply_rollout_menu_nav(
            &mut pane,
            &mut cat,
            &mut scroll,
            &mut row,
            12,
            false,
            MenuKeyAction::MoveLeft
        ),
        MenuNavOutcome::Redraw
    );
    assert_eq!(pane, MenuFocusPane::Categories);

    assert_eq!(
        apply_rollout_menu_nav(
            &mut pane,
            &mut cat,
            &mut scroll,
            &mut row,
            12,
            false,
            MenuKeyAction::MoveDown
        ),
        MenuNavOutcome::CategoryChanged(MenuCategory::Accessories)
    );
    assert_eq!(
        apply_rollout_menu_nav(
            &mut pane,
            &mut cat,
            &mut scroll,
            &mut row,
            12,
            false,
            MenuKeyAction::End
        ),
        MenuNavOutcome::CategoryChanged(MenuCategory::RecentFiles)
    );
    assert_eq!(
        apply_rollout_menu_nav(
            &mut pane,
            &mut cat,
            &mut scroll,
            &mut row,
            12,
            false,
            MenuKeyAction::MoveDown
        ),
        MenuNavOutcome::Redraw
    );
    assert_eq!(pane, MenuFocusPane::PowerButton);
    assert_eq!(
        apply_rollout_menu_nav(
            &mut pane,
            &mut cat,
            &mut scroll,
            &mut row,
            12,
            false,
            MenuKeyAction::Confirm
        ),
        MenuNavOutcome::ActivatePower
    );

    assert_eq!(
        apply_rollout_menu_nav(
            &mut pane,
            &mut cat,
            &mut scroll,
            &mut row,
            12,
            false,
            MenuKeyAction::MoveLeft
        ),
        MenuNavOutcome::Redraw
    );
    assert_eq!(pane, MenuFocusPane::LockButton);
    assert_eq!(
        apply_rollout_menu_nav(
            &mut pane,
            &mut cat,
            &mut scroll,
            &mut row,
            12,
            false,
            MenuKeyAction::Confirm
        ),
        MenuNavOutcome::ActivateLock
    );
    assert_eq!(
        apply_rollout_menu_nav(
            &mut pane,
            &mut cat,
            &mut scroll,
            &mut row,
            12,
            false,
            MenuKeyAction::MoveUp
        ),
        MenuNavOutcome::Redraw
    );
    assert_eq!(pane, MenuFocusPane::Categories);
    assert_eq!(
        apply_rollout_menu_nav(
            &mut pane,
            &mut cat,
            &mut scroll,
            &mut row,
            5,
            false,
            MenuKeyAction::MoveRight
        ),
        MenuNavOutcome::Redraw
    );
    assert_eq!(pane, MenuFocusPane::Apps);
    assert_eq!(row, Some(0));
}

#[test]
fn test_dynamic_ctx_menu_builders_and_hit_testing() {
    let editor = MenuAppEntry {
        app_id: "bes-editor".to_string(),
        title: "Text Editor".to_string(),
        subtitle: "Plain text".to_string(),
        command: "/usr/local/bin/bes-editor".to_string(),
        args: vec![],
        icon_stem: "icon-editor".to_string(),
        categories: vec![MenuCategory::Accessories],
        is_favourite: false,
        is_recent_file: false,
        live_only: false,
    };
    let app_items = build_start_menu_app_ctx_items(&editor, false);
    let labels: Vec<&str> = app_items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        vec![
            "Pin to Taskbar / Dock",
            "Create Desktop Launcher",
            "Add to Favourites",
            "Properties",
            "Uninstall",
        ]
    );
    let layout = compute_ctx_menu_layout(&app_items, DYN_CTX_W);
    assert_eq!(layout.row_rects.len(), 5);
    assert_eq!(layout.separator_ys.len(), 1);
    for (i, &(ry, rh)) in layout.row_rects.iter().enumerate() {
        assert_eq!(hit_test_ctx_layout(&layout, &app_items, 40, ry + rh / 2), i as i32);
    }

    let tb_items = build_taskbar_ctx_items(None, None);
    assert!(tb_items
        .iter()
        .any(|i| i.action == CtxAction::OpenTaskbarSettings));

    let bg_items = build_desktop_bg_ctx_items(Path::new("/tmp"), false);
    let bg_layout = compute_ctx_menu_layout(&bg_items, DYN_CTX_W);
    let paste_idx = bg_items.iter().position(|i| i.label == "Paste").unwrap();
    let (py, ph) = bg_layout.row_rects[paste_idx];
    assert_eq!(hit_test_ctx_layout(&bg_layout, &bg_items, 40, py + ph / 2), CTX_HIT_NONE);

    let (sx, _sy) = compute_submenu_origin(1060, 200, DYN_CTX_W, 36, DYN_SUB_W, 120, 1280, 800);
    assert!(sx < 1060);
}

#[test]
fn test_spotlight_origin_hit_testing_and_keyboard_navigation() {
    use crate::spotlight::{
        apply_spotlight_key, compute_spotlight_origin, hit_test_spotlight,
        parse_spotlight_trigger_seq, SpotlightHit, SpotlightNavOutcome, SPOTLIGHT_CLEAR_X,
        SPOTLIGHT_INPUT_X, SPOTLIGHT_INPUT_Y, SPOTLIGHT_LIST_Y, SPOTLIGHT_MAX_ROWS,
        SPOTLIGHT_ROW_STEP, SPOTLIGHT_W,
    };

    let (ox, oy) = compute_spotlight_origin(1280, 800);
    assert_eq!(ox, (1280 - SPOTLIGHT_W) / 2);
    assert!(
        (40..220).contains(&oy),
        "Spotlight should sit in optical upper-center: y={oy}"
    );
    assert_eq!(parse_spotlight_trigger_seq("42\n"), 42);
    assert_eq!(parse_spotlight_trigger_seq("invalid"), 0);

    assert_eq!(
        hit_test_spotlight(5, false, SPOTLIGHT_INPUT_X + 20, SPOTLIGHT_INPUT_Y + 20),
        SpotlightHit::Input
    );
    assert_eq!(
        hit_test_spotlight(5, true, SPOTLIGHT_CLEAR_X + 8, SPOTLIGHT_INPUT_Y + 20),
        SpotlightHit::Clear
    );
    assert_eq!(
        hit_test_spotlight(5, false, 120, SPOTLIGHT_LIST_Y + 10),
        SpotlightHit::Row(0)
    );
    assert_eq!(
        hit_test_spotlight(5, false, 120, SPOTLIGHT_LIST_Y + 2 * SPOTLIGHT_ROW_STEP + 10),
        SpotlightHit::Row(2)
    );
    assert_eq!(hit_test_spotlight(2, false, 120, SPOTLIGHT_LIST_Y + 3 * SPOTLIGHT_ROW_STEP + 10), SpotlightHit::None);

    let mut q = String::new();
    let mut scroll = 0usize;
    let mut sel = 0usize;
    assert_eq!(
        apply_spotlight_key(&mut q, &mut scroll, &mut sel, 10, MenuKeyAction::InputChar('t')),
        SpotlightNavOutcome::QueryChanged
    );
    assert_eq!(q, "t");
    for _ in 0..8 {
        assert_eq!(
            apply_spotlight_key(&mut q, &mut scroll, &mut sel, 10, MenuKeyAction::MoveDown),
            SpotlightNavOutcome::Redraw
        );
    }
    assert_eq!(scroll, 2);
    assert_eq!(sel, SPOTLIGHT_MAX_ROWS - 1);
    assert_eq!(
        apply_spotlight_key(&mut q, &mut scroll, &mut sel, 10, MenuKeyAction::Confirm),
        SpotlightNavOutcome::Activate(8)
    );
    assert_eq!(
        apply_spotlight_key(&mut q, &mut scroll, &mut sel, 10, MenuKeyAction::Backspace),
        SpotlightNavOutcome::QueryChanged
    );
    assert!(q.is_empty());
    assert_eq!(scroll, 0);
    assert_eq!(sel, 0);
    assert_eq!(
        apply_spotlight_key(&mut q, &mut scroll, &mut sel, 10, MenuKeyAction::CloseMenu),
        SpotlightNavOutcome::Close
    );
}
