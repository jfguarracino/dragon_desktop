//! Smooth, glitch-free panel/dock auto-hide state machine, input-region geometry,
//! grace-delay timer, and atomic subsurface re-anchoring.

use crate::config::{
    compute_panel_dimensions_full, BesTaskbarState, PanelDimensions, BES_MODE_DOCK, BES_POS_BOTTOM,
    BES_POS_LEFT, BES_POS_RIGHT, BES_POS_TOP,
};
#[cfg(not(test))]
use crate::panel_sync::render_and_commit_panel_fast;
use crate::spotlight::compute_spotlight_origin;
use crate::state::{ShellHookState, BES_REAL_MARSHAL_FLAGS};
use crate::wl_call::mf2;
use crate::workspaces::{compute_switcher_layout, WS_OSD_H, WS_OSD_W};
use std::time::{Duration, Instant};

/// Grace period after pointer leaves the panel before smoothly sliding out of view.
pub const AUTOHIDE_GRACE_MS: u64 = 380;
/// Grace period after closing an attached overlay (Start Menu, Quick Settings, Context Menu).
pub const AUTOHIDE_OVERLAY_CLOSE_GRACE_MS: u64 = 240;
/// Duration of the ease-out cubic slide-in / slide-out animation.
pub const AUTOHIDE_ANIM_MS: u64 = 160;
/// Edge hotzone thickness in logical pixels when collapsed.
pub const AUTOHIDE_STRIP_PX: i32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutohidePhase {
    /// Collapsed to the `AUTOHIDE_STRIP_PX` transparent edge hotzone (`progress == 0.0`).
    Hidden,
    /// Gliding smoothly out from the screen edge toward `1.0`.
    Showing,
    /// Fully revealed and interactive (`progress == 1.0`).
    Shown,
    /// Pointer left; holding full visibility for `AUTOHIDE_GRACE_MS` to ignore brief slips.
    HideDelay,
    /// Gliding smoothly back into the screen edge toward `0.0`.
    Hiding,
}

#[derive(Clone, Copy, Debug)]
pub struct PanelAutohideState {
    pub initialized: bool,
    pub phase: AutohidePhase,
    pub progress: f64,
    pub anim_from: f64,
    pub anim_start: Option<Instant>,
    pub hide_deadline: Option<Instant>,
    pub last_surface_origin: Option<(i32, i32)>,
}

impl PanelAutohideState {
    pub const fn new() -> Self {
        Self {
            initialized: false,
            phase: AutohidePhase::Shown,
            progress: 1.0,
            anim_from: 1.0,
            anim_start: None,
            hide_deadline: None,
            last_surface_origin: None,
        }
    }

    /// Snaps cleanly to fully visible (used when `auto_hide == false` or an overlay pins the bar).
    pub fn snap_shown(&mut self) {
        self.phase = AutohidePhase::Shown;
        self.progress = 1.0;
        self.anim_from = 1.0;
        self.anim_start = None;
        self.hide_deadline = None;
    }

    /// Snaps cleanly to collapsed edge strip (used on initial boot with `auto_hide == true`).
    pub fn snap_hidden(&mut self) {
        self.phase = AutohidePhase::Hidden;
        self.progress = 0.0;
        self.anim_from = 0.0;
        self.anim_start = None;
        self.hide_deadline = None;
    }

    /// Begins or continues a smooth slide-in from the current reveal progress to `1.0`.
    pub fn begin_show(&mut self, now: Instant) {
        self.hide_deadline = None;
        if self.phase == AutohidePhase::Shown || self.phase == AutohidePhase::Showing {
            return;
        }
        if self.phase == AutohidePhase::HideDelay {
            self.phase = AutohidePhase::Shown;
            self.progress = 1.0;
            self.anim_start = None;
            return;
        }
        // Start slightly peeking on frame 0 so surface expansion gives immediate visual feedback.
        let start_p = self.progress.max(0.08);
        self.progress = start_p;
        self.anim_from = start_p;
        self.anim_start = Some(now);
        self.phase = AutohidePhase::Showing;
    }

    /// Arms the hide grace period; if already hiding or hidden, leaves that state intact.
    pub fn begin_hide_delay(&mut self, now: Instant, grace_ms: u64) {
        if matches!(self.phase, AutohidePhase::Hidden | AutohidePhase::Hiding) {
            return;
        }
        if self.phase == AutohidePhase::Showing {
            self.progress = self.sample_progress(now);
            self.anim_start = None;
        }
        self.phase = AutohidePhase::HideDelay;
        self.hide_deadline = Some(now + Duration::from_millis(grace_ms));
    }

    /// Immediately starts a smooth slide-out from the current progress toward `0.0`.
    pub fn begin_hiding(&mut self, now: Instant) {
        self.hide_deadline = None;
        if self.phase == AutohidePhase::Hidden || self.phase == AutohidePhase::Hiding {
            return;
        }
        let cur = self.sample_progress(now);
        self.progress = cur;
        self.anim_from = cur;
        self.anim_start = Some(now);
        self.phase = AutohidePhase::Hiding;
    }

    /// Samples the eased reveal progress `[0.0, 1.0]` at timestamp `now`.
    pub fn sample_progress(&self, now: Instant) -> f64 {
        match self.phase {
            AutohidePhase::Hidden => 0.0,
            AutohidePhase::Shown | AutohidePhase::HideDelay => self.progress.clamp(0.0, 1.0),
            AutohidePhase::Showing => {
                let elapsed = self
                    .anim_start
                    .map(|t0| now.saturating_duration_since(t0).as_millis() as f64)
                    .unwrap_or(AUTOHIDE_ANIM_MS as f64);
                let t = (elapsed / AUTOHIDE_ANIM_MS as f64).clamp(0.0, 1.0);
                let e = ease_out_cubic(t);
                (self.anim_from + (1.0 - self.anim_from) * e).clamp(0.0, 1.0)
            }
            AutohidePhase::Hiding => {
                let elapsed = self
                    .anim_start
                    .map(|t0| now.saturating_duration_since(t0).as_millis() as f64)
                    .unwrap_or(AUTOHIDE_ANIM_MS as f64);
                let t = (elapsed / AUTOHIDE_ANIM_MS as f64).clamp(0.0, 1.0);
                let e = ease_out_cubic(t);
                (self.anim_from * (1.0 - e)).clamp(0.0, 1.0)
            }
        }
    }

    /// Advances hide delay or slide animation to `now`. Returns `true` if a repaint is required.
    pub fn advance(&mut self, now: Instant, auto_hide: bool, keep_open: bool) -> bool {
        if !auto_hide {
            let changed = self.phase != AutohidePhase::Shown || self.progress < 0.999;
            self.snap_shown();
            return changed;
        }
        if keep_open {
            if self.phase == AutohidePhase::HideDelay {
                self.phase = AutohidePhase::Shown;
                self.hide_deadline = None;
                self.progress = 1.0;
                return false;
            }
            if matches!(self.phase, AutohidePhase::Hidden | AutohidePhase::Hiding) {
                self.begin_show(now);
                return true;
            }
        }
        match self.phase {
            AutohidePhase::Hidden | AutohidePhase::Shown => false,
            AutohidePhase::HideDelay => {
                if self.hide_deadline.is_none_or(|d| now >= d) {
                    self.begin_hiding(now);
                    true
                } else {
                    false
                }
            }
            AutohidePhase::Showing => {
                let p = self.sample_progress(now);
                let changed = (p - self.progress).abs() > 1e-4 || p >= 0.999;
                self.progress = p;
                if p >= 0.999 {
                    self.snap_shown();
                }
                changed
            }
            AutohidePhase::Hiding => {
                let p = self.sample_progress(now);
                let changed = (p - self.progress).abs() > 1e-4 || p <= 0.001;
                self.progress = p;
                if p <= 0.001 {
                    self.snap_hidden();
                }
                changed
            }
        }
    }

    /// Returns the next `epoll_wait` timeout in milliseconds required to drive timers/animation,
    /// or `None` when completely idle (`0%` CPU).
    pub fn next_timeout_ms(&self, now: Instant, auto_hide: bool) -> Option<i32> {
        if !auto_hide {
            return None;
        }
        match self.phase {
            AutohidePhase::Showing | AutohidePhase::Hiding => Some(16),
            AutohidePhase::HideDelay => {
                let rem = self
                    .hide_deadline
                    .map(|d| d.saturating_duration_since(now).as_millis() as i32)
                    .unwrap_or(1);
                Some(rem.clamp(1, AUTOHIDE_GRACE_MS as i32))
            }
            AutohidePhase::Hidden | AutohidePhase::Shown => None,
        }
    }
}

#[inline]
pub fn ease_out_cubic(t: f64) -> f64 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

/// Returns `true` when an interactive overlay anchored to the panel must keep the panel
/// stably expanded so pointer transit never collapses or teleports the popup.
#[inline]
pub(crate) fn is_panel_pinned_open_by_overlay(st: &ShellHookState) -> bool {
    st.menu_open
        || st.qs.open
        || (st.ctx_menu_open
            && st.ctx_parent_is_panel
            && st.autohide.phase != AutohidePhase::Hidden)
        || st.ws_ov.open
}

/// Returns `true` only when auto-hide is enabled AND the panel has fully collapsed to the
/// edge hotzone strip (neither revealed, animating, nor pinned open by an overlay).
#[inline]
pub(crate) fn panel_is_hidden_strip(st: &ShellHookState) -> bool {
    st.taskbar.auto_hide
        && st.autohide.phase == AutohidePhase::Hidden
        && !st.pointer_on_panel
        && !is_panel_pinned_open_by_overlay(st)
}

/// Ensures initial auto-hide phase matches the loaded `taskbar.toml` on first panel render.
pub(crate) fn autohide_ensure_initialized(st: &mut ShellHookState) {
    if st.autohide.initialized {
        return;
    }
    st.autohide.initialized = true;
    if st.taskbar.auto_hide && !st.pointer_on_panel && !is_panel_pinned_open_by_overlay(st) {
        st.autohide.snap_hidden();
    } else {
        st.autohide.snap_shown();
    }
}

/// Syncs auto-hide phase when the user toggles `auto_hide` live via Taskbar & Dock Settings.
#[cfg(not(test))]
pub(crate) fn autohide_sync_config_change(st: &mut ShellHookState, prev_auto_hide: bool) {
    st.autohide.initialized = true;
    if st.taskbar.auto_hide == prev_auto_hide {
        return;
    }
    if st.taskbar.auto_hide {
        if !st.pointer_on_panel && !is_panel_pinned_open_by_overlay(st) {
            st.autohide.begin_hiding(Instant::now());
        } else {
            st.autohide.snap_shown();
        }
    } else {
        st.autohide.snap_shown();
    }
}

/// Called on `wl_pointer.enter(panel_surface)`. Cancels pending hide, starts smooth slide-in,
/// and remaps edge-strip cursor coordinates into the newly expanded panel geometry.
pub(crate) fn autohide_on_enter_panel(st: &mut ShellHookState, docked: bool) -> bool {
    let was_hidden = panel_is_hidden_strip(st);
    st.pointer_on_panel = true;
    if st.taskbar.auto_hide {
        st.autohide.begin_show(Instant::now());
    } else {
        st.autohide.snap_shown();
    }
    let shown = !panel_is_hidden_strip(st);
    if was_hidden && shown {
        let expanded = compute_panel_dimensions_full(
            &st.taskbar,
            st.desktop_w,
            st.desktop_h,
            true,
            false,
            st.pinned_apps.len(),
            st.taskbar_windows.len(),
            docked,
        );
        if st.taskbar.position == BES_POS_BOTTOM {
            st.cur_y += (expanded.ph - AUTOHIDE_STRIP_PX).max(0);
        } else if st.taskbar.position == BES_POS_RIGHT {
            st.cur_x += (expanded.pw - AUTOHIDE_STRIP_PX).max(0);
        }
    }
    shown
}

/// Called on `wl_pointer.leave(panel_surface)`. Starts the hide grace delay unless an overlay is open.
pub(crate) fn autohide_on_leave(st: &mut ShellHookState) {
    if !st.taskbar.auto_hide {
        return;
    }
    if is_panel_pinned_open_by_overlay(st) {
        st.autohide.snap_shown();
    } else {
        st.autohide.begin_hide_delay(Instant::now(), AUTOHIDE_GRACE_MS);
    }
}

/// Immediately pins the panel open at `progress = 1.0` before opening a panel-anchored overlay.
pub(crate) fn autohide_pin_open(st: &mut ShellHookState) {
    if st.taskbar.auto_hide {
        st.autohide.snap_shown();
    }
}

/// Called after closing a panel-anchored overlay; schedules graceful hide if pointer is off-panel.
pub(crate) fn autohide_on_overlay_closed(st: &mut ShellHookState) {
    if st.taskbar.auto_hide && !st.pointer_on_panel && !is_panel_pinned_open_by_overlay(st) {
        st.autohide
            .begin_hide_delay(Instant::now(), AUTOHIDE_OVERLAY_CLOSE_GRACE_MS);
    }
}

/// Computes the `wl_surface` input region for the panel surface.
///
/// - When `auto_hide == true`: ALWAYS returns `None` (full surface `0..pw × 0..ph`) so there is
///   never an unclickable margin gap between the edge hotzone and the painted bar/dock (preventing
///   the enter/leave feedback strobe loop across all modes and all four screen edges).
/// - When `auto_hide == false`: extends Floating Bar & Dock input regions flush to the outer screen
///   edge (Fitts's Law) while keeping desktop areas beside a centered Dock click-through.
pub fn panel_input_region_for(
    taskbar: &BesTaskbarState,
    dim: PanelDimensions,
    docked: bool,
) -> Option<(i32, i32, i32, i32)> {
    if taskbar.auto_hide {
        return None;
    }
    if taskbar.mode == BES_MODE_DOCK || (taskbar.is_floating_bar() && !docked) {
        let rect = match taskbar.position {
            BES_POS_BOTTOM => (dim.px, dim.py, dim.dw, (dim.ph - dim.py).max(1)),
            BES_POS_TOP => (dim.px, 0, dim.dw, (dim.py + dim.dh).max(1)),
            BES_POS_LEFT => (0, dim.py, (dim.px + dim.dw).max(1), dim.dh),
            BES_POS_RIGHT => (dim.px, dim.py, (dim.pw - dim.px).max(1), dim.dh),
            _ => (dim.px, dim.py, dim.dw, (dim.ph - dim.py).max(1)),
        };
        Some(rect)
    } else {
        None
    }
}

/// Returns next timeout in milliseconds needed for auto-hide timers/animations, if any.
#[cfg(not(test))]
pub(crate) fn autohide_next_timeout_ms(st: &ShellHookState) -> Option<i32> {
    st.autohide.next_timeout_ms(Instant::now(), st.taskbar.auto_hide)
}

/// Advances auto-hide grace timer and slide animation; repaints panel if state changed.
#[cfg(not(test))]
pub(crate) unsafe fn tick_panel_autohide(st: &mut ShellHookState) -> bool {
    if !st.taskbar.auto_hide || st.panel_surface.is_null() {
        return false;
    }
    let keep_open = st.pointer_on_panel || is_panel_pinned_open_by_overlay(st);
    if st.autohide.advance(Instant::now(), true, keep_open) {
        render_and_commit_panel_fast(st);
        return true;
    }
    false
}

/// Atomically re-anchors any open `panel_surface` child subsurfaces whenever the panel's
/// screen origin changes (e.g., expanding from `6px` strip or collapsing back to `6px`).
pub(crate) unsafe fn resync_open_panel_subsurfaces(st: &mut ShellHookState, new_origin: (i32, i32)) {
    let prev = st.autohide.last_surface_origin;
    st.autohide.last_surface_origin = Some(new_origin);
    if prev == Some(new_origin) || BES_REAL_MARSHAL_FLAGS.is_null() {
        return;
    }
    let (px, py) = new_origin;
    if st.spotlight.open && !st.spotlight.subsurface.is_null() {
        let (sx, sy) = compute_spotlight_origin(st.desktop_w, st.desktop_h);
        mf2(st.spotlight.subsurface, 1, std::ptr::null(), 1, 0, sx - px, sy - py);
    }
    if st.qs.open && !st.qs.subsurface.is_null() {
        let (sx, sy) = st.qs.screen_origin;
        mf2(st.qs.subsurface, 1, std::ptr::null(), 1, 0, sx - px, sy - py);
    }
    if st.ws_ov.open && !st.ws_ov.subsurface.is_null() {
        mf2(st.ws_ov.subsurface, 1, std::ptr::null(), 1, 0, -px, -py);
        st.ws_ov.last_pos = Some((-px, -py));
    }
    if st.ws_osd_active && !st.ws_osd_subsurface.is_null() {
        let sx = (st.desktop_w - WS_OSD_W) / 2;
        let sy = ((st.desktop_h - WS_OSD_H) / 2).max(32);
        mf2(st.ws_osd_subsurface, 1, std::ptr::null(), 1, 0, sx - px, sy - py);
    }
    if st.ws_sw_active && !st.ws_sw_subsurface.is_null() && !st.ws_sw_state.windows.is_empty() {
        let layout = compute_switcher_layout(&st.ws_sw_state, st.desktop_w.max(640));
        let sx = (st.desktop_w - layout.width) / 2;
        let sy = ((st.desktop_h - layout.height) / 2).max(24);
        mf2(st.ws_sw_subsurface, 1, std::ptr::null(), 1, 0, sx - px, sy - py);
    }
    if st.ctx_menu_open && st.ctx_parent_is_panel && !st.ctx_subsurface.is_null() {
        mf2(st.ctx_subsurface, 1, std::ptr::null(), 1, 0, st.ctx_screen_x - px, st.ctx_screen_y - py);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::compute_panel_dimensions_full;

    #[test]
    fn test_autohide_lifecycle_grace_and_smooth_reentry() {
        let t0 = Instant::now();
        let mut ah = PanelAutohideState::new();
        ah.snap_hidden();
        assert_eq!((ah.phase, ah.progress, ah.next_timeout_ms(t0, true)), (AutohidePhase::Hidden, 0.0, None));

        ah.begin_show(t0);
        assert_eq!((ah.phase, ah.next_timeout_ms(t0, true)), (AutohidePhase::Showing, Some(16)));
        assert!(ah.progress > 0.0 && ah.progress < 0.2);

        let t_mid = t0 + Duration::from_millis(AUTOHIDE_ANIM_MS / 2);
        assert!(ah.advance(t_mid, true, true) && ah.progress > 0.5 && ah.progress < 1.0);
        let t_done = t0 + Duration::from_millis(AUTOHIDE_ANIM_MS + 10);
        assert!(ah.advance(t_done, true, true));
        assert_eq!((ah.phase, ah.progress, ah.next_timeout_ms(t_done, true)), (AutohidePhase::Shown, 1.0, None));

        // Leave arms grace delay; brief re-entry cancels it with zero jump.
        ah.begin_hide_delay(t_done, AUTOHIDE_GRACE_MS);
        assert_eq!(ah.phase, AutohidePhase::HideDelay);
        assert!(!ah.advance(t_done + Duration::from_millis(120), true, false));
        ah.begin_show(t_done + Duration::from_millis(150));
        assert_eq!((ah.phase, ah.progress), (AutohidePhase::Shown, 1.0));

        // Letting grace expire smoothly animates to Hidden.
        let t_leave2 = t_done + Duration::from_millis(200);
        ah.begin_hide_delay(t_leave2, AUTOHIDE_GRACE_MS);
        let t_exp = t_leave2 + Duration::from_millis(AUTOHIDE_GRACE_MS + 5);
        assert!(ah.advance(t_exp, true, false) && ah.phase == AutohidePhase::Hiding);
        assert!(ah.advance(t_exp + Duration::from_millis(AUTOHIDE_ANIM_MS + 10), true, false));
        assert_eq!((ah.phase, ah.progress), (AutohidePhase::Hidden, 0.0));
    }

    #[test]
    fn test_autohide_input_region_covers_full_surface_preventing_edge_strobe() {
        let mut fl = BesTaskbarState::default_floating_bar();
        fl.auto_hide = true;
        let dim_shown = compute_panel_dimensions_full(&fl, 1280, 800, true, false, 2, 0, false);
        assert_eq!(panel_input_region_for(&fl, dim_shown, false), None);

        let mut dock = fl;
        dock.mode = BES_MODE_DOCK;
        let dim_dock = compute_panel_dimensions_full(&dock, 1280, 800, true, false, 2, 0, false);
        assert_eq!(panel_input_region_for(&dock, dim_dock, false), None);

        fl.auto_hide = false;
        let dim_vis = compute_panel_dimensions_full(&fl, 1280, 800, false, false, 2, 0, false);
        assert_eq!(
            panel_input_region_for(&fl, dim_vis, false),
            Some((dim_vis.px, dim_vis.py, dim_vis.dw, dim_vis.ph))
        );
    }
}
