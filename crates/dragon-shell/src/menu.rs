//! Rollout Start Menu geometry, category/search hit testing, item row layout,
//! and generalized BesOS Rollout Context Menu layout & builders.

mod context;
mod ctx_builders;
mod start_menu;
#[cfg(test)]
mod tests;

pub use context::{
    compute_ctx_menu_layout, compute_desktop_ctx_menu_origin, compute_dynamic_ctx_origin,
    compute_submenu_origin, hit_test_ctx_layout, hit_test_desktop_ctx_menu, CtxAction,
    CtxMenuItem, CtxMenuLayout, CTX_HIT_APPEARANCE, CTX_HIT_DISPLAY, CTX_HIT_NONE, CTX_MENU_H,
    CTX_MENU_W, CTX_PAD_X, CTX_PAD_Y, CTX_ROW_GAP, CTX_ROW_H, DYN_CTX_PAD_X, DYN_CTX_PAD_Y,
    DYN_CTX_ROW_GAP, DYN_CTX_ROW_H, DYN_CTX_SEP_H, DYN_CTX_W, DYN_SUB_W,
};
pub use ctx_builders::{
    build_desktop_bg_ctx_items, build_desktop_item_ctx_items, build_open_with_submenu_items,
    build_start_menu_app_ctx_items, build_taskbar_ctx_items,
};
pub use start_menu::{
    apply_rollout_menu_nav, hit_test_rollout_menu, MenuFocusPane, MenuNavOutcome, BOTTOM_BTN_H,
    BOTTOM_BTN_Y, CAT_H, CAT_START_Y, CAT_STEP_Y, FOOTER_Y, HIT_CAT_BASE, HIT_LOCK_SCREEN,
    HIT_NONE, HIT_OPEN_BES_STORE, HIT_POWER, HIT_SEARCH_BOX, HIT_SEARCH_CLEAR, LEFT_PANE_W,
    LIST_START_Y, LOCK_BTN_W, LOCK_BTN_X, MAX_VISIBLE_ROWS, MENU_H, MENU_RADIUS, MENU_W,
    POWER_BTN_W, POWER_BTN_X, ROW_H, ROW_STEP_Y, SEARCH_CLEAR_X, SEARCH_H, SEARCH_W, SEARCH_X,
    SEARCH_Y,
};
