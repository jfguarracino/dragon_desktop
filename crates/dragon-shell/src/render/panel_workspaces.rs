//! Morphing workspace pill indicators (`[ ━━ • • • ]`) rendered on the Dragon panel.
//!
//! Draws an elongated accent capsule for the active workspace and compact circular dots
//! for inactive workspaces (brighter when occupied), plus comfortable click/scroll hit targets.

use crate::config::{BesTaskbarState, BesThemeState, PanelDimensions};
use dragon_common::cairo::CairoApi;
use dragon_common::config::Rgb;
use dragon_common::window_layout::WorkspaceStateSnapshot;
use std::ffi::c_void;

/// Bounding box `(x0, y0, x1, y1)` in panel-local logical coordinates.
pub type RectF = (f64, f64, f64, f64);

/// Hit-test rectangle for a single workspace pill `(workspace_idx, x0, y0, x1, y1)`.
pub type WorkspacePillRect = (usize, f64, f64, f64, f64);

/// Hit-test layout returned by [`draw_workspace_pills`].
#[derive(Default)]
pub(super) struct WorkspacePillLayout {
    pub(super) pills: Vec<WorkspacePillRect>,
    pub(super) strip: Option<RectF>,
}

/// Panel-local workspace pill hit-testing, hover, and scroll-wheel accumulator state.
#[derive(Default)]
pub(crate) struct WorkspacePillState {
    pub(crate) rects: Vec<WorkspacePillRect>,
    pub(crate) strip_rect: Option<RectF>,
    pub(crate) hover_ws: Option<usize>,
    pub(crate) scroll_accum: i32,
}

impl WorkspacePillState {
    pub(crate) const fn empty() -> Self {
        Self {
            rects: Vec::new(),
            strip_rect: None,
            hover_ws: None,
            scroll_accum: 0,
        }
    }
}

/// Returns a bitmask where bit `i` is set iff workspace `i` contains at least one window.
pub fn occupied_workspace_mask(snap: &WorkspaceStateSnapshot) -> u32 {
    let mut mask = 0u32;
    for w in &snap.windows {
        if w.workspace < 32 {
            mask |= 1u32 << w.workspace;
        }
    }
    mask
}

/// Hit-tests panel-local coordinates `(x, y)` against rendered workspace pill rectangles.
#[inline]
pub fn hit_test_workspace_pill(rects: &[WorkspacePillRect], x: i32, y: i32) -> Option<usize> {
    let (fx, fy) = (x as f64, y as f64);
    for &(ws_idx, x0, y0, x1, y1) in rects {
        if fx >= x0 && fx <= x1 && fy >= y0 && fy <= y1 {
            return Some(ws_idx);
        }
    }
    None
}

/// Returns `true` if panel-local `(x, y)` lies inside an optional bounding rectangle.
#[inline]
pub fn point_in_rect(rect: Option<(f64, f64, f64, f64)>, x: i32, y: i32) -> bool {
    rect.is_some_and(|(x0, y0, x1, y1)| {
        let (fx, fy) = (x as f64, y as f64);
        fx >= x0 && fx <= x1 && fy >= y0 && fy <= y1
    })
}

/// Steps `current` workspace index by `delta` (`-1` or `+1`), clamped to `0..num_workspaces`.
#[inline]
pub fn step_workspace_index(current: usize, num_workspaces: usize, delta: i32) -> usize {
    let max_idx = num_workspaces.max(1) - 1;
    if delta < 0 {
        current.saturating_sub(delta.unsigned_abs() as usize)
    } else {
        (current + delta as usize).min(max_idx)
    }
}

/// Renders the morphing `[ ━━ • • • ]` workspace pills beside the Start button and returns
/// per-workspace hit rectangles plus the overall pill-track bounding box for scroll switching.
///
/// # Safety
/// `cr` must be a valid, non-null `cairo_t*` pointer.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_workspace_pills(
    api: &CairoApi,
    cr: *mut c_void,
    dim: PanelDimensions,
    theme: &BesThemeState,
    fg: Rgb,
    taskbar: &BesTaskbarState,
    horiz: bool,
    start_slot_rect: RectF,
    ws_state: &WorkspaceStateSnapshot,
    hover_ws: Option<usize>,
) -> WorkspacePillLayout {
    let num = ws_state.num_workspaces.clamp(1, 8);
    if num < 2 || !taskbar.is_bar_mode() {
        return WorkspacePillLayout::default();
    }

    let s = taskbar.scale;
    let active_ws = ws_state.current_workspace.min(num - 1);
    let occupied = occupied_workspace_mask(ws_state);

    let active_len = 22.0 * s;
    let dot_sz = 7.0 * s;
    let gap = 6.0 * s;
    let pad = 8.0 * s;
    let strip_len = pad * 2.0 + active_len + ((num - 1) as f64) * (dot_sz + gap);
    let track_thick = (24.0 * s).min(if horiz { dim.dh } else { dim.dw } as f64 - 8.0 * s).max(18.0);
    let (sx0, sy0, sw0, sh0) = start_slot_rect;

    let (tx, ty, tw, th) = if horiz {
        (
            sx0 + sw0 + 6.0 * s,
            dim.py as f64 + (dim.dh as f64 - track_thick) * 0.5,
            strip_len,
            track_thick,
        )
    } else {
        (
            dim.px as f64 + (dim.dw as f64 - track_thick) * 0.5,
            sy0 + sh0 + 6.0 * s,
            track_thick,
            strip_len,
        )
    };

    let strip_rect = (tx, ty, tx + tw, ty + th);
    let (Some(rgba), Some(fill)) = (api.set_source_rgba, api.fill) else {
        return WorkspacePillLayout { pills: Vec::new(), strip: Some(strip_rect) };
    };

    // Soft pill container track (zero heavy outlines)
    let track_alpha = if hover_ws.is_some() { 0.10 } else { 0.055 };
    rgba(cr, fg.r, fg.g, fg.b, track_alpha);
    api.rounded_rect_path(cr, tx, ty, tw, th, track_thick * 0.5);
    fill(cr);

    let mut rects = Vec::with_capacity(num);
    let mut cursor = if horiz { tx + pad } else { ty + pad };
    let half_gap = gap * 0.5;

    for i in 0..num {
        let is_active = i == active_ws;
        let is_hovered = hover_ws == Some(i);
        let is_occupied = (occupied & (1u32 << i)) != 0;
        let pill_len = if is_active { active_len } else { dot_sz };

        if is_active {
            rgba(cr, theme.accent.r, theme.accent.g, theme.accent.b, 0.98);
        } else if is_occupied {
            rgba(
                cr,
                theme.accent.r,
                theme.accent.g,
                theme.accent.b,
                if is_hovered { 0.82 } else { 0.52 },
            );
        } else {
            rgba(cr, fg.r, fg.g, fg.b, if is_hovered { 0.58 } else { 0.28 });
        }

        if horiz {
            let py = ty + (th - dot_sz) * 0.5;
            api.rounded_rect_path(cr, cursor, py, pill_len, dot_sz, dot_sz * 0.5);
            fill(cr);
            let x0 = if i == 0 { tx } else { cursor - half_gap };
            let x1 = if i + 1 == num { tx + tw } else { cursor + pill_len + half_gap };
            rects.push((i, x0, ty, x1, ty + th));
        } else {
            let px = tx + (tw - dot_sz) * 0.5;
            api.rounded_rect_path(cr, px, cursor, dot_sz, pill_len, dot_sz * 0.5);
            fill(cr);
            let y0 = if i == 0 { ty } else { cursor - half_gap };
            let y1 = if i + 1 == num { ty + th } else { cursor + pill_len + half_gap };
            rects.push((i, tx, y0, tx + tw, y1));
        }

        cursor += pill_len + gap;
    }

    WorkspacePillLayout {
        pills: rects,
        strip: Some(strip_rect),
    }
}
