//! Application Properties and Uninstall confirmation dialogs for `bes-start-menu`.

use std::ffi::c_void;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::ptr;

use dragon_ui::gtk_sys::*;
use dragon_ui::theme_model::BesTheme;
use dragon_common::desktop_actions::{
    find_desktop_file_for_app, is_app_pinned, is_core_besos_app, notify_desktop_shell_reload,
    unpin_app,
};
use dragon_common::menu_catalog::{
    discover_menu_apps, toggle_favourite, MenuAppEntry, MenuCatalogContext,
};

use crate::content::rebuild_content_pane;
use crate::state::{is_live_iso_session, load_entry_icon, set_launcher_status, try_with_launcher_mut};

unsafe extern "C" fn on_dialog_close_btn(_btn: *mut c_void, data: *mut c_void) {
    if !data.is_null() {
        gtk_widget_destroy(data);
    }
}

unsafe fn create_dialog_window(title: &str, w: i32, h: i32, standalone: bool) -> *mut c_void {
    let win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    set_window_rgba_visual(win);
    gtk_window_set_title(win, cstr(title).as_ptr());
    gtk_window_set_default_size(win, w, h);
    gtk_window_set_position(win, GTK_WIN_POS_CENTER);
    gtk_container_set_border_width(win, 16);
    if standalone {
        g_signal_connect_data(
            win,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_window_destroy)),
            ptr::null_mut(),
            None,
            0,
        );
    }
    win
}

pub unsafe fn build_app_properties_window(entry: &MenuAppEntry, _theme: &BesTheme, standalone: bool) {
    let win = create_dialog_window(&format!("Properties — {}", entry.title), 460, 340, standalone);

    let root = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
    let hdr = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
    if let Some(ic) = load_entry_icon(entry, 48) {
        gtk_box_pack_start(hdr, ic, 0, 0, 0);
    }
    let title_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
    let lbl_name = gtk_label_new(ptr::null());
    let mk_name = format!(
        "<span weight='bold' size='large'>{}</span>",
        escape_markup(&entry.title)
    );
    gtk_label_set_markup(lbl_name, cstr(&mk_name).as_ptr());
    gtk_label_set_xalign(lbl_name, 0.0);
    let lbl_sub = gtk_label_new(cstr(&entry.subtitle).as_ptr());
    set_css_class(lbl_sub, "dim-sub", true);
    gtk_label_set_xalign(lbl_sub, 0.0);
    gtk_box_pack_start(title_box, lbl_name, 0, 0, 0);
    gtk_box_pack_start(title_box, lbl_sub, 0, 0, 0);
    gtk_box_pack_start(hdr, title_box, 1, 1, 0);
    gtk_box_pack_start(root, hdr, 0, 0, 0);

    let ctx = MenuCatalogContext::live_default();
    let desktop_path = find_desktop_file_for_app(&ctx, &entry.app_id)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "Built-in BesOS Launcher".to_string());
    let cats = entry
        .categories
        .iter()
        .map(|c| c.label())
        .collect::<Vec<_>>()
        .join(", ");
    let exec_full = if entry.args.is_empty() {
        entry.command.clone()
    } else {
        format!("{} {}", entry.command, entry.args.join(" "))
    };
    let pinned_txt = if is_app_pinned(&entry.app_id) { "Yes" } else { "No" };
    let fav_txt = if entry.is_favourite { "Yes" } else { "No" };
    let origin_txt = if is_core_besos_app(&entry.app_id) {
        "Core BesOS System Application"
    } else {
        "Installed Application"
    };

    let grid = gtk_grid_new();
    gtk_grid_set_column_spacing(grid, 14);
    gtk_grid_set_row_spacing(grid, 8);
    let rows = [
        ("Application ID:", entry.app_id.as_str()),
        ("Command:", exec_full.as_str()),
        ("Categories:", cats.as_str()),
        ("Desktop Entry:", desktop_path.as_str()),
        ("Pinned to Taskbar:", pinned_txt),
        ("Favourite:", fav_txt),
        ("Package Type:", origin_txt),
    ];
    for (i, (k, v)) in rows.iter().enumerate() {
        let lk = gtk_label_new(ptr::null());
        gtk_label_set_markup(lk, cstr(&format!("<b>{}</b>", escape_markup(k))).as_ptr());
        gtk_label_set_xalign(lk, 0.0);
        let lv = gtk_label_new(cstr(v).as_ptr());
        gtk_label_set_xalign(lv, 0.0);
        gtk_label_set_ellipsize(lv, PANGO_ELLIPSIZE_END);
        gtk_label_set_max_width_chars(lv, 42);
        gtk_grid_attach(grid, lk, 0, i as i32, 1, 1);
        gtk_grid_attach(grid, lv, 1, i as i32, 1, 1);
    }
    gtk_box_pack_start(root, grid, 1, 1, 4);

    let footer = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    let btn_close = gtk_button_new_with_label(c"Close".as_ptr());
    set_css_class(btn_close, "close-action-btn", true);
    g_signal_connect_data(
        btn_close,
        c"clicked".as_ptr(),
        Some(to_g_callback(on_dialog_close_btn)),
        win,
        None,
        0,
    );
    gtk_box_pack_end(footer, btn_close, 0, 0, 0);
    gtk_box_pack_end(root, footer, 0, 0, 0);

    gtk_container_add(win, root);
    gtk_widget_show_all(win);
    gtk_window_present(win);
}

struct UninstallDialogCtx {
    app_id: String,
    title: String,
    lbl_result: *mut c_void,
    btn_confirm: *mut c_void,
}

fn perform_app_uninstall(app_id: &str) -> Result<String, String> {
    let ctx = MenuCatalogContext::live_default();
    let user_desktop = ctx
        .home_dir
        .join(".local/share/applications")
        .join(format!("{}.desktop", app_id));

    if is_core_besos_app(app_id) && !user_desktop.is_file() {
        return Err("Core BesOS system applications cannot be uninstalled.".to_string());
    }

    let mut removed_any = false;
    let mut sys_err = None;

    if Path::new("/usr/local/bin/bes-sys-op").is_file() {
        match Command::new("/usr/local/bin/bes-sys-op")
            .args(["remove-app", app_id])
            .output()
        {
            Ok(out) if out.status.success() => removed_any = true,
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                if !stderr.is_empty() {
                    sys_err = Some(stderr);
                }
            }
            Err(e) => sys_err = Some(e.to_string()),
        }
    }

    if user_desktop.is_file() && fs::remove_file(&user_desktop).is_ok() {
        removed_any = true;
    }

    let desktop_shortcut = ctx.home_dir.join("Desktop").join(format!("{}.desktop", app_id));
    if desktop_shortcut.is_file() {
        let _ = fs::remove_file(&desktop_shortcut);
    }
    let _ = unpin_app(app_id);
    if discover_menu_apps(&ctx, is_live_iso_session())
        .iter()
        .any(|a| a.app_id == app_id && a.is_favourite)
    {
        let _ = toggle_favourite(&ctx, is_live_iso_session(), app_id);
    }
    notify_desktop_shell_reload();

    if removed_any {
        Ok(format!("Successfully uninstalled '{}'.", app_id))
    } else if let Some(err) = sys_err {
        Err(err)
    } else {
        Err(format!("No removable package found for '{}'.", app_id))
    }
}

unsafe extern "C" fn on_confirm_uninstall_clicked(_btn: *mut c_void, data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let ctx = &*(data as *const UninstallDialogCtx);
    gtk_widget_set_sensitive(ctx.btn_confirm, 0);
    let msg = match perform_app_uninstall(&ctx.app_id) {
        Ok(ok_msg) => {
            try_with_launcher_mut(|state| rebuild_content_pane(state));
            set_launcher_status(&format!("Uninstalled '{}'", ctx.title));
            ok_msg
        }
        Err(err_msg) => err_msg,
    };
    gtk_label_set_text(ctx.lbl_result, cstr(&msg).as_ptr());
}

unsafe extern "C" fn free_uninstall_ctx(data: *mut c_void, _closure: *mut c_void) {
    if !data.is_null() {
        let _ = Box::from_raw(data as *mut UninstallDialogCtx);
    }
}

pub unsafe fn build_uninstall_app_window(entry: &MenuAppEntry, _theme: &BesTheme, standalone: bool) {
    let win = create_dialog_window(&format!("Uninstall — {}", entry.title), 440, 220, standalone);

    let ctx = MenuCatalogContext::live_default();
    let user_desktop = ctx
        .home_dir
        .join(".local/share/applications")
        .join(format!("{}.desktop", entry.app_id));
    let is_core = is_core_besos_app(&entry.app_id) && !user_desktop.is_file();

    let root = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
    let hdr = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
    if let Some(ic) = load_entry_icon(entry, 44) {
        gtk_box_pack_start(hdr, ic, 0, 0, 0);
    }
    let body_lbl = gtk_label_new(ptr::null());
    let mk = if is_core {
        format!(
            "<b>{}</b> is a core BesOS system application.\n\nCore system applications are protected and cannot be uninstalled.",
            escape_markup(&entry.title)
        )
    } else {
        format!(
            "<b>Uninstall {}?</b>\n\nThis will remove the application ({}) and any desktop shortcut or taskbar pin.",
            escape_markup(&entry.title),
            escape_markup(&entry.app_id)
        )
    };
    gtk_label_set_markup(body_lbl, cstr(&mk).as_ptr());
    gtk_label_set_xalign(body_lbl, 0.0);
    gtk_label_set_line_wrap(body_lbl, 1);
    gtk_box_pack_start(hdr, body_lbl, 1, 1, 0);
    gtk_box_pack_start(root, hdr, 1, 1, 0);

    let lbl_result = gtk_label_new(c"".as_ptr());
    set_css_class(lbl_result, "dim-sub", true);
    gtk_label_set_xalign(lbl_result, 0.0);
    gtk_label_set_line_wrap(lbl_result, 1);
    gtk_box_pack_start(root, lbl_result, 0, 0, 0);

    let footer = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    let btn_close =
        gtk_button_new_with_label(if is_core { c"Close".as_ptr() } else { c"Cancel".as_ptr() });
    g_signal_connect_data(
        btn_close,
        c"clicked".as_ptr(),
        Some(to_g_callback(on_dialog_close_btn)),
        win,
        None,
        0,
    );
    gtk_box_pack_end(footer, btn_close, 0, 0, 0);

    if !is_core {
        let btn_confirm = gtk_button_new_with_label(c"Uninstall".as_ptr());
        set_css_class(btn_confirm, "close-action-btn", true);
        let uctx = Box::into_raw(Box::new(UninstallDialogCtx {
            app_id: entry.app_id.clone(),
            title: entry.title.clone(),
            lbl_result,
            btn_confirm,
        })) as *mut c_void;
        g_signal_connect_data(
            btn_confirm,
            c"clicked".as_ptr(),
            Some(to_g_callback(on_confirm_uninstall_clicked)),
            uctx,
            Some(to_g_callback(free_uninstall_ctx)),
            0,
        );
        gtk_box_pack_end(footer, btn_confirm, 0, 0, 0);
    }

    gtk_box_pack_end(root, footer, 0, 0, 0);
    gtk_container_add(win, root);
    gtk_widget_show_all(win);
    gtk_window_present(win);
}
