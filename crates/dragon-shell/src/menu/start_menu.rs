//! Rollout Start Menu geometry constants, 4-way keyboard navigation, and pointer hit testing.

use crate::xdg_kbd::MenuKeyAction;
use dragon_common::menu_catalog::MenuCategory;

pub const MENU_W: i32 = 500;
pub const MENU_H: i32 = 520;
pub const MENU_RADIUS: f64 = 16.0;
pub const LEFT_PANE_W: i32 = 172;
pub const SEARCH_X: i32 = 16;
pub const SEARCH_Y: i32 = 14;
pub const SEARCH_W: i32 = MENU_W - 32;
pub const SEARCH_H: i32 = 36;
pub const SEARCH_CLEAR_X: i32 = SEARCH_X + SEARCH_W - 30;

pub const LIST_START_Y: i32 = 84;
pub const ROW_STEP_Y: i32 = 37;
pub const ROW_H: i32 = 34;
pub const MAX_VISIBLE_ROWS: usize = 10;

pub const CAT_START_Y: i32 = 66;
pub const CAT_STEP_Y: i32 = 34;
pub const CAT_H: i32 = 30;

pub const FOOTER_Y: i32 = MENU_H - 54;
pub const BOTTOM_BTN_Y: i32 = MENU_H - 44;
pub const BOTTOM_BTN_H: i32 = 34;
pub const POWER_BTN_W: i32 = 92;
pub const POWER_BTN_X: i32 = MENU_W - 16 - POWER_BTN_W;
pub const LOCK_BTN_W: i32 = 36;
pub const LOCK_BTN_X: i32 = POWER_BTN_X - 8 - LOCK_BTN_W;

pub const HIT_NONE: i32 = -1;
pub const HIT_CAT_BASE: i32 = 100;
pub const HIT_POWER: i32 = 200;
pub const HIT_LOCK_SCREEN: i32 = 201;
pub const HIT_SEARCH_BOX: i32 = 300;
pub const HIT_SEARCH_CLEAR: i32 = 301;
pub const HIT_OPEN_BES_STORE: i32 = 302;

/// Active keyboard focus region inside the Rollout Start Menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuFocusPane {
    Apps,
    Categories,
    LockButton,
    PowerButton,
}

/// Semantic result of applying an arrow/tab/confirm key to the Rollout Start Menu state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuNavOutcome {
    NoOp,
    Redraw,
    CategoryChanged(MenuCategory),
    ActivateApp(usize),
    ActivateBesStore,
    ActivateLock,
    ActivatePower,
}

/// Pure-Rust 4-way keyboard navigation engine for the BesOS Rollout Start Menu.
///
/// Supports seamless Arrow Left/Right switching between the Categories pane, the Apps list,
/// and the bottom Lock/Power row; Arrow Up/Down scrolling through categories and all app rows;
/// PageUp/PageDown/Home/End; Tab; and Enter activation.
pub fn apply_rollout_menu_nav(
    focus_pane: &mut MenuFocusPane,
    selected_cat: &mut MenuCategory,
    scroll: &mut usize,
    kbd_row: &mut Option<usize>,
    total_items: usize,
    has_query: bool,
    action: MenuKeyAction,
) -> MenuNavOutcome {
    let cat_count = MenuCategory::ALL.len();
    let cur_cat_idx = MenuCategory::ALL
        .iter()
        .position(|&c| c == *selected_cat)
        .unwrap_or(0);

    match *focus_pane {
        MenuFocusPane::Apps => match action {
            MenuKeyAction::MoveLeft | MenuKeyAction::TabSwitch => {
                *focus_pane = MenuFocusPane::Categories;
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::MoveUp => {
                if total_items == 0 {
                    return MenuNavOutcome::NoOp;
                }
                match *kbd_row {
                    Some(0) if *scroll > 0 => *scroll -= 1,
                    Some(r) if r > 0 => *kbd_row = Some(r - 1),
                    None => *kbd_row = Some(0),
                    _ => return MenuNavOutcome::NoOp,
                }
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::MoveDown => {
                if total_items == 0 {
                    return MenuNavOutcome::NoOp;
                }
                let vis = total_items.saturating_sub(*scroll).min(MAX_VISIBLE_ROWS);
                match *kbd_row {
                    None => *kbd_row = Some(0),
                    Some(r) if r + 1 < vis => *kbd_row = Some(r + 1),
                    Some(r) if *scroll + r + 1 < total_items => *scroll += 1,
                    _ => return MenuNavOutcome::NoOp,
                }
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::PageUp => {
                if total_items == 0 {
                    return MenuNavOutcome::NoOp;
                }
                let abs = (*scroll + kbd_row.unwrap_or(0)).saturating_sub(MAX_VISIBLE_ROWS);
                *scroll = abs.min(total_items.saturating_sub(MAX_VISIBLE_ROWS));
                *kbd_row = Some(abs.saturating_sub(*scroll));
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::PageDown => {
                if total_items == 0 {
                    return MenuNavOutcome::NoOp;
                }
                let abs = (*scroll + kbd_row.unwrap_or(0) + MAX_VISIBLE_ROWS).min(total_items - 1);
                if abs >= *scroll + MAX_VISIBLE_ROWS {
                    *scroll = abs + 1 - MAX_VISIBLE_ROWS;
                }
                *kbd_row = Some(abs.saturating_sub(*scroll));
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::Home => {
                if total_items == 0 {
                    return MenuNavOutcome::NoOp;
                }
                *scroll = 0;
                *kbd_row = Some(0);
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::End => {
                if total_items == 0 {
                    return MenuNavOutcome::NoOp;
                }
                let last = total_items - 1;
                *scroll = total_items.saturating_sub(MAX_VISIBLE_ROWS);
                *kbd_row = Some(last.saturating_sub(*scroll));
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::Confirm => {
                if total_items == 0 {
                    if !has_query && *selected_cat != MenuCategory::RecentFiles {
                        return MenuNavOutcome::ActivateBesStore;
                    }
                    return MenuNavOutcome::NoOp;
                }
                let target_idx = (*scroll + kbd_row.unwrap_or(0)).min(total_items - 1);
                MenuNavOutcome::ActivateApp(target_idx)
            }
            _ => MenuNavOutcome::NoOp,
        },
        MenuFocusPane::Categories => match action {
            MenuKeyAction::MoveRight | MenuKeyAction::Confirm | MenuKeyAction::TabSwitch => {
                *focus_pane = MenuFocusPane::Apps;
                if total_items > 0 && kbd_row.is_none() {
                    *kbd_row = Some(0);
                }
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::MoveUp => {
                if cur_cat_idx > 0 {
                    if let Some(prev) = MenuCategory::from_index(cur_cat_idx - 1) {
                        *selected_cat = prev;
                        *scroll = 0;
                        *kbd_row = None;
                        return MenuNavOutcome::CategoryChanged(prev);
                    }
                }
                MenuNavOutcome::NoOp
            }
            MenuKeyAction::MoveDown => {
                if cur_cat_idx + 1 < cat_count {
                    if let Some(next) = MenuCategory::from_index(cur_cat_idx + 1) {
                        *selected_cat = next;
                        *scroll = 0;
                        *kbd_row = None;
                        return MenuNavOutcome::CategoryChanged(next);
                    }
                } else {
                    *focus_pane = MenuFocusPane::PowerButton;
                    return MenuNavOutcome::Redraw;
                }
                MenuNavOutcome::NoOp
            }
            MenuKeyAction::Home => {
                if cur_cat_idx != 0 {
                    *selected_cat = MenuCategory::AllApplications;
                    *scroll = 0;
                    *kbd_row = None;
                    return MenuNavOutcome::CategoryChanged(MenuCategory::AllApplications);
                }
                MenuNavOutcome::NoOp
            }
            MenuKeyAction::End => {
                if let Some(last) = MenuCategory::from_index(cat_count - 1) {
                    if last != *selected_cat {
                        *selected_cat = last;
                        *scroll = 0;
                        *kbd_row = None;
                        return MenuNavOutcome::CategoryChanged(last);
                    }
                }
                MenuNavOutcome::NoOp
            }
            _ => MenuNavOutcome::NoOp,
        },
        MenuFocusPane::LockButton => match action {
            MenuKeyAction::MoveUp => {
                *focus_pane = MenuFocusPane::Categories;
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::MoveRight | MenuKeyAction::TabSwitch => {
                *focus_pane = MenuFocusPane::PowerButton;
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::Confirm => MenuNavOutcome::ActivateLock,
            _ => MenuNavOutcome::NoOp,
        },
        MenuFocusPane::PowerButton => match action {
            MenuKeyAction::MoveUp => {
                *focus_pane = MenuFocusPane::Categories;
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::MoveLeft => {
                *focus_pane = MenuFocusPane::LockButton;
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::MoveRight | MenuKeyAction::TabSwitch => {
                *focus_pane = MenuFocusPane::Apps;
                if total_items > 0 && kbd_row.is_none() {
                    *kbd_row = Some(0);
                }
                MenuNavOutcome::Redraw
            }
            MenuKeyAction::Confirm => MenuNavOutcome::ActivatePower,
            _ => MenuNavOutcome::NoOp,
        },
    }
}

/// Performs hit testing against the Rollout Start Menu geometry.
/// Returns:
/// - `0..visible_rows`: visible item index in the right pane (`rows[hit]`)
/// - `100..=110`: category index (`MenuCategory::ALL`)
/// - `200`: Power Options button
/// - `201`: Lock Screen icon button
/// - `300`: Search bar click
/// - `301`: Clear search (`x`) click (when `has_query` is true)
/// - `302`: Empty category quick-open Bes Store shortcut row
/// - `-1`: no actionable hit
pub fn hit_test_rollout_menu(
    selected_cat: MenuCategory,
    has_query: bool,
    visible_rows: usize,
    x: i32,
    y: i32,
) -> i32 {
    if !(0..=MENU_W).contains(&x) || !(0..=MENU_H).contains(&y) {
        return HIT_NONE;
    }

    // Full-width top pill search bar spans above both panes.
    if (SEARCH_X..=SEARCH_X + SEARCH_W).contains(&x)
        && (SEARCH_Y..=SEARCH_Y + SEARCH_H).contains(&y)
    {
        if has_query && x >= SEARCH_CLEAR_X {
            return HIT_SEARCH_CLEAR;
        }
        return HIT_SEARCH_BOX;
    }

    // Minimalist footer row (Lock & Power controls).
    if (BOTTOM_BTN_Y..=BOTTOM_BTN_Y + BOTTOM_BTN_H).contains(&y) {
        if (LOCK_BTN_X..=LOCK_BTN_X + LOCK_BTN_W).contains(&x) {
            return HIT_LOCK_SCREEN;
        }
        if (POWER_BTN_X..=POWER_BTN_X + POWER_BTN_W).contains(&x) {
            return HIT_POWER;
        }
    }

    if (12..=LEFT_PANE_W - 8).contains(&x) {
        for i in 0..MenuCategory::ALL.len() {
            let cy = CAT_START_Y + (i as i32) * CAT_STEP_Y;
            if y >= cy && y < cy + CAT_STEP_Y {
                return HIT_CAT_BASE + i as i32;
            }
        }
    }

    if (LEFT_PANE_W + 6..=MENU_W - 12).contains(&x) {
        if visible_rows == 0 && selected_cat != MenuCategory::RecentFiles && !has_query {
            let empty_btn_y = LIST_START_Y + 52;
            if y >= empty_btn_y && y <= empty_btn_y + ROW_H {
                return HIT_OPEN_BES_STORE;
            }
        } else {
            let capped = visible_rows.min(MAX_VISIBLE_ROWS);
            for r in 0..capped {
                let ry = LIST_START_Y + (r as i32) * ROW_STEP_Y;
                if y >= ry && y < ry + ROW_STEP_Y {
                    return r as i32;
                }
            }
        }
    }

    HIT_NONE
}
