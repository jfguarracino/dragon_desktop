//! Native Rust GTK3 Bluetooth window layout, state, and async polling helpers.

use std::ffi::c_void;
use std::path::Path;
use std::ptr::addr_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dragon_ui::gtk_sys::*;

use super::config::{BluetoothDevice, BluetoothState};
use super::control::{default_virtual_devices, query_bluetooth_devices, ScanSession};
use super::hardware::detect_bluetooth_state;
use super::ui_callbacks::{
    on_bt_window_destroy, on_poll_timer, on_refresh_clicked, on_scan_clicked, on_switch_state_set,
};
use super::ui_render::update_gui_from_state;

pub struct WorkerOutcome {
    pub message: String,
    pub refresh_now: bool,
}

pub struct BluetoothUiState {
    pub state: BluetoothState,
    pub devices: Vec<BluetoothDevice>,
    pub is_syncing: bool,
    pub is_virtual: bool,
    pub virtual_enabled: bool,
    pub virtual_scanning_until: Option<Instant>,
    pub scan_session: Option<ScanSession>,
    pub action_busy: bool,
    pub poll_in_flight: Arc<AtomicBool>,
    pub poll_result: Arc<Mutex<Option<Vec<BluetoothDevice>>>>,
    pub action_result: Arc<Mutex<Option<WorkerOutcome>>>,

    pub switch_toggle: *mut c_void,
    pub lbl_radio_sub: *mut c_void,
    pub btn_scan: *mut c_void,
    pub btn_refresh: *mut c_void,
    pub list_box_devices: *mut c_void,
    pub list_rows: Vec<*mut c_void>,
    pub lbl_diag_hw: *mut c_void,
    pub lbl_diag_fw: *mut c_void,
    pub lbl_diag_stack: *mut c_void,
    pub lbl_status: *mut c_void,
}

pub static mut BT_UI: Option<BluetoothUiState> = None;

pub unsafe fn set_label(lbl: *mut c_void, text: &str) {
    if !lbl.is_null() {
        gtk_label_set_text(lbl, cstr(text).as_ptr());
    }
}

pub unsafe fn set_footer_status(text: &str) {
    if let Some(ref ui) = *addr_of!(BT_UI) {
        set_label(ui.lbl_status, text);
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

unsafe fn pack_markup_label(parent: *mut c_void, markup: &str) -> *mut c_void {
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

pub fn is_scanning_active(ui: &BluetoothUiState) -> bool {
    if ui.is_virtual {
        ui.virtual_scanning_until
            .is_some_and(|until| Instant::now() < until)
    } else {
        ui.scan_session.is_some()
    }
}

pub unsafe fn stop_active_scan(ui: &mut BluetoothUiState) {
    if let Some(sess) = ui.scan_session.take() {
        sess.stop();
    }
    ui.virtual_scanning_until = None;
}

pub unsafe fn start_active_scan(ui: &mut BluetoothUiState) {
    stop_active_scan(ui);
    if !ui.state.enabled {
        return;
    }
    if ui.is_virtual {
        ui.virtual_scanning_until = Some(Instant::now() + Duration::from_secs(12));
    } else {
        ui.scan_session = ScanSession::start();
    }
}

/// Triggers a non-blocking background poll of BlueZ devices so the GTK main loop never stalls.
pub fn trigger_device_poll(ui: &BluetoothUiState) {
    if ui.is_virtual || !ui.state.enabled || ui.poll_in_flight.swap(true, Ordering::AcqRel) {
        return;
    }
    let in_flight = Arc::clone(&ui.poll_in_flight);
    let slot = Arc::clone(&ui.poll_result);
    std::thread::spawn(move || {
        let found = query_bluetooth_devices();
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(found);
        }
        in_flight.store(false, Ordering::Release);
    });
}

pub unsafe fn refresh_hardware_state(ui: &mut BluetoothUiState) {
    let mut fresh = detect_bluetooth_state();
    if ui.is_virtual {
        fresh.enabled = ui.virtual_enabled;
        if let Some(a) = fresh.adapters.first_mut() {
            a.soft_blocked = !ui.virtual_enabled;
            a.powered = ui.virtual_enabled;
        }
    }
    ui.state = fresh;
}

pub fn run_gui(fallback_cli: fn() -> anyhow::Result<()>) -> anyhow::Result<()> {
    if !is_gui_available() {
        return fallback_cli();
    }

    let initial_state = detect_bluetooth_state();
    let is_virtual = std::env::var("BESOS_VIRTUAL_BLUETOOTH")
        .is_ok_and(|v| v == "intel_disabled" || v == "realtek_enabled");
    let virtual_enabled = initial_state.enabled;
    let initial_devices = if is_virtual {
        default_virtual_devices()
    } else if initial_state.enabled {
        query_bluetooth_devices()
    } else {
        Vec::new()
    };

    unsafe {
        apply_besos_theme();

        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(window);
        gtk_window_set_title(window, c"Bluetooth".as_ptr());
        gtk_window_set_default_size(window, 580, 560);
        gtk_window_set_position(window, GTK_WIN_POS_CENTER);
        gtk_container_set_border_width(window, 14);

        for icon_path in [
            "/usr/share/icons/besos/icon-bluetooth.svg",
            "/usr/share/icons/besos/icon-bluetooth.png",
        ] {
            if Path::new(icon_path).exists() {
                gtk_window_set_icon_from_file(
                    window,
                    cstr(icon_path).as_ptr(),
                    std::ptr::null_mut(),
                );
                break;
            }
        }
        g_signal_connect_data(
            window,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_bt_window_destroy)),
            std::ptr::null_mut(),
            None,
            0,
        );

        let root_scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(root_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_container_add(window, root_scroll);

        let main_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        gtk_container_add(root_scroll, main_box);

        pack_label(main_box, "Bluetooth", Some("header-title"), false, 0.0, 0);
        pack_label(
            main_box,
            "Discover & connect speakers, headphones and wireless peripherals (OFF by default).",
            Some("header-sub"),
            false,
            0.0,
            0,
        );

        let card_radio = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        set_css_class(card_radio, "bes-section", true);
        gtk_box_pack_start(main_box, card_radio, 0, 0, 0);

        let sw_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        gtk_box_pack_start(card_radio, sw_row, 0, 0, 0);
        let sw_col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
        gtk_box_pack_start(sw_row, sw_col, 1, 1, 0);
        pack_markup_label(sw_col, "<b>Bluetooth Wireless Radio</b>");
        let lbl_radio_sub = pack_label(sw_col, "OFF (Default)", Some("header-sub"), false, 0.0, 0);

        let switch_toggle = gtk_switch_new();
        gtk_widget_set_valign(switch_toggle, GTK_ALIGN_CENTER);
        gtk_box_pack_end(sw_row, switch_toggle, 0, 0, 0);

        let btn_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        gtk_box_pack_start(card_radio, btn_row, 0, 0, 2);
        let btn_scan =
            make_button("Scan Nearby Devices", "accent-btn", on_scan_clicked, std::ptr::null_mut());
        gtk_box_pack_start(btn_row, btn_scan, 1, 1, 0);
        let btn_refresh =
            make_button("Refresh", "secondary-btn", on_refresh_clicked, std::ptr::null_mut());
        gtk_box_pack_start(btn_row, btn_refresh, 0, 0, 0);

        let card_devices = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
        set_css_class(card_devices, "card", true);
        gtk_box_pack_start(main_box, card_devices, 1, 1, 0);
        pack_markup_label(card_devices, "<b>Nearby &amp; Connected Devices</b>");

        let scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(scroll, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
        gtk_widget_set_size_request(scroll, -1, 175);
        gtk_box_pack_start(card_devices, scroll, 1, 1, 0);
        let list_box_devices = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        gtk_container_add(scroll, list_box_devices);

        gtk_box_pack_start(main_box, gtk_separator_new(GTK_ORIENTATION_HORIZONTAL), 0, 0, 0);
        let card_diag = gtk_box_new(GTK_ORIENTATION_VERTICAL, 5);
        set_css_class(card_diag, "bes-section", true);
        gtk_box_pack_start(main_box, card_diag, 0, 0, 0);
        pack_markup_label(card_diag, "<b>Hardware, Firmware &amp; Audio Stack</b>");
        let lbl_diag_hw =
            pack_label(card_diag, "Checking Bluetooth controller...", None, true, 0.0, 0);
        let lbl_diag_fw = pack_label(card_diag, "Checking firmware...", None, true, 0.0, 0);
        let lbl_diag_stack = pack_label(
            card_diag,
            "Checking BlueZ & PipeWire audio...",
            None,
            true,
            0.0,
            0,
        );

        let lbl_status = pack_label(
            main_box,
            "Privacy Default: Bluetooth stays OFF until enabled · Tray icon appears when ON",
            Some("header-sub"),
            true,
            0.5,
            2,
        );

        let mut ui = BluetoothUiState {
            state: initial_state,
            devices: initial_devices,
            is_syncing: false,
            is_virtual,
            virtual_enabled,
            virtual_scanning_until: None,
            scan_session: None,
            action_busy: false,
            poll_in_flight: Arc::new(AtomicBool::new(false)),
            poll_result: Arc::new(Mutex::new(None)),
            action_result: Arc::new(Mutex::new(None)),
            switch_toggle,
            lbl_radio_sub,
            btn_scan,
            btn_refresh,
            list_box_devices,
            list_rows: Vec::new(),
            lbl_diag_hw,
            lbl_diag_fw,
            lbl_diag_stack,
            lbl_status,
        };

        if ui.state.enabled && ui.state.hardware_present {
            start_active_scan(&mut ui);
            trigger_device_poll(&ui);
        }
        BT_UI = Some(ui);

        g_signal_connect_data(
            switch_toggle,
            c"state-set".as_ptr(),
            Some(to_g_callback_switch(on_switch_state_set)),
            std::ptr::null_mut(),
            None,
            0,
        );
        g_timeout_add(1500, Some(on_poll_timer), std::ptr::null_mut());

        update_gui_from_state();
        gtk_widget_show_all(window);
        gtk_main();
    }
    Ok(())
}
