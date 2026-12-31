use super::*;
use crate::xdg_kbd::MenuKeyAction;
use dragon_common::window_layout::{
    WindowSwitcherEntry, WindowSwitcherSnapshot, WorkspaceWindowSnapshot,
};

#[test]
fn test_osd_animation_slides_holds_fades_and_terminates() {
    let s0 = compute_osd_anim_state(0, 1, false);
    assert!(!s0.done);
    assert!((s0.dx - 48.0).abs() < 1e-6);
    assert!(s0.alpha > 0.15 && s0.alpha < 0.3);

    let hold = compute_osd_anim_state(500, 1, false);
    assert!(!hold.done);
    assert!((hold.dx - 0.0).abs() < 1e-6);
    assert!((hold.alpha - 1.0).abs() < 1e-6);

    let fade = compute_osd_anim_state(1265, 1, false);
    assert!(!fade.done);
    assert!(fade.alpha > 0.0 && fade.alpha < 0.9);

    let done = compute_osd_anim_state(WS_OSD_FADE_END_MS, 1, false);
    assert!(done.done);
    assert!((done.alpha - 0.0).abs() < 1e-6);

    let b_mid = compute_osd_anim_state(WS_OSD_SLIDE_MS / 2, -1, true);
    assert!(b_mid.dx < -10.0);
}

#[test]
fn test_overview_layout_grid_hit_testing_and_keyboard_navigation() {
    let cards = compute_overview_layout(1280, 800, 1280, 800, 4);
    assert_eq!(cards.len(), 4);
    assert!(cards[0].x < cards[1].x);
    assert!((cards[0].y - cards[1].y).abs() < 1e-3);
    assert!(cards[2].y > cards[0].y + cards[0].h);
    assert!(cards[3].x > cards[2].x);
    for c in &cards {
        assert!(c.x >= 0.0 && c.x + c.w <= 1280.0);
        assert!(c.y >= 70.0 && c.y + c.h <= 800.0);
    }

    let wins = vec![WorkspaceWindowSnapshot {
        dsurf_id: 777,
        workspace: 0,
        minimized: false,
        active: true,
        x: 100,
        y: 60,
        width: 800,
        height: 500,
        icon_stem: "icon-terminal".to_string(),
        app_id: "weston-terminal".to_string(),
        title: "BesOS Terminal".to_string(),
    }];
    let minis = compute_window_miniature_rects(&cards[0], &wins, 1280, 800);
    assert_eq!(minis.len(), 1);
    let m = minis[0];
    assert_eq!(
        hit_test_overview(&cards, &wins, 1280, 800, m.x + m.w * 0.5, m.y + m.h * 0.5),
        OverviewHit::Window {
            workspace: 0,
            dsurf_id: 777
        }
    );
    assert_eq!(
        hit_test_overview(&cards, &wins, 1280, 800, cards[1].x + 20.0, cards[1].y + 20.0),
        OverviewHit::Workspace(1)
    );
    assert_eq!(
        hit_test_overview(&cards, &wins, 1280, 800, 5.0, 5.0),
        OverviewHit::Backdrop
    );

    assert_eq!(
        step_overview_selection(0, MenuKeyAction::MoveRight, 4),
        OverviewKeyOutcome::Select(1)
    );
    assert_eq!(
        step_overview_selection(0, MenuKeyAction::MoveDown, 4),
        OverviewKeyOutcome::Select(2)
    );
    assert_eq!(
        step_overview_selection(2, MenuKeyAction::MoveUp, 4),
        OverviewKeyOutcome::Select(0)
    );
    assert_eq!(
        step_overview_selection(1, MenuKeyAction::Confirm, 4),
        OverviewKeyOutcome::Activate(1)
    );
    assert_eq!(
        step_overview_selection(0, MenuKeyAction::InputChar('3'), 4),
        OverviewKeyOutcome::Activate(2)
    );
    assert_eq!(
        step_overview_selection(0, MenuKeyAction::CloseMenu, 4),
        OverviewKeyOutcome::Close
    );
}

#[test]
fn test_overview_drag_and_drop_moves_windows_across_workspaces_and_preserves_clicks() {
    let cards = compute_overview_layout(1280, 800, 1280, 800, 4);
    let wins = vec![WorkspaceWindowSnapshot {
        dsurf_id: 901,
        workspace: 0,
        minimized: false,
        active: true,
        x: 80,
        y: 50,
        width: 700,
        height: 460,
        icon_stem: "icon-aronnax".to_string(),
        app_id: "aronnax".to_string(),
        title: "Aronnax - Home".to_string(),
    }];
    let mini = find_window_miniature_at(
        &cards,
        &wins,
        1280,
        800,
        cards[0].thumb_x + 80.0,
        cards[0].thumb_y + 60.0,
    )
    .expect("should hit window miniature in Desktop 1");

    let mut click_drag = begin_overview_drag(mini, mini.x + 20.0, mini.y + 15.0);
    assert!(!update_overview_drag(&mut click_drag, &cards, mini.x + 22.0, mini.y + 16.0));
    assert_eq!(
        finish_overview_drag(click_drag, &cards, mini.x + 22.0, mini.y + 16.0),
        OverviewDropOutcome::ClickWindow {
            workspace: 0,
            dsurf_id: 901,
        }
    );

    let mut move_drag = begin_overview_drag(mini, mini.x + 20.0, mini.y + 15.0);
    let dst_x = cards[1].thumb_x + cards[1].thumb_w * 0.5;
    let dst_y = cards[1].thumb_y + cards[1].thumb_h * 0.5;
    assert!(update_overview_drag(&mut move_drag, &cards, dst_x, dst_y));
    assert!(move_drag.dragging);
    assert_eq!(move_drag.target_workspace, Some(1));
    assert_eq!(
        finish_overview_drag(move_drag, &cards, dst_x, dst_y),
        OverviewDropOutcome::MoveWindow {
            dsurf_id: 901,
            from_workspace: 0,
            to_workspace: 1,
        }
    );

    let mut same_drag = begin_overview_drag(mini, mini.x + 10.0, mini.y + 10.0);
    assert!(update_overview_drag(&mut same_drag, &cards, cards[0].x + 25.0, cards[0].y + 25.0));
    assert_eq!(
        finish_overview_drag(same_drag, &cards, cards[0].x + 25.0, cards[0].y + 25.0),
        OverviewDropOutcome::Cancel
    );

    let mut back_drag = begin_overview_drag(mini, mini.x + 10.0, mini.y + 10.0);
    assert!(update_overview_drag(&mut back_drag, &cards, 4.0, 4.0));
    assert_eq!(
        finish_overview_drag(back_drag, &cards, 4.0, 4.0),
        OverviewDropOutcome::Cancel
    );
}

#[test]
fn test_overview_drag_ghost_stays_cursor_locked_and_gap_drops_land_cleanly() {
    let cards = compute_overview_layout(1280, 800, 1280, 800, 4);
    // Simulate grabbing the far right/bottom of a maximized window miniature (~460x260px).
    let max_mini = MiniWindowRect {
        dsurf_id: 42,
        workspace: 0,
        minimized: false,
        x: cards[0].thumb_x + 4.0,
        y: cards[0].thumb_y + 4.0,
        w: cards[0].thumb_w - 8.0,
        h: cards[0].thumb_h - 18.0,
    };
    let grab_x = max_mini.x + max_mini.w * 0.85;
    let grab_y = max_mini.y + max_mini.h * 0.80;
    let mut drag = begin_overview_drag(max_mini, grab_x, grab_y);
    let cur_x = cards[1].thumb_x + cards[1].thumb_w * 0.5;
    let cur_y = cards[1].thumb_y + cards[1].thumb_h * 0.5;
    assert!(update_overview_drag(&mut drag, &cards, cur_x, cur_y));
    let (gx, gy, gw, gh) = compute_drag_ghost_rect(&drag, 1280, 800);
    assert!(
        cur_x >= gx && cur_x <= gx + gw && cur_y >= gy && cur_y <= gy + gh,
        "cursor ({cur_x}, {cur_y}) must stay locked inside drag ghost ({gx}..{}, {gy}..{})",
        gx + gw,
        gy + gh
    );

    // Dropping inside the narrow 26px gap between Desktop 1 and Desktop 2 with the ghost mostly
    // overlapping Desktop 2 must cleanly resolve to Desktop 2 instead of cancelling.
    let gap_x = cards[0].x + cards[0].w + 18.0; // closer to Desktop 2 than Desktop 1
    let gap_y = cards[1].y + cards[1].h * 0.5;
    assert_eq!(hit_test_workspace_card(&cards, gap_x, gap_y), None);
    let mut gap_drag = begin_overview_drag(max_mini, max_mini.x + 20.0, max_mini.y + 20.0);
    assert!(update_overview_drag(&mut gap_drag, &cards, gap_x, gap_y));
    assert_eq!(gap_drag.target_workspace, Some(1));
    assert_eq!(
        finish_overview_drag(gap_drag, &cards, gap_x, gap_y),
        OverviewDropOutcome::MoveWindow {
            dsurf_id: 42,
            from_workspace: 0,
            to_workspace: 1,
        }
    );
}

#[test]
fn test_window_switcher_layout_scrolls_and_hit_tests_cleanly() {
    let windows: Vec<WindowSwitcherEntry> = (0..8)
        .map(|i| WindowSwitcherEntry {
            dsurf_id: 100 + i,
            minimized: i == 5,
            icon_stem: "icon-editor".to_string(),
            app_id: "bes-editor".to_string(),
            title: format!("Window {}", i + 1),
        })
        .collect();

    let snap = WindowSwitcherSnapshot {
        active: true,
        seq: 3,
        workspace: 0,
        selected_index: 6,
        windows,
    };
    let layout = compute_switcher_layout(&snap, 1280);
    assert_eq!(layout.items.len(), SW_MAX_VISIBLE);
    assert!(layout.start_index > 0);
    assert_eq!(layout.end_index, 8);
    assert!(layout.width <= 1200);

    let sel_item = layout
        .items
        .iter()
        .find(|it| it.index == 6)
        .expect("selected visible");
    assert_eq!(
        hit_test_switcher(&layout, sel_item.x + sel_item.w * 0.5, sel_item.y + sel_item.h * 0.5),
        Some(106)
    );
    assert_eq!(hit_test_switcher(&layout, 2.0, 2.0), None);
}
