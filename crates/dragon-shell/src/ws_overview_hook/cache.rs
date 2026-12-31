//! Workspace Overview state container and pre-scaled wallpaper thumbnail surface cache.

use crate::state::ShellHookState;
use crate::wl_call::BesShmBuf;
use crate::workspaces::{OverviewDragState, OverviewHit};
use dragon_common::cairo::{CAIRO_FORMAT_ARGB32, CAIRO_OPERATOR_SOURCE, CAIRO_STATUS_SUCCESS};
use std::ffi::c_void;
use std::time::Instant;

/// Encapsulates all Workspace Miniatures Overview Wayland, caching, and drag-and-drop state.
pub(crate) struct WsOverviewState {
    pub(crate) surface: *mut c_void,
    pub(crate) subsurface: *mut c_void,
    pub(crate) shm: [BesShmBuf; 2],
    pub(crate) buf_idx: usize,
    pub(crate) open: bool,
    pub(crate) closed_by_leave_at: Option<Instant>,
    pub(crate) start: Option<Instant>,
    pub(crate) selected: usize,
    pub(crate) hover: OverviewHit,
    pub(crate) drag: Option<OverviewDragState>,
    pub(crate) last_drag_repaint: Option<Instant>,
    pub(crate) drag_dirty: bool,
    /// Optimistically moved `(dsurf_id, target_workspace, sent_at)` preserved against stale WM
    /// snapshots until the compositor confirms the move (or 450ms elapses).
    pub(crate) pending_move: Option<(usize, usize, Instant)>,
    pub(crate) last_pos: Option<(i32, i32)>,
    pub(crate) last_size: (i32, i32),
    pub(crate) regions_set: bool,
    /// Cached pre-scaled wallpaper thumbnail surface so each of the 4 cards does a fast 1:1 blit.
    pub(crate) thumb_bg_surface: *mut c_void,
    pub(crate) thumb_bg_key: String,
}

impl WsOverviewState {
    pub(crate) const fn empty() -> Self {
        let null = std::ptr::null_mut();
        Self {
            surface: null,
            subsurface: null,
            shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            buf_idx: 0,
            open: false,
            closed_by_leave_at: None,
            start: None,
            selected: 0,
            hover: OverviewHit::Backdrop,
            drag: None,
            last_drag_repaint: None,
            drag_dirty: false,
            pending_move: None,
            last_pos: None,
            last_size: (0, 0),
            regions_set: false,
            thumb_bg_surface: null,
            thumb_bg_key: String::new(),
        }
    }
}

/// Ensures `st.ws_ov.thumb_bg_surface` holds a pre-scaled `(tw × th)` copy of `clean_bg_surface`
/// so all 4 workspace cards do a sub-millisecond 1:1 blit on every 60 FPS drag frame.
pub(super) unsafe fn ensure_overview_thumb_bg(
    st: &mut ShellHookState,
    tw: i32,
    th: i32,
) -> *mut c_void {
    if st.clean_bg_surface.is_null() || tw <= 0 || th <= 0 {
        return std::ptr::null_mut();
    }
    let key = format!("{}|{}x{}", st.last_wallpaper_loaded, tw, th);
    if !st.ws_ov.thumb_bg_surface.is_null() && st.ws_ov.thumb_bg_key == key {
        return st.ws_ov.thumb_bg_surface;
    }
    let (
        Some(cs_create),
        Some(s_status),
        Some(s_destroy),
        Some(gw),
        Some(gh),
        Some(c_create),
        Some(c_destroy),
        Some(set_op),
        Some(scale),
        Some(set_surf),
        Some(paint),
    ) = (
        st.api.image_surface_create,
        st.api.surface_status,
        st.api.surface_destroy,
        st.api.image_surface_get_width,
        st.api.image_surface_get_height,
        st.api.create,
        st.api.destroy,
        st.api.set_operator,
        st.api.scale,
        st.api.set_source_surface,
        st.api.paint,
    )
    else {
        return std::ptr::null_mut();
    };
    let bw = gw(st.clean_bg_surface);
    let bh = gh(st.clean_bg_surface);
    if bw <= 0 || bh <= 0 {
        return std::ptr::null_mut();
    }
    if !st.ws_ov.thumb_bg_surface.is_null() {
        s_destroy(st.ws_ov.thumb_bg_surface);
        st.ws_ov.thumb_bg_surface = std::ptr::null_mut();
        st.ws_ov.thumb_bg_key.clear();
    }
    let surf = cs_create(CAIRO_FORMAT_ARGB32, tw, th);
    if surf.is_null() || s_status(surf) != CAIRO_STATUS_SUCCESS {
        if !surf.is_null() {
            s_destroy(surf);
        }
        return std::ptr::null_mut();
    }
    let cr = c_create(surf);
    if cr.is_null() {
        s_destroy(surf);
        return std::ptr::null_mut();
    }
    set_op(cr, CAIRO_OPERATOR_SOURCE);
    scale(cr, tw as f64 / bw as f64, th as f64 / bh as f64);
    set_surf(cr, st.clean_bg_surface, 0.0, 0.0);
    paint(cr);
    c_destroy(cr);
    if let Some(flush) = st.api.surface_flush {
        flush(surf);
    }
    st.ws_ov.thumb_bg_surface = surf;
    st.ws_ov.thumb_bg_key = key;
    surf
}
