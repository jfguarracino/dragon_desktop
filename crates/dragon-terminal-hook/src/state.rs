//! Per-context Cairo tracking state and global hook state storage.

use crate::palette::{reload_theme_if_needed, TermTheme};
use dragon_common::cairo::{CairoApi, CAIRO_OPERATOR_OVER, CAIRO_OPERATOR_SOURCE};
use std::cell::UnsafeCell;
use std::ffi::{c_int, c_void};
use std::time::SystemTime;

pub(crate) const MAX_PASS_SLOTS: usize = 16;

#[derive(Clone, Debug)]
pub(crate) struct TermMenuItem {
    pub(crate) label: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) hovered: bool,
    pub(crate) row_y: f64,
    pub(crate) row_h: f64,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct WestonBtnRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub fill_gray: f64,
}

impl WestonBtnRect {
    const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
        fill_gray: 0.0,
    };
}

#[derive(Clone, Copy, Debug)]
pub struct FrameLayout {
    pub fx: i32,
    pub fy: i32,
    pub fw: i32,
    pub fh: i32,
    pub side_b: i32,
    pub header_h: i32,
    pub cx: i32,
    pub cy: i32,
    pub cw: i32,
    pub ch: i32,
    pub rad: f64,
    pub inner_rad: f64,
}

impl FrameLayout {
    const DEFAULT: Self = Self {
        fx: 0,
        fy: 0,
        fw: 0,
        fh: 0,
        side_b: 6,
        header_h: 27,
        cx: 0,
        cy: 0,
        cw: 0,
        ch: 0,
        rad: 12.0,
        inner_rad: 6.0,
    };
}

#[derive(Clone, Copy)]
pub(crate) struct PassState {
    pub(crate) cr: *mut c_void,
    pub(crate) target: *mut c_void,
    pub(crate) surf_w: i32,
    pub(crate) surf_h: i32,
    pub(crate) is_term_bg: bool,
    pub(crate) last_op: c_int,
    pub(crate) last_r: f64,
    pub(crate) last_g: f64,
    pub(crate) last_b: f64,
    pub(crate) last_a: f64,
    pub(crate) last_line_w: f64,
    pub(crate) has_title_clip: bool,
    pub(crate) btns: [WestonBtnRect; 4],
    pub(crate) n_btns: usize,
    pub(crate) pending_btn_idx: Option<usize>,
    pub(crate) last_rect: (f64, f64, f64, f64),
    pub(crate) has_last_rect: bool,
    pub(crate) menu_rect: (f64, f64, f64, f64),
    pub(crate) has_menu_rect: bool,
    pub(crate) last_move: (f64, f64),
    pub(crate) menu_font_seen: bool,
    pub(crate) pending_hover_row: Option<(f64, f64)>,
}

impl PassState {
    pub(crate) const fn empty() -> Self {
        Self {
            cr: std::ptr::null_mut(),
            target: std::ptr::null_mut(),
            surf_w: 0,
            surf_h: 0,
            is_term_bg: false,
            last_op: CAIRO_OPERATOR_OVER,
            last_r: -1.0,
            last_g: 0.0,
            last_b: 0.0,
            last_a: -1.0,
            last_line_w: 0.0,
            has_title_clip: false,
            btns: [WestonBtnRect::ZERO; 4],
            n_btns: 0,
            pending_btn_idx: None,
            last_rect: (0.0, 0.0, 0.0, 0.0),
            has_last_rect: false,
            menu_rect: (0.0, 0.0, 0.0, 0.0),
            has_menu_rect: false,
            last_move: (0.0, 0.0),
            menu_font_seen: false,
            pending_hover_row: None,
        }
    }

    pub(crate) fn reset(&mut self, cr: *mut c_void) {
        *self = Self::empty();
        self.cr = cr;
    }

    pub(crate) fn is_pending_term_paint(&self) -> bool {
        self.is_term_bg
            || (self.last_op == CAIRO_OPERATOR_SOURCE
                && self.last_r == 0.0
                && self.last_g == 0.0
                && self.last_b == 0.0
                && self.last_a >= 0.72)
    }

    pub(crate) fn clear_fill_tracking(&mut self) {
        self.pending_btn_idx = None;
        self.has_last_rect = false;
        self.last_r = -1.0;
        self.last_a = -1.0;
    }
}

pub(crate) struct HookState {
    pub(crate) api: CairoApi,
    pub(crate) slots: [PassState; MAX_PASS_SLOTS],
    pub(crate) last_title: String,
    pub(crate) client_w: i32,
    pub(crate) frame_valid: bool,
    pub(crate) last_layout: FrameLayout,
    pub(crate) theme: TermTheme,
    last_theme_mtime: Option<SystemTime>,
    last_term_mtime: Option<SystemTime>,
    theme_inited: bool,
    pub(crate) menu_cr: *mut c_void,
    pub(crate) menu_items: Vec<TermMenuItem>,
}

impl HookState {
    const fn new() -> Self {
        Self {
            api: CairoApi::empty(),
            slots: [PassState::empty(); MAX_PASS_SLOTS],
            last_title: String::new(),
            client_w: 0,
            frame_valid: false,
            last_layout: FrameLayout::DEFAULT,
            theme: TermTheme::light_default(),
            last_theme_mtime: None,
            last_term_mtime: None,
            theme_inited: false,
            menu_cr: std::ptr::null_mut(),
            menu_items: Vec::new(),
        }
    }

    pub(crate) fn reload_theme_if_needed(&mut self) {
        reload_theme_if_needed(
            &mut self.theme,
            &mut self.last_theme_mtime,
            &mut self.last_term_mtime,
            &mut self.theme_inited,
        );
    }

    pub(crate) fn find_or_alloc_slot(
        &mut self,
        cr: *mut c_void,
        create_if_missing: bool,
    ) -> Option<usize> {
        if cr.is_null() {
            return None;
        }
        if let Some(i) = self.slots.iter().position(|s| s.cr == cr) {
            return Some(i);
        }
        if !create_if_missing {
            return None;
        }
        let idx = self
            .slots
            .iter()
            .position(|s| s.cr.is_null())
            .unwrap_or(0);
        self.slots[idx].reset(cr);
        Some(idx)
    }
}

#[repr(transparent)]
struct SyncHookCell(UnsafeCell<HookState>);

// SAFETY: `weston-terminal` drives all Cairo/Pango rendering on a single Wayland UI thread.
unsafe impl Sync for SyncHookCell {}

static STATE: SyncHookCell = SyncHookCell(UnsafeCell::new(HookState::new()));

#[inline]
pub(crate) unsafe fn state_ptr() -> *mut HookState {
    STATE.0.get()
}

/// Resolves any lazily bound Cairo/Pango symbols and returns the global hook state.
///
/// # Safety
/// Must only be invoked on the single UI thread owning `weston-terminal` Cairo contexts.
#[inline]
pub(crate) unsafe fn hook_state() -> &'static mut HookState {
    let st = &mut *state_ptr();
    st.api.resolve_missing();
    st
}
