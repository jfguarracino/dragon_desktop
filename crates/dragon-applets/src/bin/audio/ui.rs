//! Native Rust GTK3 GUI state, shared channel-card builders, and window layout for `bes-audio`.

use std::ffi::c_void;
use std::path::Path;
use std::ptr::addr_of_mut;

use dragon_ui::gtk_sys::*;

use super::backend::{collect_audio_snapshot, sync_config_from_snapshot};
use super::config::AudioSnapshot;
use super::ui_callbacks::{
    on_audio_window_destroy, on_in_dev_changed, on_in_mute_clicked, on_in_port_changed,
    on_in_scale_changed, on_in_step_down, on_in_step_up, on_out_dev_changed, on_out_mute_clicked,
    on_out_port_changed, on_out_scale_changed, on_out_step_down, on_out_step_up,
    on_overdrive_toggled, on_poll_timer, on_refresh_clicked, on_test_sound_clicked,
};
use super::ui_sync::refresh_ui_from_snapshot;

pub struct CardProfileCombo {
    pub card_name: String,
    pub profile_names: Vec<String>,
}

pub struct ChannelWidgets {
    pub lbl_active: *mut c_void,
    pub btn_mute: *mut c_void,
    pub scale: *mut c_void,
    pub lbl_pct: *mut c_void,
    pub combo_dev: *mut c_void,
    pub box_port: *mut c_void,
    pub combo_port: *mut c_void,
    pub dev_names: Vec<String>,
    pub port_names: Vec<String>,
}

pub struct AudioGuiState {
    pub window_open: bool,
    pub updating_ui: bool,
    pub snapshot: AudioSnapshot,
    pub lbl_header_sub: *mut c_void,
    pub out_ui: ChannelWidgets,
    pub chk_overdrive: *mut c_void,
    pub in_ui: ChannelWidgets,
    pub cards_box: *mut c_void,
    pub card_combos: Vec<CardProfileCombo>,
    pub lbl_hw_summary: *mut c_void,
    pub cards_sig: String,
}

static mut GUI_STATE: Option<Box<AudioGuiState>> = None;

pub unsafe fn gui_mut() -> Option<&'static mut AudioGuiState> {
    (*addr_of_mut!(GUI_STATE)).as_deref_mut()
}

pub unsafe fn connect_sig(
    widget: *mut c_void,
    signal: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
    data: *mut c_void,
) {
    g_signal_connect_data(
        widget,
        cstr(signal).as_ptr(),
        Some(to_g_callback(cb)),
        data,
        None,
        0,
    );
}

unsafe fn make_combo_row(
    parent: *mut c_void,
    label: &str,
    on_changed: unsafe extern "C" fn(*mut c_void, *mut c_void),
) -> (*mut c_void, *mut c_void) {
    let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    let lbl = gtk_label_new(cstr(label).as_ptr());
    gtk_widget_set_size_request(lbl, 118, -1);
    gtk_label_set_xalign(lbl, 0.0);
    gtk_box_pack_start(row, lbl, 0, 0, 0);

    let combo = gtk_combo_box_text_new();
    gtk_widget_set_hexpand(combo, 1);
    connect_sig(combo, "changed", on_changed, std::ptr::null_mut());
    gtk_box_pack_start(row, combo, 1, 1, 0);
    gtk_box_pack_start(parent, row, 0, 0, 0);
    (row, combo)
}

struct ChannelCardSpec {
    title: &'static str,
    dev_label: &'static str,
    port_label: &'static str,
    include_overdrive: bool,
    on_mute: unsafe extern "C" fn(*mut c_void, *mut c_void),
    on_step_down: unsafe extern "C" fn(*mut c_void, *mut c_void),
    on_scale: unsafe extern "C" fn(*mut c_void, *mut c_void),
    on_step_up: unsafe extern "C" fn(*mut c_void, *mut c_void),
    on_dev_changed: unsafe extern "C" fn(*mut c_void, *mut c_void),
    on_port_changed: unsafe extern "C" fn(*mut c_void, *mut c_void),
}

unsafe fn build_channel_card(
    main_box: *mut c_void,
    spec: &ChannelCardSpec,
) -> (ChannelWidgets, *mut c_void) {
    let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    set_css_class(card, "card", true);

    let hdr = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    let lbl_title = gtk_label_new(cstr(spec.title).as_ptr());
    set_css_class(lbl_title, "section-title", true);
    gtk_label_set_xalign(lbl_title, 0.0);
    gtk_box_pack_start(hdr, lbl_title, 1, 1, 0);

    let lbl_active = gtk_label_new(c"".as_ptr());
    set_css_class(lbl_active, "header-sub", true);
    gtk_label_set_xalign(lbl_active, 1.0);
    gtk_label_set_ellipsize(lbl_active, PANGO_ELLIPSIZE_END);
    gtk_box_pack_end(hdr, lbl_active, 0, 0, 0);
    gtk_box_pack_start(card, hdr, 0, 0, 0);

    let vol_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    let btn_mute = gtk_button_new_with_label(c"Mute".as_ptr());
    gtk_widget_set_size_request(btn_mute, 78, -1);
    connect_sig(btn_mute, "clicked", spec.on_mute, std::ptr::null_mut());
    gtk_box_pack_start(vol_row, btn_mute, 0, 0, 0);

    let btn_dn = gtk_button_new_with_label(c"-5%".as_ptr());
    connect_sig(btn_dn, "clicked", spec.on_step_down, std::ptr::null_mut());
    gtk_box_pack_start(vol_row, btn_dn, 0, 0, 0);

    let scale = gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, 0.0, 100.0, 1.0);
    gtk_scale_set_draw_value(scale, 0);
    gtk_widget_set_hexpand(scale, 1);
    connect_sig(scale, "value-changed", spec.on_scale, std::ptr::null_mut());
    gtk_box_pack_start(vol_row, scale, 1, 1, 0);

    let btn_up = gtk_button_new_with_label(c"+5%".as_ptr());
    connect_sig(btn_up, "clicked", spec.on_step_up, std::ptr::null_mut());
    gtk_box_pack_start(vol_row, btn_up, 0, 0, 0);

    let lbl_pct = gtk_label_new(c"75%".as_ptr());
    set_css_class(lbl_pct, "vol-readout", true);
    gtk_widget_set_size_request(lbl_pct, 88, -1);
    gtk_label_set_xalign(lbl_pct, 1.0);
    gtk_box_pack_end(vol_row, lbl_pct, 0, 0, 0);
    gtk_box_pack_start(card, vol_row, 0, 0, 0);

    let chk_overdrive = if spec.include_overdrive {
        let chk =
            gtk_check_button_new_with_label(c"Allow volume boost above 100% (up to 150%)".as_ptr());
        connect_sig(chk, "toggled", on_overdrive_toggled, std::ptr::null_mut());
        gtk_box_pack_start(card, chk, 0, 0, 0);
        chk
    } else {
        std::ptr::null_mut()
    };

    let (_, combo_dev) = make_combo_row(card, spec.dev_label, spec.on_dev_changed);
    let (box_port, combo_port) = make_combo_row(card, spec.port_label, spec.on_port_changed);
    gtk_box_pack_start(main_box, card, 0, 0, 0);

    (
        ChannelWidgets {
            lbl_active,
            btn_mute,
            scale,
            lbl_pct,
            combo_dev,
            box_port,
            combo_port,
            dev_names: Vec::new(),
            port_names: Vec::new(),
        },
        chk_overdrive,
    )
}

pub fn launch_gui() {
    unsafe {
        apply_besos_theme();

        let extra_css = cstr(
            ".muted-btn { background-color: #DC2626; color: #FFFFFF; border-color: #B91C1C; font-weight: 700; }\n\
             .vol-readout { font-size: 14px; font-weight: 800; }\n\
             .section-title { font-size: 14px; font-weight: 800; }\n",
        );
        let prov = gtk_css_provider_new();
        gtk_css_provider_load_from_data(prov, extra_css.as_ptr(), -1, std::ptr::null_mut());
        let dpy = gdk_display_get_default();
        if !dpy.is_null() {
            let scr = gdk_display_get_default_screen(dpy);
            if !scr.is_null() {
                gtk_style_context_add_provider_for_screen(
                    scr,
                    prov,
                    GTK_STYLE_PROVIDER_PRIORITY_APPLICATION + 10,
                );
            }
        }

        let win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(win);
        gtk_window_set_title(win, c"Sound Settings".as_ptr());
        gtk_window_set_default_size(win, 740, 620);
        gtk_window_set_position(win, GTK_WIN_POS_CENTER);
        gtk_container_set_border_width(win, 14);

        let loaded_icon_path = [
            "/usr/share/icons/besos/icon-audio.svg",
            "/usr/share/icons/besos/icon-audio.png",
        ]
        .into_iter()
        .find(|p| Path::new(p).exists());
        if let Some(ip) = loaded_icon_path {
            gtk_window_set_icon_from_file(win, cstr(ip).as_ptr(), std::ptr::null_mut());
        }
        connect_sig(win, "destroy", on_audio_window_destroy, std::ptr::null_mut());

        let root_scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(root_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_container_add(win, root_scroll);

        let main_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
        gtk_container_add(root_scroll, main_box);

        let hdr_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        if let Some(ip) = loaded_icon_path {
            let pb = gdk_pixbuf_new_from_file_at_scale(
                cstr(ip).as_ptr(),
                44,
                44,
                1,
                std::ptr::null_mut(),
            );
            if !pb.is_null() {
                gtk_box_pack_start(hdr_row, gtk_image_new_from_pixbuf(pb), 0, 0, 0);
                g_object_unref(pb);
            }
        }

        let hdr_text = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
        let hdr_lbl = gtk_label_new(c"Sound Settings".as_ptr());
        set_css_class(hdr_lbl, "header-title", true);
        gtk_label_set_xalign(hdr_lbl, 0.0);
        gtk_box_pack_start(hdr_text, hdr_lbl, 0, 0, 0);

        let lbl_header_sub = gtk_label_new(c"Detecting audio devices...".as_ptr());
        set_css_class(lbl_header_sub, "header-sub", true);
        gtk_label_set_xalign(lbl_header_sub, 0.0);
        gtk_box_pack_start(hdr_text, lbl_header_sub, 0, 0, 0);
        gtk_box_pack_start(hdr_row, hdr_text, 1, 1, 0);

        let btn_test = gtk_button_new_with_label(c"Test Sound".as_ptr());
        connect_sig(btn_test, "clicked", on_test_sound_clicked, std::ptr::null_mut());
        gtk_box_pack_end(hdr_row, btn_test, 0, 0, 0);

        let btn_refresh = gtk_button_new_with_label(c"Refresh".as_ptr());
        connect_sig(btn_refresh, "clicked", on_refresh_clicked, std::ptr::null_mut());
        gtk_box_pack_end(hdr_row, btn_refresh, 0, 0, 0);
        gtk_box_pack_start(main_box, hdr_row, 0, 0, 0);

        let (out_ui, chk_overdrive) = build_channel_card(
            main_box,
            &ChannelCardSpec {
                title: "Output — Speakers & Headphones",
                dev_label: "Output Device:",
                port_label: "Output Port:",
                include_overdrive: true,
                on_mute: on_out_mute_clicked,
                on_step_down: on_out_step_down,
                on_scale: on_out_scale_changed,
                on_step_up: on_out_step_up,
                on_dev_changed: on_out_dev_changed,
                on_port_changed: on_out_port_changed,
            },
        );
        let (in_ui, _) = build_channel_card(
            main_box,
            &ChannelCardSpec {
                title: "Input — Microphones",
                dev_label: "Input Device:",
                port_label: "Input Port:",
                include_overdrive: false,
                on_mute: on_in_mute_clicked,
                on_step_down: on_in_step_down,
                on_scale: on_in_scale_changed,
                on_step_up: on_in_step_up,
                on_dev_changed: on_in_dev_changed,
                on_port_changed: on_in_port_changed,
            },
        );

        gtk_box_pack_start(main_box, gtk_separator_new(GTK_ORIENTATION_HORIZONTAL), 0, 0, 2);
        let card_hw = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
        set_css_class(card_hw, "bes-section", true);

        let lbl_hw_title = gtk_label_new(c"Hardware Profiles & Audio Drivers".as_ptr());
        set_css_class(lbl_hw_title, "section-title", true);
        gtk_label_set_xalign(lbl_hw_title, 0.0);
        gtk_box_pack_start(card_hw, lbl_hw_title, 0, 0, 0);

        let cards_wrap = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        let cards_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        gtk_box_pack_start(cards_wrap, cards_box, 0, 0, 0);
        gtk_box_pack_start(card_hw, cards_wrap, 0, 0, 0);
        gtk_box_pack_start(card_hw, gtk_separator_new(GTK_ORIENTATION_HORIZONTAL), 0, 0, 2);

        let lbl_hw_summary = gtk_label_new(c"".as_ptr());
        set_css_class(lbl_hw_summary, "header-sub", true);
        gtk_label_set_xalign(lbl_hw_summary, 0.0);
        gtk_label_set_line_wrap(lbl_hw_summary, 1);
        gtk_box_pack_start(card_hw, lbl_hw_summary, 0, 0, 0);

        let lbl_keys = gtk_label_new(
            c"Keyboard shortcuts: Volume Keys · Super+F1 Mute · Super+F2 / Super+F3 Volume -/+ · Super+F4 Mic Mute".as_ptr(),
        );
        set_css_class(lbl_keys, "header-sub", true);
        gtk_label_set_xalign(lbl_keys, 0.0);
        gtk_label_set_line_wrap(lbl_keys, 1);
        gtk_box_pack_start(card_hw, lbl_keys, 0, 0, 0);
        gtk_box_pack_start(main_box, card_hw, 0, 0, 0);

        let snapshot = collect_audio_snapshot();
        sync_config_from_snapshot(&snapshot);

        *addr_of_mut!(GUI_STATE) = Some(Box::new(AudioGuiState {
            window_open: true,
            updating_ui: false,
            snapshot,
            lbl_header_sub,
            out_ui,
            chk_overdrive,
            in_ui,
            cards_box,
            card_combos: Vec::new(),
            lbl_hw_summary,
            cards_sig: String::new(),
        }));

        gtk_widget_show_all(win);
        if let Some(ui) = gui_mut() {
            refresh_ui_from_snapshot(ui, true);
        }

        // Poll every 1s so hardware volume keys, Super+F1..F4, and hotplugged devices sync live
        g_timeout_add(1000, Some(on_poll_timer), std::ptr::null_mut());
        gtk_main();
        *addr_of_mut!(GUI_STATE) = None;
    }
}
