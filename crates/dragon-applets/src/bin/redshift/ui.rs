//! GTK3 configuration window layout for `bes-redshift`.

use std::ffi::c_void;
use std::path::Path;
use std::ptr;

use dragon_ui::gtk_sys::*;

use crate::config::{
    intensity_to_kelvin, should_filter_be_active, warmth_descriptor, RedshiftConfig,
};
use crate::ui_callbacks::{
    on_rs_apply_clicked, on_rs_mode_toggled, on_rs_save_clicked, on_scale_changed,
    on_switch_state_set, set_ui_state, RedshiftUiState,
};

unsafe fn add_action_button(
    parent: *mut c_void,
    label: &str,
    css_class: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
) {
    let btn = gtk_button_new_with_label(cstr(label).as_ptr());
    set_css_class(btn, css_class, true);
    gtk_box_pack_start(parent, btn, 1, 1, 0);
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(cb)),
        ptr::null_mut(),
        None,
        0,
    );
}

pub fn launch_gui(initial_cfg: RedshiftConfig) {
    unsafe {
        apply_besos_theme();

        let win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(win);
        gtk_window_set_title(win, c"BesOS Redshift & Night Light".as_ptr());
        gtk_window_set_default_size(win, 480, 520);
        gtk_window_set_position(win, GTK_WIN_POS_CENTER);
        gtk_container_set_border_width(win, 20);

        for icon_path in [
            "/usr/share/icons/besos/icon-redshift.svg",
            "/usr/share/icons/besos/icon-redshift.png",
        ] {
            if Path::new(icon_path).exists() {
                gtk_window_set_icon_from_file(win, cstr(icon_path).as_ptr(), ptr::null_mut());
                break;
            }
        }

        g_signal_connect_data(
            win,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_window_destroy)),
            ptr::null_mut(),
            None,
            0,
        );

        let root_scroll = gtk_scrolled_window_new(ptr::null_mut(), ptr::null_mut());
        gtk_scrolled_window_set_policy(root_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_container_add(win, root_scroll);

        let main_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 14);
        gtk_container_add(root_scroll, main_box);

        let title_lbl = gtk_label_new(c"Redshift & Night Light".as_ptr());
        set_css_class(title_lbl, "header-title", true);
        gtk_label_set_xalign(title_lbl, 0.0);
        gtk_box_pack_start(main_box, title_lbl, 0, 0, 0);

        let sub_lbl = gtk_label_new(
            c"Relieve eye strain and improve sleep by filtering screen blue light.".as_ptr(),
        );
        set_css_class(sub_lbl, "header-sub", true);
        gtk_label_set_xalign(sub_lbl, 0.0);
        gtk_box_pack_start(main_box, sub_lbl, 0, 0, 0);

        // Master enablement switch
        let card1 = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 16);
        set_css_class(card1, "bes-section", true);
        gtk_box_pack_start(main_box, card1, 0, 0, 0);

        let enable_lbl = gtk_label_new(c"Enable Night Light Filter".as_ptr());
        gtk_label_set_xalign(enable_lbl, 0.0);
        gtk_box_pack_start(card1, enable_lbl, 1, 1, 0);

        let is_active_init = initial_cfg.enabled && initial_cfg.mode != "off";
        let sw_enabled = gtk_switch_new();
        gtk_switch_set_active(sw_enabled, if is_active_init { 1 } else { 0 });
        gtk_box_pack_end(card1, sw_enabled, 0, 0, 0);

        // Warmth intensity slider
        let card2 = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        set_css_class(card2, "card", true);
        gtk_box_pack_start(main_box, card2, 0, 0, 0);

        let slider_hdr = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_box_pack_start(card2, slider_hdr, 0, 0, 0);

        let col_lbl = gtk_label_new(c"Color Warmth:".as_ptr());
        gtk_label_set_xalign(col_lbl, 0.0);
        gtk_box_pack_start(slider_hdr, col_lbl, 0, 0, 0);

        let kelvin = intensity_to_kelvin(initial_cfg.intensity);
        let val_text = format!(
            "{}% ({}K — {})",
            initial_cfg.intensity,
            kelvin,
            warmth_descriptor(initial_cfg.intensity)
        );
        let val_lbl = gtk_label_new(cstr(&val_text).as_ptr());
        gtk_label_set_xalign(val_lbl, 1.0);
        gtk_box_pack_end(slider_hdr, val_lbl, 1, 1, 0);

        let scale = gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, 0.0, 100.0, 1.0);
        gtk_range_set_value(scale, initial_cfg.intensity as f64);
        gtk_scale_set_draw_value(scale, 0);
        gtk_box_pack_start(card2, scale, 0, 0, 2);

        let range_labels = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_box_pack_start(card2, range_labels, 0, 0, 0);

        let bluer_lbl = gtk_label_new(ptr::null());
        gtk_label_set_markup(
            bluer_lbl,
            c"<span size='small' foreground='#0284C7'>◀ Bluer (6500K)</span>".as_ptr(),
        );
        gtk_label_set_xalign(bluer_lbl, 0.0);
        gtk_box_pack_start(range_labels, bluer_lbl, 1, 1, 0);

        let redder_lbl = gtk_label_new(ptr::null());
        gtk_label_set_markup(
            redder_lbl,
            c"<span size='small' foreground='#E11D48'>Redder (2500K) ▶</span>".as_ptr(),
        );
        gtk_label_set_xalign(redder_lbl, 1.0);
        gtk_box_pack_end(range_labels, redder_lbl, 1, 1, 0);

        gtk_widget_set_sensitive(scale, if is_active_init { 1 } else { 0 });
        g_signal_connect_data(
            scale,
            c"value-changed".as_ptr(),
            Some(to_g_callback(on_scale_changed)),
            ptr::null_mut(),
            None,
            0,
        );

        // Schedule & activation mode
        gtk_box_pack_start(main_box, gtk_separator_new(GTK_ORIENTATION_HORIZONTAL), 0, 0, 0);

        let card3 = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        set_css_class(card3, "bes-section", true);
        gtk_box_pack_start(main_box, card3, 0, 0, 0);

        let mode_hdr = gtk_label_new(ptr::null());
        gtk_label_set_markup(mode_hdr, c"<b>Schedule &amp; Activation Mode</b>".as_ptr());
        gtk_label_set_xalign(mode_hdr, 0.0);
        gtk_box_pack_start(card3, mode_hdr, 0, 0, 0);

        let r_off = gtk_radio_button_new_with_label(
            ptr::null_mut(),
            c"Off (Filter Disabled) — Default".as_ptr(),
        );
        let r_always = gtk_radio_button_new_with_label_from_widget(
            r_off,
            c"Always On (Filter stays active 24/7)".as_ptr(),
        );
        let r_fixed = gtk_radio_button_new_with_label_from_widget(
            r_off,
            c"Fixed Schedule (Set custom start and end times)".as_ptr(),
        );
        let r_system = gtk_radio_button_new_with_label_from_widget(
            r_off,
            c"System Time (Adjust automatically based on nighttime)".as_ptr(),
        );
        for radio in [r_off, r_always, r_fixed, r_system] {
            gtk_box_pack_start(card3, radio, 0, 0, 2);
        }

        let active_radio = match initial_cfg.mode.as_str() {
            "off" => r_off,
            "always" => r_always,
            "fixed" => r_fixed,
            "system_time" => r_system,
            _ if !initial_cfg.enabled => r_off,
            _ => r_always,
        };
        gtk_toggle_button_set_active(active_radio, 1);

        let box_fixed = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        gtk_box_pack_start(card3, box_fixed, 0, 0, 4);
        gtk_box_pack_start(box_fixed, gtk_label_new(c"Start:".as_ptr()), 0, 0, 0);
        let ent_start = gtk_entry_new();
        gtk_entry_set_text(ent_start, cstr(&initial_cfg.start_time).as_ptr());
        gtk_box_pack_start(box_fixed, ent_start, 0, 0, 0);
        gtk_box_pack_start(box_fixed, gtk_label_new(c"End:".as_ptr()), 0, 0, 0);
        let ent_end = gtk_entry_new();
        gtk_entry_set_text(ent_end, cstr(&initial_cfg.end_time).as_ptr());
        gtk_box_pack_start(box_fixed, ent_end, 0, 0, 0);

        let is_fixed = initial_cfg.mode == "fixed" && is_active_init;
        gtk_widget_set_sensitive(box_fixed, if is_fixed { 1 } else { 0 });

        for radio in [r_off, r_always, r_fixed, r_system] {
            g_signal_connect_data(
                radio,
                c"toggled".as_ptr(),
                Some(to_g_callback(on_rs_mode_toggled)),
                ptr::null_mut(),
                None,
                0,
            );
        }
        g_signal_connect_data(
            sw_enabled,
            c"state-set".as_ptr(),
            Some(to_g_callback_switch(on_switch_state_set)),
            ptr::null_mut(),
            None,
            0,
        );

        let init_status = if !is_active_init {
            "Night light is OFF (6500K neutral).".to_string()
        } else if should_filter_be_active(&initial_cfg) {
            format!("Blue-light filter active: {}K ({}%)", kelvin, initial_cfg.intensity)
        } else {
            format!("Scheduled ({}K during night hours).", kelvin)
        };
        let label_status = gtk_label_new(cstr(&init_status).as_ptr());
        gtk_label_set_xalign(label_status, 0.5);
        gtk_box_pack_start(main_box, label_status, 0, 0, 2);

        let btn_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        gtk_box_pack_start(main_box, btn_box, 0, 0, 4);
        add_action_button(btn_box, "Preview / Apply", "secondary-btn", on_rs_apply_clicked);
        add_action_button(btn_box, "Apply & Save Settings", "accent-btn", on_rs_save_clicked);

        set_ui_state(RedshiftUiState {
            switch_enabled: sw_enabled,
            scale_intensity: scale,
            label_intensity: val_lbl,
            radio_off: r_off,
            radio_always: r_always,
            radio_fixed: r_fixed,
            radio_system: r_system,
            entry_start: ent_start,
            entry_end: ent_end,
            box_fixed_times: box_fixed,
            label_status,
        });

        gtk_widget_show_all(win);
        gtk_main();
    }
}
