//! Dynamic rollout context menu action dispatcher (`CtxAction` execution).

use crate::config::is_live_iso;
use crate::ctx_menu_hook::{close_desktop_ctx_menu, open_ctx_submenu};
use crate::desktop_bg::{
    activate_desktop_item, release_desktop_kbd_focus, reload_pinned_apps_if_needed,
    render_and_commit_bg, trash_desktop_item,
};
use crate::menu::CtxAction;
use crate::panel_sync::render_and_commit_panel;
use crate::start_menu_hook::{
    close_start_menu, refresh_menu_entries, render_and_commit_menu, trigger_start_menu_toggle,
};
use crate::state::ShellHookState;
use dragon_common::desktop_actions::{
    create_desktop_launcher, create_new_folder, create_new_text_file, duplicate_path,
    empty_user_trash, move_path_to_trash, paste_clipboard_into, toggle_pinned_app, unpin_app,
    write_file_clipboard, ClipboardOp,
};
use dragon_common::menu_catalog::{toggle_favourite, MenuAppEntry, MenuCatalogContext};
use dragon_common::process::{spawn_detached, spawn_detached_in_dir};
use dragon_common::window_layout::send_wm_command;

pub(crate) unsafe fn activate_ctx_action(st: &mut ShellHookState, action: CtxAction) {
    match action {
        CtxAction::OpenDesktopItem(id) => {
            close_desktop_ctx_menu(st);
            if let Some(item) = st.desktop_items.iter().find(|it| it.id == id).cloned() {
                activate_desktop_item(&item);
            }
        }
        CtxAction::OpenWithSubmenu(path) => {
            let row = st
                .ctx_items
                .iter()
                .position(|it| matches!(&it.action, CtxAction::OpenWithSubmenu(p) if p == &path))
                .unwrap_or(1);
            open_ctx_submenu(st, row, &path);
        }
        CtxAction::OpenWithApp {
            command,
            args,
            working_dir,
        } => {
            close_desktop_ctx_menu(st);
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            spawn_detached_in_dir(&command, &refs, None, working_dir.as_deref());
        }
        CtxAction::OpenApp { command, args } => {
            close_desktop_ctx_menu(st);
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            spawn_detached(&command, &refs, None);
        }
        CtxAction::CutPath(path) => {
            close_desktop_ctx_menu(st);
            let _ = write_file_clipboard(ClipboardOp::Cut, &[path]);
        }
        CtxAction::CopyPath(path) => {
            close_desktop_ctx_menu(st);
            let _ = write_file_clipboard(ClipboardOp::Copy, &[path]);
        }
        CtxAction::PasteInto(dest_dir) => {
            close_desktop_ctx_menu(st);
            let _ = paste_clipboard_into(&dest_dir);
            render_and_commit_bg(st);
        }
        CtxAction::DuplicatePath(path) => {
            close_desktop_ctx_menu(st);
            let _ = duplicate_path(&path);
            render_and_commit_bg(st);
        }
        CtxAction::MoveToTrash(path) => {
            close_desktop_ctx_menu(st);
            if let Some(matched) = st
                .desktop_items
                .iter()
                .find(|it| it.backing_path() == Some(path.as_path()))
                .cloned()
            {
                trash_desktop_item(st, &matched);
            } else {
                let _ = move_path_to_trash(&path);
                st.selected_desktop_id = None;
                release_desktop_kbd_focus(st);
                render_and_commit_bg(st);
            }
        }
        CtxAction::OpenTrash => {
            close_desktop_ctx_menu(st);
            spawn_detached("/usr/local/bin/bes-trash", &[], None);
        }
        CtxAction::EmptyTrash => {
            close_desktop_ctx_menu(st);
            let _ = empty_user_trash();
            render_and_commit_bg(st);
        }
        CtxAction::NewFolder(dir) => {
            close_desktop_ctx_menu(st);
            if let Ok(created) = create_new_folder(&dir) {
                st.selected_desktop_id = Some(format!("path:{}", created.display()));
            }
            render_and_commit_bg(st);
        }
        CtxAction::NewTextFile(dir) => {
            close_desktop_ctx_menu(st);
            if let Ok(created) = create_new_text_file(&dir) {
                st.selected_desktop_id = Some(format!("path:{}", created.display()));
            }
            render_and_commit_bg(st);
        }
        CtxAction::OpenInTerminal(dir) => {
            close_desktop_ctx_menu(st);
            spawn_detached_in_dir("/usr/local/bin/bes-terminal", &[], None, Some(&dir));
        }
        CtxAction::OpenInAronnax(dir) => {
            close_desktop_ctx_menu(st);
            let p = dir.to_string_lossy().into_owned();
            spawn_detached("/usr/local/bin/aronnax", &[p.as_str()], None);
        }
        CtxAction::FileProperties(path) => {
            close_desktop_ctx_menu(st);
            let p = path.to_string_lossy().into_owned();
            spawn_detached("/usr/local/bin/aronnax", &["--properties", p.as_str()], None);
        }
        CtxAction::OpenTaskbarSettings => {
            close_desktop_ctx_menu(st);
            spawn_detached("/usr/local/bin/bes-taskbar", &[], None);
        }
        CtxAction::OpenAppearance => {
            close_desktop_ctx_menu(st);
            spawn_detached("/usr/local/bin/bes-appearance", &[], None);
        }
        CtxAction::OpenDisplaySettings => {
            close_desktop_ctx_menu(st);
            spawn_detached("/usr/local/bin/bes-display", &[], None);
        }
        CtxAction::OpenSystemMonitor => {
            close_desktop_ctx_menu(st);
            spawn_detached("/usr/local/bin/bes-system-monitor", &[], None);
        }
        CtxAction::OpenStartMenu => {
            close_desktop_ctx_menu(st);
            trigger_start_menu_toggle(st);
        }
        CtxAction::PinOrUnpinMenuApp(entry) => {
            close_desktop_ctx_menu(st);
            let _ = toggle_pinned_app(&entry);
            reload_pinned_apps_if_needed(st, true);
            render_and_commit_panel(st);
        }
        CtxAction::PinOrUnpinBuiltinApp {
            app_id,
            title,
            command,
            icon_stem,
        } => {
            close_desktop_ctx_menu(st);
            let dummy = MenuAppEntry {
                app_id,
                title,
                subtitle: String::new(),
                command,
                args: Vec::new(),
                icon_stem,
                categories: Vec::new(),
                is_favourite: false,
                is_recent_file: false,
                live_only: false,
            };
            let _ = toggle_pinned_app(&dummy);
            reload_pinned_apps_if_needed(st, true);
            render_and_commit_panel(st);
        }
        CtxAction::UnpinTaskbarApp(app_id) => {
            close_desktop_ctx_menu(st);
            let _ = unpin_app(&app_id);
            reload_pinned_apps_if_needed(st, true);
            render_and_commit_panel(st);
        }
        CtxAction::CreateDesktopLauncher(entry) => {
            close_desktop_ctx_menu(st);
            let home = MenuCatalogContext::live_default().home_dir;
            if let Ok(created) = create_desktop_launcher(&home, &entry) {
                st.selected_desktop_id = Some(format!("path:{}", created.display()));
                render_and_commit_bg(st);
            }
        }
        CtxAction::ToggleFavourite(entry) => {
            close_desktop_ctx_menu(st);
            let ctx = MenuCatalogContext::live_default();
            let _ = toggle_favourite(&ctx, is_live_iso(), &entry.app_id);
            st.menu_cache.invalidate();
            if st.menu_open {
                refresh_menu_entries(st);
                render_and_commit_menu(st);
            }
        }
        CtxAction::AppProperties(app_id) => {
            close_desktop_ctx_menu(st);
            if st.menu_open {
                close_start_menu(st);
            }
            spawn_detached(
                "/usr/local/bin/bes-start-menu",
                &["--app-properties", app_id.as_str()],
                None,
            );
        }
        CtxAction::UninstallApp(app_id) => {
            close_desktop_ctx_menu(st);
            if st.menu_open {
                close_start_menu(st);
            }
            spawn_detached(
                "/usr/local/bin/bes-start-menu",
                &["--uninstall-app", app_id.as_str()],
                None,
            );
        }
        CtxAction::ToggleWindow(dsurf) => {
            close_desktop_ctx_menu(st);
            let _ = send_wm_command(&format!("toggle-window {}", dsurf));
        }
        CtxAction::CloseWindow(dsurf) => {
            close_desktop_ctx_menu(st);
            let _ = send_wm_command(&format!("close-window {}", dsurf));
        }
    }
}

pub(crate) unsafe fn activate_desktop_ctx_item(st: &mut ShellHookState, hit: i32) {
    if hit >= 0 {
        if let Some(item) = st.ctx_items.get(hit as usize).cloned() {
            if item.enabled {
                activate_ctx_action(st, item.action);
            }
        }
    }
}
