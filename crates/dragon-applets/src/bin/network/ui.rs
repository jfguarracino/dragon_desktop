//! Async GTK3 Network Settings frontend state, widget helpers, and top-level window construction.

use std::collections::{HashSet, VecDeque};
use std::ffi::c_void;
use std::path::Path;
use std::ptr::addr_of;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Mutex, OnceLock};

use dragon_ui::gtk_sys::*;

use super::config::{NetworkSnapshot, WifiNetwork};
use super::snapshot::collect_network_snapshot;
use super::ui_actions::{
    on_cancel_connect_clicked, on_join_new_clicked, on_scan_clicked, on_wifi_switch_state_set,
};
use super::ui_dialog::ConnectDialogState;
use super::ui_events::{on_periodic_refresh, on_poll_worker_inbox};
use super::ui_render::apply_snapshot_to_ui;

pub enum WorkerEvent {
    SnapshotReady {
        snap: NetworkSnapshot,
        scan_note: Option<String>,
        from_manual_scan: bool,
        seq: u64,
    },
    ToggleFinished {
        want_on: bool,
        err: Option<String>,
        snap: NetworkSnapshot,
    },
    ConnectFinished {
        ssid: String,
        security: String,
        remember: bool,
        result: Result<String, String>,
        reopen_on_saved_failure: bool,
        snap: NetworkSnapshot,
        attempt_id: u64,
    },
    DisconnectFinished {
        msg: String,
        snap: NetworkSnapshot,
    },
    ForgetFinished {
        ssid: String,
        snap: NetworkSnapshot,
    },
}

static WORKER_INBOX: OnceLock<Mutex<VecDeque<WorkerEvent>>> = OnceLock::new();
pub static SCAN_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
pub static TOGGLE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
pub static SNAP_SEQ: AtomicU64 = AtomicU64::new(0);
pub static CONNECT_ATTEMPT_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn worker_inbox() -> &'static Mutex<VecDeque<WorkerEvent>> {
    WORKER_INBOX.get_or_init(|| Mutex::new(VecDeque::new()))
}

pub fn push_worker_event(ev: WorkerEvent) {
    if let Ok(mut q) = worker_inbox().lock() {
        q.push_back(ev);
    }
}

pub struct NetworkUiState {
    pub win: *mut c_void,
    pub switch_wifi: *mut c_void,
    pub lbl_wifi_sub: *mut c_void,
    pub btn_scan: *mut c_void,
    pub btn_join_new: *mut c_void,
    pub activity_box: *mut c_void,
    pub lbl_activity: *mut c_void,
    pub list_box_networks: *mut c_void,
    pub list_rows: Vec<*mut c_void>,
    pub row_networks: Vec<WifiNetwork>,
    pub last_list_sig: String,
    pub lbl_eth_status: *mut c_void,
    pub lbl_ipv6_status: *mut c_void,
    pub lbl_security_status: *mut c_void,
    pub lbl_footer_status: *mut c_void,
    pub snapshot: NetworkSnapshot,
    pub connecting_ssid: Option<String>,
    pub active_connect_attempt: u64,
    pub scanning: bool,
    pub toggling: bool,
    pub warmup_scans_left: u8,
    pub last_applied_seq: u64,
    pub virtual_wifi_on: bool,
    pub virtual_connected: Option<(String, bool)>,
    pub virtual_remembered: HashSet<String>,
    pub syncing: bool,
    pub connect_dlg: Option<ConnectDialogState>,
}

pub static mut NET_UI: Option<NetworkUiState> = None;

pub unsafe fn set_label(lbl: *mut c_void, text: &str) {
    if !lbl.is_null() {
        gtk_label_set_text(lbl, cstr(text).as_ptr());
    }
}

pub unsafe fn set_footer_status(text: &str) {
    if let Some(ref ui) = *addr_of!(NET_UI) {
        set_label(ui.lbl_footer_status, text);
    }
}

pub unsafe fn pack_label(
    parent: *mut c_void,
    text: &str,
    css_class: Option<&str>,
    wrap: bool,
    xalign: f32,
    pad: u32,
) -> *mut c_void {
    let lbl = gtk_label_new(cstr(text).as_ptr());
    if let Some(cls) = css_class {
        set_css_class(lbl, cls, true);
    }
    if wrap {
        gtk_label_set_line_wrap(lbl, 1);
    }
    gtk_label_set_xalign(lbl, xalign);
    gtk_box_pack_start(parent, lbl, 0, 0, pad);
    lbl
}

pub unsafe fn pack_markup_label(parent: *mut c_void, markup: &str) -> *mut c_void {
    let lbl = gtk_label_new(std::ptr::null());
    gtk_label_set_markup(lbl, cstr(markup).as_ptr());
    gtk_label_set_xalign(lbl, 0.0);
    gtk_box_pack_start(parent, lbl, 0, 0, 0);
    lbl
}

pub unsafe fn make_button(
    label: &str,
    css_class: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
    data: *mut c_void,
) -> *mut c_void {
    let btn = gtk_button_new_with_label(cstr(label).as_ptr());
    set_css_class(btn, css_class, true);
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(cb)),
        data,
        None,
        0,
    );
    btn
}

pub fn launch_gui() {
    unsafe {
        apply_besos_theme();

        let win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(win);
        gtk_window_set_title(win, c"Network Settings".as_ptr());
        gtk_window_set_default_size(win, 620, 560);
        gtk_window_set_position(win, GTK_WIN_POS_CENTER);
        gtk_container_set_border_width(win, 12);

        for icon_path in [
            "/usr/share/icons/besos/icon-network.svg",
            "/usr/share/icons/besos/icon-network.png",
        ] {
            if Path::new(icon_path).exists() {
                gtk_window_set_icon_from_file(win, cstr(icon_path).as_ptr(), std::ptr::null_mut());
                break;
            }
        }
        g_signal_connect_data(
            win,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_window_destroy)),
            std::ptr::null_mut(),
            None,
            0,
        );

        let root_scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(root_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_container_add(win, root_scroll);

        let main_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        gtk_container_add(root_scroll, main_box);

        pack_label(main_box, "Network Settings", Some("header-title"), false, 0.0, 0);
        pack_label(
            main_box,
            "Wi-Fi (off by default), Ethernet auto-switch, IPv6 privacy & firewall protection.",
            Some("header-sub"),
            false,
            0.0,
            0,
        );

        let card1 = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        set_css_class(card1, "bes-section", true);
        gtk_box_pack_start(main_box, card1, 0, 0, 0);

        let sw_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        gtk_box_pack_start(card1, sw_row, 0, 0, 0);
        let sw_col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
        gtk_box_pack_start(sw_row, sw_col, 1, 1, 0);
        pack_markup_label(sw_col, "<b>Wi-Fi Wireless Radio</b>");
        let lbl_wifi_sub = pack_label(sw_col, "OFF (Default)", Some("header-sub"), false, 0.0, 0);

        let switch_wifi = gtk_switch_new();
        gtk_widget_set_valign(switch_wifi, GTK_ALIGN_CENTER);
        gtk_box_pack_end(sw_row, switch_wifi, 0, 0, 0);
        g_signal_connect_data(
            switch_wifi,
            c"state-set".as_ptr(),
            Some(to_g_callback_switch(on_wifi_switch_state_set)),
            std::ptr::null_mut(),
            None,
            0,
        );

        let wifi_btn_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        gtk_box_pack_start(card1, wifi_btn_row, 0, 0, 2);
        let btn_scan = make_button("Scan Networks", "secondary-btn", on_scan_clicked, std::ptr::null_mut());
        gtk_box_pack_start(wifi_btn_row, btn_scan, 1, 1, 0);
        let btn_join_new = make_button(
            "Join Hidden / New Network...",
            "accent-btn",
            on_join_new_clicked,
            std::ptr::null_mut(),
        );
        gtk_box_pack_start(wifi_btn_row, btn_join_new, 1, 1, 0);

        let card2 = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
        set_css_class(card2, "card", true);
        gtk_box_pack_start(main_box, card2, 1, 1, 0);
        pack_markup_label(card2, "<b>Wi-Fi Networks</b>");

        let activity_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        let lbl_activity = gtk_label_new(c"".as_ptr());
        set_css_class(lbl_activity, "header-sub", true);
        gtk_label_set_line_wrap(lbl_activity, 1);
        gtk_label_set_xalign(lbl_activity, 0.0);
        gtk_box_pack_start(activity_box, lbl_activity, 1, 1, 0);
        let btn_cancel = make_button(
            "Cancel",
            "secondary-btn",
            on_cancel_connect_clicked,
            std::ptr::null_mut(),
        );
        gtk_box_pack_end(activity_box, btn_cancel, 0, 0, 0);
        gtk_box_pack_start(card2, activity_box, 0, 0, 0);

        let scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(scroll, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
        gtk_widget_set_size_request(scroll, -1, 130);
        gtk_box_pack_start(card2, scroll, 1, 1, 0);
        let list_box_networks = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        gtk_container_add(scroll, list_box_networks);

        gtk_box_pack_start(main_box, gtk_separator_new(GTK_ORIENTATION_HORIZONTAL), 0, 0, 0);
        let card3 = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        set_css_class(card3, "bes-section", true);
        gtk_box_pack_start(main_box, card3, 0, 0, 0);
        pack_markup_label(card3, "<b>Ethernet, IPv6 &amp; Firewall Protection</b>");
        let lbl_eth_status = pack_label(card3, "Checking Ethernet interfaces...", None, false, 0.0, 0);
        let lbl_ipv6_status = pack_label(card3, "Checking IPv6 status...", None, false, 0.0, 0);
        let lbl_security_status =
            pack_label(card3, "Checking firewall & anti-telemetry...", None, false, 0.0, 0);

        let lbl_footer_status = pack_label(
            main_box,
            "Policy: Wi-Fi off by default · Ethernet auto-disables Wi-Fi · IPv6 preferred · Firewall active",
            Some("header-sub"),
            false,
            0.5,
            2,
        );

        let init_snap = collect_network_snapshot(false);
        let init_virtual_on = init_snap.wifi_radio_on;
        let init_virtual_rem: HashSet<String> = init_snap.remembered_ssids.iter().cloned().collect();

        NET_UI = Some(NetworkUiState {
            win,
            switch_wifi,
            lbl_wifi_sub,
            btn_scan,
            btn_join_new,
            activity_box,
            lbl_activity,
            list_box_networks,
            list_rows: Vec::new(),
            row_networks: Vec::new(),
            last_list_sig: String::new(),
            lbl_eth_status,
            lbl_ipv6_status,
            lbl_security_status,
            lbl_footer_status,
            snapshot: init_snap.clone(),
            connecting_ssid: None,
            active_connect_attempt: 0,
            scanning: false,
            toggling: false,
            warmup_scans_left: 0,
            last_applied_seq: 0,
            virtual_wifi_on: init_virtual_on,
            virtual_connected: None,
            virtual_remembered: init_virtual_rem,
            syncing: false,
            connect_dlg: None,
        });

        apply_snapshot_to_ui(init_snap);
        g_timeout_add(120, Some(on_poll_worker_inbox), std::ptr::null_mut());
        g_timeout_add(6000, Some(on_periodic_refresh), std::ptr::null_mut());

        gtk_widget_show_all(win);
        gtk_widget_set_visible(activity_box, 0);
        gtk_main();
    }
}
