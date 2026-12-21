//! "Window Anchoring & Tiling" studio tab for `bes-taskbar`.

use std::ffi::{c_char, c_void, CStr};
use std::os::unix::net::UnixDatagram;
use std::sync::atomic::{AtomicBool, Ordering};

use dragon_ui::gtk_sys::*;
use dragon_common::window_layout::{load_wm_config, save_wm_config, wm_socket_path, WmConfig};

static WM_TAB_SYNCING: AtomicBool = AtomicBool::new(false);

struct WmTabState {
    committed: WmConfig,
    draft: WmConfig,
    status_lbl: *mut c_void,
    switch_auto: *mut c_void,
    switch_spotlight: *mut c_void,
    radio_gap_0: *mut c_void,
    radio_gap_8: *mut c_void,
    radio_gap_12: *mut c_void,
    on_change_cb: Option<fn()>,
}

static mut WM_STATE: Option<WmTabState> = None;

fn send_wm_command(wire: &str) {
    let path = wm_socket_path();
    if let Ok(sock) = UnixDatagram::unbound() {
        let _ = sock.send_to(wire.as_bytes(), &path);
    }
}

pub fn format_auto_tile_status(enabled: bool) -> &'static str {
    if enabled {
        "<span size='small' foreground='#00A896'><b>Status: Auto-Tiling Active</b> (new windows auto-arrange in a non-overlapping grid)</span>"
    } else {
        "<span size='small' foreground='#64748B'>Status: Manual Anchoring (drag edges/corners or click <b>Tile All</b> anytime)</span>"
    }
}

pub fn nearest_gap_preset(px: i32) -> i32 {
    if px <= 3 {
        0
    } else if px <= 10 {
        8
    } else {
        12
    }
}

/// Returns `true` if Auto-Tiling, Tile Gap, or Spotlight has live-previewed changes not yet committed.
pub fn has_unapplied_wm_changes() -> bool {
    unsafe {
        (*std::ptr::addr_of!(WM_STATE))
            .as_ref()
            .map(|st| {
                st.draft.auto_tile != st.committed.auto_tile
                    || st.draft.tile_gap != st.committed.tile_gap
                    || st.draft.spotlight_enabled != st.committed.spotlight_enabled
            })
            .unwrap_or(false)
    }
}

/// Commits the current Window Anchoring & Tiling draft settings to disk and live compositor.
pub fn commit_wm_changes() {
    unsafe {
        if let Some(ref mut st) = WM_STATE {
            let _ = save_wm_config(&st.draft);
            send_wm_command(if st.draft.auto_tile { "auto on" } else { "auto off" });
            send_wm_command(&format!("gap {}", st.draft.tile_gap));
            send_wm_command(if st.draft.spotlight_enabled {
                "spotlight on"
            } else {
                "spotlight off"
            });
            st.committed = st.draft;
        }
    }
}

/// Reverts any unapplied Window Anchoring & Tiling preview changes back to the last committed config.
pub fn revert_wm_changes() {
    unsafe {
        if let Some(ref mut st) = WM_STATE {
            if st.draft != st.committed {
                st.draft = st.committed;
                let _ = save_wm_config(&st.committed);
                send_wm_command(if st.committed.auto_tile { "auto on" } else { "auto off" });
                send_wm_command(&format!("gap {}", st.committed.tile_gap));
                send_wm_command(if st.committed.spotlight_enabled {
                    "spotlight on"
                } else {
                    "spotlight off"
                });
                sync_wm_widgets_from_draft(st);
            }
        }
    }
}

unsafe fn sync_wm_widgets_from_draft(st: &WmTabState) {
    WM_TAB_SYNCING.store(true, Ordering::Release);
    if !st.switch_auto.is_null() {
        gtk_switch_set_active(st.switch_auto, i32::from(st.draft.auto_tile));
    }
    if !st.switch_spotlight.is_null() {
        gtk_switch_set_active(st.switch_spotlight, i32::from(st.draft.spotlight_enabled));
    }
    let gap_preset = nearest_gap_preset(st.draft.tile_gap);
    for &(radio, px) in &[
        (st.radio_gap_0, 0),
        (st.radio_gap_8, 8),
        (st.radio_gap_12, 12),
    ] {
        if !radio.is_null() {
            gtk_toggle_button_set_active(radio, i32::from(gap_preset == px));
        }
    }
    if !st.status_lbl.is_null() {
        gtk_label_set_markup(
            st.status_lbl,
            cstr(format_auto_tile_status(st.draft.auto_tile)).as_ptr(),
        );
    }
    WM_TAB_SYNCING.store(false, Ordering::Release);
}

unsafe extern "C" fn on_auto_tile_switched(
    switch_widget: *mut c_void,
    _gparam: *mut c_void,
    _data: *mut c_void,
) {
    if WM_TAB_SYNCING.load(Ordering::Acquire) {
        return;
    }
    let active = gtk_switch_get_active(switch_widget) != 0;
    let notify = if let Some(ref mut st) = WM_STATE {
        st.draft.auto_tile = active;
        send_wm_command(if active { "auto on" } else { "auto off" });
        if !st.status_lbl.is_null() {
            gtk_label_set_markup(st.status_lbl, cstr(format_auto_tile_status(active)).as_ptr());
        }
        st.on_change_cb
    } else {
        None
    };
    if let Some(cb) = notify {
        cb();
    }
}

unsafe extern "C" fn on_spotlight_switched(
    switch_widget: *mut c_void,
    _gparam: *mut c_void,
    _data: *mut c_void,
) {
    if WM_TAB_SYNCING.load(Ordering::Acquire) {
        return;
    }
    let active = gtk_switch_get_active(switch_widget) != 0;
    let notify = if let Some(ref mut st) = WM_STATE {
        st.draft.spotlight_enabled = active;
        send_wm_command(if active { "spotlight on" } else { "spotlight off" });
        st.on_change_cb
    } else {
        None
    };
    if let Some(cb) = notify {
        cb();
    }
}

unsafe extern "C" fn on_gap_radio_toggled(button: *mut c_void, data: *mut c_void) {
    if WM_TAB_SYNCING.load(Ordering::Acquire) || gtk_toggle_button_get_active(button) == 0 {
        return;
    }
    let gap_px = (data as isize as i32).clamp(0, 32);
    let notify = if let Some(ref mut st) = WM_STATE {
        st.draft.tile_gap = gap_px;
        send_wm_command(&format!("gap {}", gap_px));
        st.on_change_cb
    } else {
        None
    };
    if let Some(cb) = notify {
        cb();
    }
}

unsafe extern "C" fn on_wm_action_clicked(_button: *mut c_void, data: *mut c_void) {
    if data.is_null() {
        return;
    }
    if let Ok(wire) = CStr::from_ptr(data as *const c_char).to_str() {
        send_wm_command(wire);
    }
}

unsafe fn add_section_card(parent: *mut c_void) -> *mut c_void {
    let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
    set_css_class(card, "section-card", true);
    gtk_box_pack_start(parent, card, 0, 0, 0);
    card
}

unsafe fn add_markup_label(parent: *mut c_void, markup: &str, wrap: bool, padding: u32) -> *mut c_void {
    let lbl = gtk_label_new(std::ptr::null());
    gtk_label_set_markup(lbl, cstr(markup).as_ptr());
    gtk_label_set_xalign(lbl, 0.0);
    if wrap {
        gtk_label_set_line_wrap(lbl, 1);
    }
    gtk_box_pack_start(parent, lbl, 0, 0, padding);
    lbl
}

unsafe fn add_anchor_button(
    row: *mut c_void,
    label: &str,
    wire_cstr: &'static [u8],
    primary: bool,
) {
    let btn = gtk_button_new_with_label(cstr(label).as_ptr());
    set_css_class(
        btn,
        if primary { "primary-action-btn" } else { "secondary-action-btn" },
        true,
    );
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(on_wm_action_clicked)),
        wire_cstr.as_ptr() as *mut c_void,
        None,
        0,
    );
    gtk_box_pack_start(row, btn, 1, 1, 0);
}

/// Builds the "Window Anchoring & Tiling" scrolled tab page for `bes-taskbar`.
pub unsafe fn build_wm_tab(on_change_cb: Option<fn()>) -> *mut c_void {
    let cfg = load_wm_config();
    WM_TAB_SYNCING.store(true, Ordering::Release);

    let scrolled = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
    gtk_scrolled_window_set_policy(scrolled, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);

    let container = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
    gtk_container_set_border_width(container, 12);
    gtk_container_add(scrolled, container);

    // Card 1: Automatic Tiling & Grid Spacing
    let card_tile = add_section_card(container);

    let row_auto = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    let lbl_auto = gtk_label_new(std::ptr::null());
    gtk_label_set_markup(lbl_auto, c"<b>Automatic Window Tiling (Auto-Tile)</b>".as_ptr());
    gtk_label_set_xalign(lbl_auto, 0.0);
    let switch_auto = gtk_switch_new();
    gtk_switch_set_active(switch_auto, i32::from(cfg.auto_tile));
    g_signal_connect_data(
        switch_auto,
        c"notify::active".as_ptr(),
        Some(to_g_callback_3(on_auto_tile_switched)),
        std::ptr::null_mut(),
        None,
        0,
    );
    gtk_box_pack_start(row_auto, lbl_auto, 1, 1, 0);
    gtk_box_pack_start(row_auto, switch_auto, 0, 0, 0);
    gtk_box_pack_start(card_tile, row_auto, 0, 0, 2);

    let lbl_status = add_markup_label(card_tile, format_auto_tile_status(cfg.auto_tile), true, 2);
    add_markup_label(card_tile, "<b>Tile &amp; Snap Gap</b>", false, 4);

    let box_gap = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    let gap_preset = nearest_gap_preset(cfg.tile_gap);
    let r_gap_0 = gtk_radio_button_new_with_label(std::ptr::null_mut(), c"Flush (0 px)".as_ptr());
    let r_gap_8 =
        gtk_radio_button_new_with_label_from_widget(r_gap_0, c"Breathable (8 px)".as_ptr());
    let r_gap_12 =
        gtk_radio_button_new_with_label_from_widget(r_gap_0, c"Spacious (12 px)".as_ptr());

    for &(radio, px) in &[(r_gap_0, 0isize), (r_gap_8, 8), (r_gap_12, 12)] {
        gtk_toggle_button_set_active(radio, i32::from(gap_preset == px as i32));
        g_signal_connect_data(
            radio,
            c"toggled".as_ptr(),
            Some(to_g_callback(on_gap_radio_toggled)),
            px as *mut c_void,
            None,
            0,
        );
        gtk_box_pack_start(box_gap, radio, 1, 1, 0);
    }
    gtk_box_pack_start(card_tile, box_gap, 0, 0, 2);

    let row_spotlight = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    let lbl_spotlight = gtk_label_new(std::ptr::null());
    gtk_label_set_markup(
        lbl_spotlight,
        c"<b>Dragon Spotlight Launcher (Super+Space)</b>\n<span size='small' foreground='#64748B'>Opt-in centered search bar (off by default — Super+Space opens Start Menu when disabled)</span>".as_ptr(),
    );
    gtk_label_set_xalign(lbl_spotlight, 0.0);
    gtk_label_set_line_wrap(lbl_spotlight, 1);
    let switch_spotlight = gtk_switch_new();
    gtk_switch_set_active(switch_spotlight, i32::from(cfg.spotlight_enabled));
    g_signal_connect_data(
        switch_spotlight,
        c"notify::active".as_ptr(),
        Some(to_g_callback_3(on_spotlight_switched)),
        std::ptr::null_mut(),
        None,
        0,
    );
    gtk_box_pack_start(row_spotlight, lbl_spotlight, 1, 1, 0);
    gtk_box_pack_start(row_spotlight, switch_spotlight, 0, 0, 0);
    gtk_box_pack_start(card_tile, row_spotlight, 0, 0, 4);

    let row_tile_now = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    add_anchor_button(
        row_tile_now,
        "Tile All Open Windows Now (Super+G)",
        b"tile-all\0",
        true,
    );
    gtk_box_pack_start(card_tile, row_tile_now, 0, 0, 4);

    // Card 2: Quick Anchor Positions (Edges & Corners)
    let card_anchor = add_section_card(container);
    add_markup_label(card_anchor, "<b>Quick Anchor Sides &amp; Corners</b>", false, 0);
    add_markup_label(
        card_anchor,
        "<span size='small' foreground='#64748B'>Snaps the active window immediately, or drag any titlebar to a screen edge/corner.</span>",
        true,
        2,
    );

    let anchor_rows: &[&[(&str, &'static [u8])]] = &[
        &[
            ("Top-Left", b"anchor top-left\0"),
            ("Top Half", b"anchor top\0"),
            ("Top-Right", b"anchor top-right\0"),
        ],
        &[
            ("Left Half", b"anchor left\0"),
            ("Maximize", b"anchor maximize\0"),
            ("Right Half", b"anchor right\0"),
        ],
        &[
            ("Bottom-Left", b"anchor bottom-left\0"),
            ("Bottom Half", b"anchor bottom\0"),
            ("Bottom-Right", b"anchor bottom-right\0"),
        ],
    ];
    for specs in anchor_rows {
        let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        for &(label, wire) in *specs {
            add_anchor_button(row, label, wire, false);
        }
        gtk_box_pack_start(card_anchor, row, 0, 0, 0);
    }

    let row4 = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    add_anchor_button(row4, "Restore Floating Size", b"float\0", false);
    gtk_box_pack_start(card_anchor, row4, 0, 0, 2);

    // Card 3: Drag-to-Snap & Keyboard Shortcuts Reference
    let card_help = add_section_card(container);
    add_markup_label(
        card_help,
        "<b>Drag-to-Anchor &amp; Keyboard Shortcuts</b>\n\
         <span size='small'>\
         • <b>Mouse Drag Snap:</b> Drag a titlebar to any edge (Left/Right/Top/Bottom) or corner; a teal preview highlights before release. Drag away to restore floating size.\n\
         • <b>Super + Arrows:</b> Step between Left/Right halves, 4 corners, and Maximize.\n\
         • <b>Super + Alt + Arrows:</b> Anchor Left / Right / Top / Bottom half directly.\n\
         • <b>Super + Alt + 1 / 2 / 3 / 4:</b> Anchor Top-Left / Top-Right / Bottom-Left / Bottom-Right corner.\n\
         • <b>Super + G:</b> Tile all open windows into a clean grid.\n\
         • <b>Super + Shift + T:</b> Toggle Auto-Tiling on/off.\n\
         • <b>Super + Alt + 0</b> or <b>Super + BackSpace:</b> Restore window to floating size.\
         </span>",
        true,
        2,
    );

    WM_STATE = Some(WmTabState {
        committed: cfg,
        draft: cfg,
        status_lbl: lbl_status,
        switch_auto,
        switch_spotlight,
        radio_gap_0: r_gap_0,
        radio_gap_8: r_gap_8,
        radio_gap_12: r_gap_12,
        on_change_cb,
    });

    WM_TAB_SYNCING.store(false, Ordering::Release);
    scrolled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gap_preset_and_status_helpers() {
        assert_eq!(nearest_gap_preset(0), 0);
        assert_eq!(nearest_gap_preset(3), 0);
        assert_eq!(nearest_gap_preset(8), 8);
        assert_eq!(nearest_gap_preset(10), 8);
        assert_eq!(nearest_gap_preset(12), 12);
        assert!(format_auto_tile_status(true).contains("Auto-Tiling Active"));
        assert!(format_auto_tile_status(false).contains("Manual Anchoring"));
    }
}
