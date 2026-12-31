//! Desktop configuration hot-reload, icon layout sync, and item activation/trash helpers.

use crate::config::{
    is_in_trash_region, is_live_iso, is_trash_non_empty, load_shell_configs, BesBackgroundState,
    BesThemeState,
};
use crate::desktop_bg::render_and_commit_bg;
use crate::desktop_drag::{
    desktop_positions_mtime, load_desktop_positions, save_desktop_positions,
};
use crate::desktop_items::{
    compute_desktop_items_with_positions, user_desktop_dir, DesktopItem, DesktopItemKind,
};
use crate::start_menu_hook::{create_focus_toplevel, destroy_focus_toplevel};
use crate::state::{ShellHookState, FORCE_RELOAD};
use dragon_common::desktop_actions::{
    load_pinned_apps, move_path_to_trash, pinned_apps_path, resolve_default_app_for_path,
};
use dragon_common::icon_color::load_aronnax_icon_color_if_stamp_changed;
use dragon_common::process::spawn_detached;
use std::path::Path;
use std::sync::atomic::Ordering;

pub(crate) unsafe fn reload_pinned_apps_if_needed(st: &mut ShellHookState, force: bool) {
    let p = pinned_apps_path();
    let mt = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
    if force || st.pinned_apps.is_empty() || mt != st.last_pinned_mtime {
        st.last_pinned_mtime = mt;
        st.pinned_apps = load_pinned_apps();
    }
}

pub(crate) unsafe fn reload_config_state(st: &mut ShellHookState) {
    let force = FORCE_RELOAD.swap(false, Ordering::AcqRel);
    if force {
        st.menu_cache.invalidate();
    }
    reload_pinned_apps_if_needed(st, force);
    if let Some(ic) =
        load_aronnax_icon_color_if_stamp_changed(force, &mut st.last_icon_color_stamp)
    {
        st.icon_color = ic;
    }
    if let Some((theme, background, taskbar)) = load_shell_configs(
        force,
        &mut st.last_theme_stamp,
        &mut st.last_bg_stamp,
        &mut st.last_taskbar_stamp,
    ) {
        st.wp_api.set_active_accent(theme.accent_color, theme.is_dark);
        st.theme = Some(theme);
        st.bg_luma = background.color.luma();
        st.background = Some(background);
        st.taskbar = taskbar;
        st.last_bg_sig_poll_at = None;
    } else {
        if st.theme.is_none() {
            let def = BesThemeState::light_default();
            st.wp_api.set_active_accent(def.accent_color, def.is_dark);
            st.theme = Some(def);
        }
        if st.background.is_none() {
            let bg = BesBackgroundState::dark_default();
            st.bg_luma = bg.color.luma();
            st.background = Some(bg);
        }
    }
}

pub(crate) unsafe fn sync_desktop_positions(st: &mut ShellHookState) {
    let mt = desktop_positions_mtime();
    if !st.desktop_positions_loaded || mt != st.last_positions_mtime {
        st.desktop_positions_loaded = true;
        st.last_positions_mtime = mt;
        st.desktop_positions = load_desktop_positions();
    }
}

pub(crate) unsafe fn remove_desktop_pos_and_clear_sel(st: &mut ShellHookState, item_id: &str) {
    if st.desktop_positions.remove(item_id) {
        let _ = save_desktop_positions(&st.desktop_positions);
        st.last_positions_mtime = desktop_positions_mtime();
    }
    st.selected_desktop_id = None;
    st.desktop_click.reset();
    release_desktop_kbd_focus(st);
}

pub(crate) unsafe fn refresh_desktop_items(st: &mut ShellHookState) {
    sync_desktop_positions(st);
    if let Some((ref moved_id, ref moved_path)) = st.last_dragged_out_id {
        if !moved_path.exists() && moved_path.symlink_metadata().is_err() {
            let id_to_prune = moved_id.clone();
            st.last_dragged_out_id = None;
            if st.desktop_positions.remove(&id_to_prune) {
                let _ = save_desktop_positions(&st.desktop_positions);
                st.last_positions_mtime = desktop_positions_mtime();
            }
        }
    }
    let dir = user_desktop_dir();
    st.desktop_items = compute_desktop_items_with_positions(
        &st.taskbar,
        st.desktop_w,
        st.desktop_h,
        is_live_iso(),
        is_trash_non_empty(),
        &dir,
        &st.desktop_positions,
    );
    if let Some(ref sel) = st.selected_desktop_id {
        if !st.desktop_items.iter().any(|it| &it.id == sel) {
            st.selected_desktop_id = None;
            release_desktop_kbd_focus(st);
        }
    }
}

pub(crate) fn point_hits_trash_item(st: &ShellHookState, x: i32, y: i32) -> bool {
    if let Some(trash) = st
        .desktop_items
        .iter()
        .find(|it| it.kind == DesktopItemKind::Trash)
    {
        let fx = x as f64;
        let fy = y as f64;
        return fx >= trash.x - 12.0
            && fx <= trash.x + trash.w + 12.0
            && fy >= trash.y - 12.0
            && fy <= trash.y + trash.h + 12.0;
    }
    is_in_trash_region(&st.taskbar, st.desktop_w, st.desktop_h, x, y)
}

pub(crate) unsafe fn ensure_desktop_kbd_focus(st: &mut ShellHookState) {
    if !st.menu_open && !st.ctx_menu_open && !st.ws_ov.open && st.focus_surface.is_null() {
        create_focus_toplevel(st);
    }
}

pub(crate) unsafe fn release_desktop_kbd_focus(st: &mut ShellHookState) {
    if !st.menu_open && !st.ctx_menu_open && !st.ws_ov.open {
        destroy_focus_toplevel(st);
    }
}

pub(crate) unsafe fn trash_desktop_item(st: &mut ShellHookState, item: &DesktopItem) -> bool {
    let Some(path) = item.backing_path() else {
        return false;
    };
    if move_path_to_trash(path).is_err() {
        return false;
    }
    st.desktop_drag = None;
    remove_desktop_pos_and_clear_sel(st, &item.id);
    render_and_commit_bg(st);
    true
}

pub(crate) unsafe fn activate_desktop_item(item: &DesktopItem) {
    match &item.kind {
        DesktopItemKind::BuiltinApp { command, .. } => {
            spawn_detached(command, &[], None);
        }
        DesktopItemKind::DesktopLauncher { command, args, .. } => {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            spawn_detached(command, &refs, None);
        }
        DesktopItemKind::Directory { path } => {
            let p = path.to_string_lossy().into_owned();
            spawn_detached("/usr/local/bin/aronnax", &[p.as_str()], None);
        }
        DesktopItemKind::File { path } => {
            if let Some((prog, args)) = resolve_default_app_for_path(path) {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                spawn_detached(&prog, &refs, None);
            }
        }
        DesktopItemKind::Trash => {
            if Path::new("/usr/local/bin/aronnax").is_file() {
                spawn_detached("/usr/local/bin/aronnax", &["trash:///"], None);
            } else {
                spawn_detached("/usr/local/bin/bes-trash", &[], None);
            }
        }
    }
}
