//! Modal "Connect to New Network" dialog ("Connect and Remember" vs "Connect This One Time").

use std::ffi::{c_void, CStr};
use std::ptr::{addr_of, addr_of_mut};

use dragon_ui::gtk_sys::*;

use super::ui::{make_button, pack_label, set_footer_status, NET_UI};
use super::ui_actions::start_async_connect;

pub struct ConnectDialogState {
    pub dialog: *mut c_void,
    pub entry_ssid: *mut c_void,
    pub entry_pass: *mut c_void,
    pub fixed_ssid: Option<String>,
    pub security: String,
    pub is_open: bool,
}

pub unsafe fn close_connect_dialog() {
    if let Some(ref mut ui) = *addr_of_mut!(NET_UI) {
        if let Some(dlg) = ui.connect_dlg.take() {
            gtk_widget_destroy(dlg.dialog);
        }
    }
}

unsafe extern "C" fn on_dlg_destroy(_w: *mut c_void, _data: *mut c_void) {
    if let Some(ref mut ui) = *addr_of_mut!(NET_UI) {
        ui.connect_dlg = None;
    }
}

unsafe extern "C" fn on_dlg_cancel(_btn: *mut c_void, _data: *mut c_void) {
    close_connect_dialog();
}

unsafe extern "C" fn on_dlg_key_press(
    _w: *mut c_void,
    event: *mut c_void,
    _data: *mut c_void,
) -> gboolean {
    if !event.is_null() {
        let ev = &*(event as *const GdkEventKey);
        if ev.keyval == GDK_KEY_ESCAPE {
            close_connect_dialog();
            return 1;
        }
    }
    0
}

unsafe extern "C" fn on_dlg_show_pass_toggled(chk: *mut c_void, _data: *mut c_void) {
    if let Some(ref ui) = *addr_of!(NET_UI) {
        if let Some(ref dlg) = ui.connect_dlg {
            gtk_entry_set_visibility(dlg.entry_pass, gtk_toggle_button_get_active(chk));
        }
    }
}

unsafe fn execute_connect_from_dialog(remember: bool) {
    let (ssid, password, security) = {
        let Some(ref ui) = *addr_of!(NET_UI) else {
            return;
        };
        let Some(ref dlg) = ui.connect_dlg else {
            return;
        };
        let ssid = if let Some(ref fixed) = dlg.fixed_ssid {
            fixed.clone()
        } else {
            let raw = gtk_entry_get_text(dlg.entry_ssid);
            if raw.is_null() {
                String::new()
            } else {
                CStr::from_ptr(raw).to_string_lossy().trim().to_string()
            }
        };
        let pass = if dlg.is_open || dlg.entry_pass.is_null() {
            None
        } else {
            let raw = gtk_entry_get_text(dlg.entry_pass);
            if raw.is_null() {
                None
            } else {
                let s = CStr::from_ptr(raw).to_string_lossy().into_owned();
                (!s.is_empty()).then_some(s)
            }
        };
        (ssid, pass, dlg.security.clone())
    };

    if ssid.is_empty() {
        set_footer_status("Please enter a Wi-Fi network name (SSID).");
        return;
    }

    close_connect_dialog();
    start_async_connect(ssid, password, security, remember, false);
}

unsafe extern "C" fn on_dlg_connect_remember(_btn: *mut c_void, _data: *mut c_void) {
    execute_connect_from_dialog(true);
}

unsafe extern "C" fn on_dlg_connect_onetime(_btn: *mut c_void, _data: *mut c_void) {
    execute_connect_from_dialog(false);
}

/// Opens the native "Connect to New Network" modal dialog asking the user to choose
/// "Connect and Remember" or "Connect This One Time".
pub unsafe fn open_new_network_dialog(
    fixed_ssid: Option<String>,
    security: &str,
    notice: Option<&str>,
) {
    close_connect_dialog();
    let Some(ref mut ui) = *addr_of_mut!(NET_UI) else {
        return;
    };

    let is_open = security.eq_ignore_ascii_case("Open");
    let dlg = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    set_window_rgba_visual(dlg);
    let title = match &fixed_ssid {
        Some(s) => format!("Connect to {}", s),
        None => "Connect to New Network".to_string(),
    };
    gtk_window_set_title(dlg, cstr(&title).as_ptr());
    gtk_window_set_default_size(dlg, 460, if is_open { 235 } else { 315 });
    gtk_window_set_position(dlg, GTK_WIN_POS_CENTER);
    gtk_window_set_transient_for(dlg, ui.win);
    gtk_window_set_modal(dlg, 1);
    gtk_container_set_border_width(dlg, 18);

    g_signal_connect_data(
        dlg,
        c"destroy".as_ptr(),
        Some(to_g_callback(on_dlg_destroy)),
        std::ptr::null_mut(),
        None,
        0,
    );
    g_signal_connect_data(
        dlg,
        c"key-press-event".as_ptr(),
        Some(to_g_callback_draw(on_dlg_key_press)),
        std::ptr::null_mut(),
        None,
        0,
    );

    let root = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
    gtk_container_add(dlg, root);

    let hdr_text = match &fixed_ssid {
        Some(s) => format!("Join Wi-Fi Network: {}", s),
        None => "Join Hidden / New Wi-Fi Network".to_string(),
    };
    pack_label(root, &hdr_text, Some("header-title"), false, 0.0, 0);
    pack_label(
        root,
        notice.unwrap_or(
            "Choose whether BesOS should remember this network or connect this one time only.",
        ),
        Some("header-sub"),
        true,
        0.0,
        0,
    );

    let entry_ssid = if fixed_ssid.is_none() {
        pack_label(root, "Network Name (SSID):", None, false, 0.0, 0);
        let e = gtk_entry_new();
        gtk_entry_set_placeholder_text(e, c"Enter Wi-Fi SSID...".as_ptr());
        gtk_box_pack_start(root, e, 0, 0, 0);
        e
    } else {
        std::ptr::null_mut()
    };

    let entry_pass = if !is_open {
        pack_label(root, &format!("Wi-Fi Password ({}):", security), None, false, 0.0, 0);
        let ep = gtk_entry_new();
        gtk_entry_set_visibility(ep, 0);
        gtk_entry_set_placeholder_text(ep, c"Enter WPA2/WPA3 passphrase...".as_ptr());
        gtk_box_pack_start(root, ep, 0, 0, 0);

        let chk = gtk_check_button_new_with_label(c"Show password".as_ptr());
        gtk_box_pack_start(root, chk, 0, 0, 0);
        g_signal_connect_data(
            chk,
            c"toggled".as_ptr(),
            Some(to_g_callback(on_dlg_show_pass_toggled)),
            std::ptr::null_mut(),
            None,
            0,
        );
        ep
    } else {
        pack_label(root, "Open network (no passphrase required).", None, false, 0.0, 2);
        std::ptr::null_mut()
    };

    pack_label(
        root,
        "IPv6 auto-configuration (RFC 4941 privacy) & strict firewall applied automatically.",
        Some("header-sub"),
        true,
        0.0,
        2,
    );

    let btn_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    gtk_box_pack_end(root, btn_row, 0, 0, 4);

    let btn_cancel = make_button("Cancel", "secondary-btn", on_dlg_cancel, std::ptr::null_mut());
    gtk_box_pack_start(btn_row, btn_cancel, 0, 0, 0);
    let btn_onetime = make_button(
        "Connect This One Time",
        "secondary-btn",
        on_dlg_connect_onetime,
        std::ptr::null_mut(),
    );
    gtk_box_pack_start(btn_row, btn_onetime, 1, 1, 0);
    let btn_remember = make_button(
        "Connect and Remember",
        "accent-btn",
        on_dlg_connect_remember,
        std::ptr::null_mut(),
    );
    gtk_box_pack_start(btn_row, btn_remember, 1, 1, 0);

    ui.connect_dlg = Some(ConnectDialogState {
        dialog: dlg,
        entry_ssid,
        entry_pass,
        fixed_ssid,
        security: security.to_string(),
        is_open,
    });

    gtk_widget_show_all(dlg);
    if !entry_ssid.is_null() {
        gtk_widget_grab_focus(entry_ssid);
    } else if !entry_pass.is_null() {
        gtk_widget_grab_focus(entry_pass);
    }
    gtk_window_present(dlg);
}
