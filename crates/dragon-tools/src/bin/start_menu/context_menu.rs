//! Right-click application context menu actions for `bes-start-menu`.

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;
use dragon_ui::system_status::load_active_theme_with_fallback;
use dragon_common::desktop_actions::{
    create_desktop_launcher, is_app_pinned, notify_desktop_shell_reload, toggle_pinned_app,
};
use dragon_common::menu_catalog::{toggle_favourite, MenuCatalogContext};

use crate::content::rebuild_content_pane;
use crate::dialogs::{build_app_properties_window, build_uninstall_app_window};
use crate::state::{
    cloned_launcher_entry, is_live_iso_session, set_launcher_status, try_with_launcher_mut,
};

unsafe extern "C" fn on_ctx_pin_app(_item: *mut c_void, data: *mut c_void) {
    if let Some(entry) = cloned_launcher_entry(data as usize) {
        let pinned = toggle_pinned_app(&entry);
        notify_desktop_shell_reload();
        let verb = if pinned { "Pinned" } else { "Unpinned" };
        let prep = if pinned { "to" } else { "from" };
        set_launcher_status(&format!("{verb} '{}' {prep} Taskbar / Dock", entry.title));
    }
}

unsafe extern "C" fn on_ctx_create_desktop_launcher(_item: *mut c_void, data: *mut c_void) {
    if let Some(entry) = cloned_launcher_entry(data as usize) {
        let home = MenuCatalogContext::live_default().home_dir;
        match create_desktop_launcher(&home, &entry) {
            Ok(_) => {
                notify_desktop_shell_reload();
                set_launcher_status(&format!("Created desktop launcher for '{}'", entry.title));
            }
            Err(e) => set_launcher_status(&format!("Could not create launcher: {}", e)),
        }
    }
}

unsafe extern "C" fn on_ctx_toggle_favourite(_item: *mut c_void, data: *mut c_void) {
    if let Some(entry) = cloned_launcher_entry(data as usize) {
        let ctx = MenuCatalogContext::live_default();
        let now_fav = toggle_favourite(&ctx, is_live_iso_session(), &entry.app_id);
        try_with_launcher_mut(|state| rebuild_content_pane(state));
        let msg = if now_fav {
            format!("Added '{}' to Favourites", entry.title)
        } else {
            format!("Removed '{}' from Favourites", entry.title)
        };
        set_launcher_status(&msg);
    }
}

unsafe extern "C" fn on_ctx_app_properties(_item: *mut c_void, data: *mut c_void) {
    if let Some(entry) = cloned_launcher_entry(data as usize) {
        let theme = load_active_theme_with_fallback(false);
        build_app_properties_window(&entry, &theme, false);
    }
}

unsafe extern "C" fn on_ctx_uninstall_app(_item: *mut c_void, data: *mut c_void) {
    if let Some(entry) = cloned_launcher_entry(data as usize) {
        let theme = load_active_theme_with_fallback(false);
        build_uninstall_app_window(&entry, &theme, false);
    }
}

pub unsafe extern "C" fn on_entry_button_press(
    _widget: *mut c_void,
    event: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    if event.is_null() {
        return 0;
    }
    let ev = &*(event as *const GdkEventButton);
    if ev.button != 3 {
        return 0;
    }
    let Some(entry) = cloned_launcher_entry(data as usize) else {
        return 0;
    };
    if entry.is_recent_file {
        return 0;
    }

    let menu = gtk_menu_new();
    let pin_label = if is_app_pinned(&entry.app_id) {
        "Unpin from Taskbar / Dock"
    } else {
        "Pin to Taskbar / Dock"
    };
    let fav_label = if entry.is_favourite {
        "Remove from Favourites"
    } else {
        "Add to Favourites"
    };

    let items: [(&str, unsafe extern "C" fn(*mut c_void, *mut c_void)); 5] = [
        (pin_label, on_ctx_pin_app),
        ("Create Desktop Launcher", on_ctx_create_desktop_launcher),
        (fav_label, on_ctx_toggle_favourite),
        ("Properties", on_ctx_app_properties),
        ("Uninstall", on_ctx_uninstall_app),
    ];

    for (i, (label, cb)) in items.iter().enumerate() {
        if i == 3 {
            gtk_menu_shell_append(menu, gtk_separator_menu_item_new());
        }
        let mi = gtk_menu_item_new_with_label(cstr(label).as_ptr());
        g_signal_connect_data(
            mi,
            c"activate".as_ptr(),
            Some(to_g_callback(*cb)),
            data,
            None,
            0,
        );
        gtk_menu_shell_append(menu, mi);
    }

    gtk_widget_show_all(menu);
    gtk_menu_popup_at_pointer(menu, event);
    1
}
