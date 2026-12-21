//! Centered opt-in Dragon Spotlight (`Super+Space`) geometry, state, hit-testing, and keyboard
//! navigation engine.

use crate::wl_call::BesShmBuf;
use crate::xdg_kbd::MenuKeyAction;
use dragon_common::menu_catalog::MenuAppEntry;
use std::ffi::c_void;
use std::time::Instant;

pub const SPOTLIGHT_W: i32 = 560;
pub const SPOTLIGHT_H: i32 = 436;
pub const SPOTLIGHT_RADIUS: f64 = 16.0;
pub const SPOTLIGHT_INPUT_X: i32 = 16;
pub const SPOTLIGHT_INPUT_Y: i32 = 14;
pub const SPOTLIGHT_INPUT_W: i32 = SPOTLIGHT_W - 32;
pub const SPOTLIGHT_INPUT_H: i32 = 46;
pub const SPOTLIGHT_CLEAR_X: i32 = SPOTLIGHT_INPUT_X + SPOTLIGHT_INPUT_W - 34;

pub const SPOTLIGHT_LIST_Y: i32 = 76;
pub const SPOTLIGHT_ROW_H: i32 = 44;
pub const SPOTLIGHT_ROW_STEP: i32 = 48;
pub const SPOTLIGHT_MAX_ROWS: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotlightHit {
    None,
    Input,
    Clear,
    Row(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotlightNavOutcome {
    NoOp,
    Close,
    Redraw,
    QueryChanged,
    Activate(usize),
}

pub(crate) struct SpotlightState {
    pub(crate) surface: *mut c_void,
    pub(crate) subsurface: *mut c_void,
    pub(crate) shm: [BesShmBuf; 2],
    pub(crate) buf_idx: usize,
    pub(crate) open: bool,
    pub(crate) closed_by_leave_at: Option<Instant>,
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) last_trigger_seq: u64,
    pub(crate) query: String,
    pub(crate) items: Vec<MenuAppEntry>,
    pub(crate) scroll: usize,
    pub(crate) scroll_accum: i32,
    pub(crate) selected_row: usize,
    pub(crate) hover: SpotlightHit,
}

impl SpotlightState {
    pub(crate) const fn empty() -> Self {
        let null = std::ptr::null_mut();
        Self {
            surface: null,
            subsurface: null,
            shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            buf_idx: 0,
            open: false,
            closed_by_leave_at: None,
            last_trigger_seq: 0,
            query: String::new(),
            items: Vec::new(),
            scroll: 0,
            scroll_accum: 0,
            selected_row: 0,
            hover: SpotlightHit::None,
        }
    }
}

/// Computes optical upper-center screen coordinates `(x, y)` for the Spotlight card.
pub fn compute_spotlight_origin(desktop_w: i32, desktop_h: i32) -> (i32, i32) {
    let x = ((desktop_w - SPOTLIGHT_W) / 2).max(12);
    let y = (((desktop_h - SPOTLIGHT_H) * 38) / 100).max(40);
    (x, y)
}

/// Parses the monotonic trigger sequence written by `dragon-wm`.
pub fn parse_spotlight_trigger_seq(raw: &str) -> u64 {
    raw.trim().parse::<u64>().unwrap_or(0)
}

/// Performs pointer hit-testing inside the Spotlight card coordinate space.
pub fn hit_test_spotlight(visible_rows: usize, has_query: bool, x: i32, y: i32) -> SpotlightHit {
    if !(0..=SPOTLIGHT_W).contains(&x) || !(0..=SPOTLIGHT_H).contains(&y) {
        return SpotlightHit::None;
    }
    if (SPOTLIGHT_INPUT_X..=SPOTLIGHT_INPUT_X + SPOTLIGHT_INPUT_W).contains(&x)
        && (SPOTLIGHT_INPUT_Y..=SPOTLIGHT_INPUT_Y + SPOTLIGHT_INPUT_H).contains(&y)
    {
        if has_query && x >= SPOTLIGHT_CLEAR_X {
            return SpotlightHit::Clear;
        }
        return SpotlightHit::Input;
    }
    if (16..=SPOTLIGHT_W - 16).contains(&x) {
        let capped = visible_rows.min(SPOTLIGHT_MAX_ROWS);
        for r in 0..capped {
            let ry = SPOTLIGHT_LIST_Y + (r as i32) * SPOTLIGHT_ROW_STEP;
            if y >= ry && y < ry + SPOTLIGHT_ROW_H {
                return SpotlightHit::Row(r);
            }
        }
    }
    SpotlightHit::None
}

/// Applies keyboard input to Spotlight search query, list selection, and activation.
pub fn apply_spotlight_key(
    query: &mut String,
    scroll: &mut usize,
    selected_row: &mut usize,
    total_items: usize,
    action: MenuKeyAction,
) -> SpotlightNavOutcome {
    match action {
        MenuKeyAction::CloseMenu => SpotlightNavOutcome::Close,
        MenuKeyAction::Backspace => {
            if query.pop().is_some() {
                *scroll = 0;
                *selected_row = 0;
                SpotlightNavOutcome::QueryChanged
            } else {
                SpotlightNavOutcome::NoOp
            }
        }
        MenuKeyAction::ClearSearch => {
            if !query.is_empty() {
                query.clear();
                *scroll = 0;
                *selected_row = 0;
                SpotlightNavOutcome::QueryChanged
            } else {
                SpotlightNavOutcome::NoOp
            }
        }
        MenuKeyAction::InputChar(ch) => {
            if query.chars().count() < 64 {
                query.push(ch);
                *scroll = 0;
                *selected_row = 0;
                SpotlightNavOutcome::QueryChanged
            } else {
                SpotlightNavOutcome::NoOp
            }
        }
        MenuKeyAction::MoveUp => {
            if total_items == 0 {
                return SpotlightNavOutcome::NoOp;
            }
            if *selected_row > 0 {
                *selected_row -= 1;
                SpotlightNavOutcome::Redraw
            } else if *scroll > 0 {
                *scroll -= 1;
                SpotlightNavOutcome::Redraw
            } else {
                SpotlightNavOutcome::NoOp
            }
        }
        MenuKeyAction::MoveDown | MenuKeyAction::TabSwitch => {
            if total_items == 0 {
                return SpotlightNavOutcome::NoOp;
            }
            let vis = total_items.saturating_sub(*scroll).min(SPOTLIGHT_MAX_ROWS);
            if *selected_row + 1 < vis {
                *selected_row += 1;
                SpotlightNavOutcome::Redraw
            } else if *scroll + *selected_row + 1 < total_items {
                *scroll += 1;
                SpotlightNavOutcome::Redraw
            } else {
                SpotlightNavOutcome::NoOp
            }
        }
        MenuKeyAction::PageUp => {
            if total_items == 0 {
                return SpotlightNavOutcome::NoOp;
            }
            let abs = (*scroll + *selected_row).saturating_sub(SPOTLIGHT_MAX_ROWS);
            *scroll = abs.min(total_items.saturating_sub(SPOTLIGHT_MAX_ROWS));
            *selected_row = abs.saturating_sub(*scroll);
            SpotlightNavOutcome::Redraw
        }
        MenuKeyAction::PageDown => {
            if total_items == 0 {
                return SpotlightNavOutcome::NoOp;
            }
            let abs = (*scroll + *selected_row + SPOTLIGHT_MAX_ROWS).min(total_items - 1);
            if abs >= *scroll + SPOTLIGHT_MAX_ROWS {
                *scroll = abs + 1 - SPOTLIGHT_MAX_ROWS;
            }
            *selected_row = abs.saturating_sub(*scroll);
            SpotlightNavOutcome::Redraw
        }
        MenuKeyAction::Home => {
            if total_items == 0 {
                return SpotlightNavOutcome::NoOp;
            }
            *scroll = 0;
            *selected_row = 0;
            SpotlightNavOutcome::Redraw
        }
        MenuKeyAction::End => {
            if total_items == 0 {
                return SpotlightNavOutcome::NoOp;
            }
            let last = total_items - 1;
            *scroll = total_items.saturating_sub(SPOTLIGHT_MAX_ROWS);
            *selected_row = last.saturating_sub(*scroll);
            SpotlightNavOutcome::Redraw
        }
        MenuKeyAction::Confirm => {
            if total_items == 0 {
                return SpotlightNavOutcome::NoOp;
            }
            let idx = (*scroll + *selected_row).min(total_items - 1);
            SpotlightNavOutcome::Activate(idx)
        }
        _ => SpotlightNavOutcome::NoOp,
    }
}
