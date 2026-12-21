//! Pure-Rust Cairo rendering for Desktop Icons, Top-Right Dock Tray, Taskbar/Dock,
//! Rollout Start Menu, and Dynamic Rollout Context Menus.

mod common;
mod ctx_menu;
mod desktop_overlay;
mod desktop_tiles;
mod panel;
mod panel_chrome;
mod panel_windows;
pub(crate) mod panel_workspaces;
mod rollout_menu;
mod rollout_panes;
mod spotlight_render;
#[cfg(test)]
mod tests;
mod tray_cluster;
pub(crate) mod tray_glyphs;

pub use ctx_menu::{
    render_desktop_ctx_menu_surface, render_dynamic_ctx_menu_surface, rollout_menu_palette,
    RolloutMenuPalette,
};
pub use desktop_overlay::{blit_clean_bg_to_context, draw_desktop_overlays};
pub use desktop_tiles::{
    render_drag_icon_surface, DRAG_ICON_H, DRAG_ICON_PAD, DRAG_ICON_W,
};
pub use panel::{render_panel_buffer, PanelRenderLayout, PanelWindowRect};
pub use panel_workspaces::{
    hit_test_workspace_pill, occupied_workspace_mask, point_in_rect, step_workspace_index,
    WorkspacePillRect,
};
pub use rollout_menu::render_rollout_menu_surface;
pub use spotlight_render::render_spotlight_surface;
pub use tray_cluster::{draw_lock_button_squircle, draw_power_button_squircle};
