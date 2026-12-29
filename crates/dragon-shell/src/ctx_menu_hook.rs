//! Generalized BesOS Right-Click Rollout Context Menu & cascading "Open With" submenu surfaces.

use crate::config::{get_desktop_reserved_margins, is_trash_non_empty};
use crate::desktop_bg::{refresh_desktop_items, reload_config_state, render_and_commit_bg};
use crate::desktop_items::{hit_test_desktop_items, user_desktop_dir, DesktopItemKind};
use crate::menu::{
    build_desktop_bg_ctx_items, build_desktop_item_ctx_items, build_open_with_submenu_items,
    compute_ctx_menu_layout, compute_dynamic_ctx_origin, compute_submenu_origin, CtxAction,
    CtxMenuItem, CTX_HIT_NONE, DYN_CTX_W, DYN_SUB_W,
};
use crate::panel_autohide::{autohide_on_overlay_closed, autohide_pin_open};
use crate::panel_sync::{commit_panel_parent, panel_screen_origin};
use crate::render::render_dynamic_ctx_menu_surface;
use crate::start_menu_hook::{close_start_menu, create_focus_toplevel, destroy_focus_toplevel};
use crate::state::{state_ptr, InternalCairoGuard, ShellHookState, BES_REAL_MARSHAL_FLAGS};
use crate::wl_call::{
    acquire_double_shm, mf0, mf1, mf2, mf3, proxy_ver, surface_apply_regions,
    surface_attach_damage_commit, surface_detach_and_commit,
};
use dragon_common::desktop_actions::{is_app_pinned, read_file_clipboard};
use std::ffi::c_void;
use std::path::Path;

pub(crate) unsafe fn commit_ctx_parent(st: &ShellHookState) {
    if st.ctx_parent_is_panel {
        commit_panel_parent(st);
    } else if !st.bg_surface.is_null() && !BES_REAL_MARSHAL_FLAGS.is_null() {
        let bver = proxy_ver(st, st.bg_surface);
        mf0(st.bg_surface, 6 /* commit */, std::ptr::null(), bver, 0);
    }
}

pub(crate) unsafe fn render_and_commit_ctx_submenu(st: &mut ShellHookState) {
    if !st.ctx_sub_open || st.ctx_sub_surface.is_null() || BES_REAL_MARSHAL_FLAGS.is_null() {
        return;
    }
    let w = st.ctx_sub_layout.width;
    let h = st.ctx_sub_layout.height;
    let Some((buf_proxy, map, stride)) = acquire_double_shm(
        &st.wl,
        st.bes_shm,
        &mut st.ctx_sub_shm,
        &mut st.ctx_sub_buf_idx,
        w,
        h,
    ) else {
        return;
    };

    let _cairo_guard = InternalCairoGuard::enter();
    let theme = st.ensure_theme().clone();
    let icon_color = st.icon_color;
    render_dynamic_ctx_menu_surface(
        &st.api,
        &mut st.wp_api,
        map,
        stride,
        &theme,
        icon_color,
        &st.ctx_sub_layout,
        &st.ctx_sub_items,
        1.0,
        false,
        st.ctx_sub_hover_idx,
        None,
    );

    surface_apply_regions(st, st.ctx_sub_surface, None, Some((0, 0, w, h)));
    surface_attach_damage_commit(st, st.ctx_sub_surface, buf_proxy, w, h);
}

pub(crate) unsafe fn close_ctx_submenu(st: &mut ShellHookState) {
    if !st.ctx_sub_open {
        return;
    }
    st.ctx_sub_open = false;
    st.ctx_sub_items.clear();
    st.ctx_sub_hover_idx = CTX_HIT_NONE;
    st.ctx_sub_anchor_row = None;
    if !st.ctx_sub_surface.is_null() && !BES_REAL_MARSHAL_FLAGS.is_null() {
        surface_detach_and_commit(st, st.ctx_sub_surface);
        commit_ctx_parent(st);
    }
}

pub(crate) unsafe fn open_ctx_submenu(st: &mut ShellHookState, anchor_row: usize, target_path: &Path) {
    let items = build_open_with_submenu_items(target_path);
    if items.is_empty() {
        close_ctx_submenu(st);
        return;
    }
    let parent_surf = if st.ctx_parent_is_panel {
        st.panel_surface
    } else {
        st.bg_surface
    };
    if st.bes_compositor.is_null()
        || st.bes_subcompositor.is_null()
        || parent_surf.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
        || st.wl.iface_surface.is_null()
        || st.wl.iface_subsurface.is_null()
    {
        return;
    }

    if st.ctx_sub_surface.is_null() {
        st.ctx_sub_surface = mf1(
            st.bes_compositor,
            0, /* create_surface */
            st.wl.iface_surface,
            proxy_ver(st, st.bes_compositor).min(4),
            0,
            std::ptr::null::<c_void>(),
        );
        if st.ctx_sub_surface.is_null() {
            return;
        }
        st.ctx_sub_subsurface = mf3(
            st.bes_subcompositor,
            1, /* get_subsurface */
            st.wl.iface_subsurface,
            1,
            0,
            std::ptr::null::<c_void>(),
            st.ctx_sub_surface,
            parent_surf,
        );
        if st.ctx_sub_subsurface.is_null() {
            if let Some(d) = st.wl.proxy_destroy {
                d(st.ctx_sub_surface);
            }
            st.ctx_sub_surface = std::ptr::null_mut();
            return;
        }
        mf0(st.ctx_sub_subsurface, 5 /* set_desync */, std::ptr::null(), 1, 0);
    }

    if !st.ctx_surface.is_null() {
        mf1(st.ctx_sub_subsurface, 2 /* place_above */, std::ptr::null(), 1, 0, st.ctx_surface);
    }

    let layout = compute_ctx_menu_layout(&items, DYN_SUB_W);
    let anchor_y = st.ctx_layout.row_rects.get(anchor_row).map(|&(ry, _)| ry).unwrap_or(0);
    let (sx, sy) = compute_submenu_origin(
        st.ctx_screen_x,
        st.ctx_screen_y,
        st.ctx_layout.width,
        anchor_y,
        layout.width,
        layout.height,
        st.desktop_w,
        st.desktop_h,
    );
    let (rel_x, rel_y) = if st.ctx_parent_is_panel {
        let (px, py) = panel_screen_origin(st);
        (sx - px, sy - py)
    } else {
        (sx, sy)
    };
    mf2(st.ctx_sub_subsurface, 1 /* set_position */, std::ptr::null(), 1, 0, rel_x, rel_y);

    st.ctx_sub_items = items;
    st.ctx_sub_layout = layout;
    st.ctx_sub_open = true;
    st.ctx_sub_hover_idx = CTX_HIT_NONE;
    st.ctx_sub_anchor_row = Some(anchor_row);
    render_and_commit_ctx_submenu(st);
    commit_ctx_parent(st);
}

pub(crate) unsafe fn sync_ctx_hover_submenu(st: &mut ShellHookState, nh: i32) {
    if nh >= 0 {
        if let Some(item) = st.ctx_items.get(nh as usize).cloned() {
            if let CtxAction::OpenWithSubmenu(ref target_path) = item.action {
                if !st.ctx_sub_open || st.ctx_sub_anchor_row != Some(nh as usize) {
                    open_ctx_submenu(st, nh as usize, target_path);
                }
            } else if st.ctx_sub_open {
                close_ctx_submenu(st);
            }
        }
    }
}

pub(crate) unsafe fn render_and_commit_desktop_ctx_menu(st: &mut ShellHookState) {
    if !st.ctx_menu_open || st.ctx_surface.is_null() || BES_REAL_MARSHAL_FLAGS.is_null() {
        return;
    }
    let w = st.ctx_layout.width;
    let h = st.ctx_layout.height;
    let Some((buf_proxy, map, stride)) =
        acquire_double_shm(&st.wl, st.bes_shm, &mut st.ctx_shm, &mut st.ctx_buf_idx, w, h)
    else {
        return;
    };

    let _cairo_guard = InternalCairoGuard::enter();
    let theme = st.ensure_theme().clone();
    let icon_color = st.icon_color;
    render_dynamic_ctx_menu_surface(
        &st.api,
        &mut st.wp_api,
        map,
        stride,
        &theme,
        icon_color,
        &st.ctx_layout,
        &st.ctx_items,
        st.ctx_roll_progress,
        st.ctx_roll_upward,
        st.ctx_hover_idx,
        st.ctx_kbd_row,
    );

    surface_apply_regions(st, st.ctx_surface, None, Some((0, 0, w, h)));
    surface_attach_damage_commit(st, st.ctx_surface, buf_proxy, w, h);
}

pub(crate) unsafe fn close_desktop_ctx_menu(st: &mut ShellHookState) {
    close_ctx_submenu(st);
    if !st.ctx_menu_open && !st.ctx_animating {
        return;
    }
    st.ctx_menu_open = false;
    st.ctx_keep_start_menu = false;
    st.ctx_animating = false;
    st.ctx_hover_idx = CTX_HIT_NONE;
    st.ctx_kbd_row = None;
    st.ctx_items.clear();
    if !st.menu_open && st.selected_desktop_id.is_none() {
        destroy_focus_toplevel(st);
    }
    surface_detach_and_commit(st, st.ctx_surface);
    autohide_on_overlay_closed(st);
    commit_ctx_parent(st);
}

unsafe extern "C" fn on_ctx_frame_done(_data: *mut c_void, cb: *mut c_void, _cb_data: u32) {
    let st = &mut *state_ptr();
    if !cb.is_null() {
        if let Some(d) = st.wl.proxy_destroy {
            d(cb);
        }
    }
    if !st.ctx_menu_open || !st.ctx_animating {
        return;
    }
    st.ctx_roll_progress += 0.25;
    if st.ctx_roll_progress >= 1.0 {
        st.ctx_roll_progress = 1.0;
        st.ctx_animating = false;
        render_and_commit_desktop_ctx_menu(st);
        return;
    }
    if !st.wl.iface_callback.is_null() && !st.ctx_surface.is_null() {
        let next_cb = mf1(
            st.ctx_surface,
            3, /* frame */
            st.wl.iface_callback,
            1,
            0,
            std::ptr::null::<c_void>(),
        );
        if !next_cb.is_null() {
            if let Some(add) = st.wl.add_listener {
                add(next_cb, st.ctx_frame_cb_listener.as_mut_ptr(), std::ptr::null_mut());
            }
        }
    }
    render_and_commit_desktop_ctx_menu(st);
}

pub(crate) unsafe fn open_ctx_menu_with_items(
    st: &mut ShellHookState,
    screen_x: i32,
    screen_y: i32,
    items: Vec<CtxMenuItem>,
    keep_start_menu: bool,
    respect_panel_margins: bool,
) {
    if items.is_empty() {
        return;
    }
    close_ctx_submenu(st);
    if !keep_start_menu && st.menu_open {
        close_start_menu(st);
    }
    reload_config_state(st);

    let use_panel_parent = !st.panel_surface.is_null();
    let parent_surf = if use_panel_parent { st.panel_surface } else { st.bg_surface };

    if st.bes_compositor.is_null()
        || st.bes_subcompositor.is_null()
        || parent_surf.is_null()
        || BES_REAL_MARSHAL_FLAGS.is_null()
        || st.wl.iface_surface.is_null()
        || st.wl.iface_subsurface.is_null()
    {
        return;
    }

    if st.ctx_surface.is_null() {
        st.ctx_surface = mf1(
            st.bes_compositor,
            0, /* create_surface */
            st.wl.iface_surface,
            proxy_ver(st, st.bes_compositor).min(4),
            0,
            std::ptr::null::<c_void>(),
        );
        if st.ctx_surface.is_null() {
            return;
        }
        st.ctx_subsurface = mf3(
            st.bes_subcompositor,
            1, /* get_subsurface */
            st.wl.iface_subsurface,
            1,
            0,
            std::ptr::null::<c_void>(),
            st.ctx_surface,
            parent_surf,
        );
        if st.ctx_subsurface.is_null() {
            if let Some(d) = st.wl.proxy_destroy {
                d(st.ctx_surface);
            }
            st.ctx_surface = std::ptr::null_mut();
            return;
        }
        st.ctx_parent_is_panel = use_panel_parent;
        mf0(st.ctx_subsurface, 5 /* set_desync */, std::ptr::null(), 1, 0);
    }

    let sibling_below = if st.ctx_parent_is_panel && !st.menu_surface.is_null() {
        st.menu_surface
    } else if st.ctx_parent_is_panel {
        st.panel_surface
    } else {
        st.bg_surface
    };
    mf1(st.ctx_subsurface, 2 /* place_above */, std::ptr::null(), 1, 0, sibling_below);

    if !respect_panel_margins && st.pointer_on_panel {
        autohide_pin_open(st);
    }
    let layout = compute_ctx_menu_layout(&items, DYN_CTX_W);
    let margins = if respect_panel_margins {
        get_desktop_reserved_margins(&st.taskbar)
    } else {
        (0, 0, 0, 0)
    };
    let (mx, my, roll_upward) = compute_dynamic_ctx_origin(
        screen_x, screen_y, layout.width, layout.height, st.desktop_w, st.desktop_h, margins,
    );
    let (rel_x, rel_y) = if st.ctx_parent_is_panel {
        let (px, py) = panel_screen_origin(st);
        (mx - px, my - py)
    } else {
        (mx, my)
    };
    mf2(st.ctx_subsurface, 1 /* set_position */, std::ptr::null(), 1, 0, rel_x, rel_y);

    st.ctx_items = items;
    st.ctx_layout = layout;
    st.ctx_screen_x = mx;
    st.ctx_screen_y = my;
    st.ctx_menu_open = true;
    st.ctx_keep_start_menu = keep_start_menu;
    st.ctx_roll_upward = roll_upward;
    st.ctx_roll_progress = 0.25;
    st.ctx_animating = true;
    st.ctx_hover_idx = CTX_HIT_NONE;
    st.ctx_kbd_row = None;
    st.ctx_frame_cb_listener[0] = on_ctx_frame_done as *mut c_void;

    if st.focus_surface.is_null() {
        create_focus_toplevel(st);
    }

    if !st.wl.iface_callback.is_null() {
        let cb = mf1(
            st.ctx_surface,
            3, /* frame */
            st.wl.iface_callback,
            1,
            0,
            std::ptr::null::<c_void>(),
        );
        if !cb.is_null() {
            if let Some(add) = st.wl.add_listener {
                add(cb, st.ctx_frame_cb_listener.as_mut_ptr(), std::ptr::null_mut());
            }
        }
    }

    render_and_commit_desktop_ctx_menu(st);
    commit_ctx_parent(st);
}

pub(crate) unsafe fn open_desktop_ctx_menu(st: &mut ShellHookState, click_x: i32, click_y: i32) {
    refresh_desktop_items(st);
    let desktop_dir = user_desktop_dir();
    let has_clip = read_file_clipboard().is_some();
    if let Some(idx) = hit_test_desktop_items(&st.desktop_items, click_x, click_y) {
        let item = st.desktop_items[idx].clone();
        st.selected_desktop_id = Some(item.id.clone());
        st.desktop_click.reset();
        render_and_commit_bg(st);
        let builtin_pinned = match &item.kind {
            DesktopItemKind::BuiltinApp { app_id, .. } => is_app_pinned(app_id),
            _ => false,
        };
        let items = build_desktop_item_ctx_items(
            &item,
            &desktop_dir,
            has_clip,
            is_trash_non_empty(),
            builtin_pinned,
        );
        open_ctx_menu_with_items(st, click_x, click_y, items, false, true);
    } else {
        if st.selected_desktop_id.is_some() {
            st.selected_desktop_id = None;
            render_and_commit_bg(st);
        }
        st.desktop_click.reset();
        let items = build_desktop_bg_ctx_items(&desktop_dir, has_clip);
        open_ctx_menu_with_items(st, click_x, click_y, items, false, true);
    }
}
