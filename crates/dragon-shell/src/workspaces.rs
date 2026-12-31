//! Pure-Rust Cairo rendering, layout, and interaction for the BesOS Workspace OSD,
//! interactive 2×2 Workspace Miniatures Overview (`Ctrl+Alt+Up`), and `Alt+Tab` Window Switcher.

mod draw;
mod osd;
mod overview_layout;
mod overview_render;
mod overview_windows;
mod switcher;
#[cfg(test)]
mod tests;

pub use osd::{
    compute_osd_anim_state, render_workspace_osd_surface, OsAnimSample, WS_OSD_FADE_END_MS,
    WS_OSD_H, WS_OSD_HOLD_MS, WS_OSD_SLIDE_MS, WS_OSD_W,
};
pub use overview_layout::{
    begin_overview_drag, compute_drag_ghost_rect, compute_overview_layout,
    compute_window_miniature_rects, find_window_miniature_at, finish_overview_drag,
    hit_test_overview, hit_test_workspace_card, resolve_drop_target_workspace,
    step_overview_selection, update_overview_drag, MiniWindowRect, OverviewDragState,
    OverviewDropOutcome, OverviewHit, OverviewKeyOutcome, WorkspaceCardRect,
    OVERVIEW_DRAG_THRESHOLD_PX, WS_OV_ANIM_MS,
};
pub use overview_render::render_workspace_overview_surface;
pub use switcher::{
    compute_switcher_layout, hit_test_switcher, render_window_switcher_surface, SwitcherItemRect,
    SwitcherLayout, SW_CARD_GAP, SW_CARD_H, SW_CARD_W, SW_HUD_H, SW_MAX_VISIBLE,
};
