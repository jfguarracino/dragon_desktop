//! Live GTK3 widget synchronization from `AudioSnapshot` for `bes-audio`.

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;

use super::config::{AudioDevice, AudioPort, VOLUME_OVERDRIVE_MAX, VOLUME_SAFE_MAX};
use super::ui::{connect_sig, AudioGuiState, CardProfileCombo, ChannelWidgets};
use super::ui_callbacks::on_card_profile_changed;

unsafe fn set_label(widget: *mut c_void, text: &str) {
    if !widget.is_null() {
        gtk_label_set_text(widget, cstr(text).as_ptr());
    }
}

unsafe fn set_btn_label(widget: *mut c_void, text: &str) {
    if !widget.is_null() {
        gtk_button_set_label(widget, cstr(text).as_ptr());
    }
}

unsafe fn sync_channel_widgets(
    ch: &mut ChannelWidgets,
    vol_mute: (u32, bool),
    devices: &[AudioDevice],
    default_dev: Option<&AudioDevice>,
    empty_label: &str,
    force_rebuild: bool,
) {
    let (volume, muted) = vol_mute;
    gtk_range_set_value(ch.scale, volume as f64);
    let pct_txt = if muted {
        format!("{}% (Muted)", volume)
    } else {
        format!("{}%", volume)
    };
    set_label(ch.lbl_pct, &pct_txt);
    set_btn_label(ch.btn_mute, if muted { "Unmute" } else { "Mute" });
    set_css_class(ch.btn_mute, "muted-btn", muted);

    if let Some(dev) = default_dev {
        set_label(ch.lbl_active, &dev.display_label());
    } else {
        set_label(ch.lbl_active, empty_label);
    }

    let new_names: Vec<String> = devices.iter().map(|d| d.name.clone()).collect();
    if force_rebuild || new_names != ch.dev_names {
        gtk_combo_box_text_remove_all(ch.combo_dev);
        for d in devices {
            gtk_combo_box_text_append_text(ch.combo_dev, cstr(&d.display_label()).as_ptr());
        }
        ch.dev_names = new_names;
    }
    if !devices.is_empty() {
        let active_idx = devices.iter().position(|d| d.is_default).unwrap_or(0);
        gtk_combo_box_set_active(ch.combo_dev, active_idx as i32);
        gtk_widget_set_sensitive(ch.combo_dev, 1);
    } else {
        gtk_widget_set_sensitive(ch.combo_dev, 0);
    }

    let ports: &[AudioPort] = default_dev.map(|d| d.ports.as_slice()).unwrap_or(&[]);
    let port_keys: Vec<String> = ports.iter().map(|p| p.name.clone()).collect();
    if ports.len() > 1 {
        if force_rebuild || port_keys != ch.port_names {
            gtk_combo_box_text_remove_all(ch.combo_port);
            for p in ports {
                let lbl = if p.available {
                    p.description.clone()
                } else {
                    format!("{} (Unplugged)", p.description)
                };
                gtk_combo_box_text_append_text(ch.combo_port, cstr(&lbl).as_ptr());
            }
            ch.port_names = port_keys;
        }
        let active_p = default_dev
            .and_then(|d| d.active_port.as_deref())
            .unwrap_or("");
        let pidx = ports.iter().position(|p| p.name == active_p).unwrap_or(0);
        gtk_combo_box_set_active(ch.combo_port, pidx as i32);
        gtk_widget_show(ch.box_port);
    } else {
        ch.port_names.clear();
        gtk_widget_hide(ch.box_port);
    }
}

unsafe fn rebuild_card_profiles_ui(ui: &mut AudioGuiState) {
    let parent = gtk_widget_get_parent(ui.cards_box);
    if !parent.is_null() {
        gtk_widget_destroy(ui.cards_box);
        ui.cards_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        gtk_box_pack_start(parent, ui.cards_box, 0, 0, 0);
    }
    ui.card_combos.clear();

    if ui.snapshot.cards.is_empty() {
        let msg = if ui.snapshot.audit.alsa_cards.is_empty() {
            "No hardware sound cards detected yet. Plug in a USB/HDMI/Bluetooth audio device and click Refresh."
        } else {
            "Using direct ALSA hardware controls."
        };
        let lbl = gtk_label_new(cstr(msg).as_ptr());
        set_css_class(lbl, "header-sub", true);
        gtk_label_set_xalign(lbl, 0.0);
        gtk_label_set_line_wrap(lbl, 1);
        gtk_box_pack_start(ui.cards_box, lbl, 0, 0, 0);
        gtk_widget_show_all(ui.cards_box);
        return;
    }

    for (idx, card) in ui.snapshot.cards.iter().enumerate() {
        let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        let title_text = format!("{} [{}]", card.description, card.bus.to_uppercase());
        let lbl = gtk_label_new(cstr(&title_text).as_ptr());
        gtk_label_set_xalign(lbl, 0.0);
        gtk_label_set_ellipsize(lbl, PANGO_ELLIPSIZE_END);
        gtk_widget_set_hexpand(lbl, 1);
        gtk_box_pack_start(row, lbl, 1, 1, 0);

        let combo = gtk_combo_box_text_new();
        gtk_widget_set_size_request(combo, 280, -1);
        let mut prof_names = Vec::new();
        let mut active_idx: i32 = 0;
        for (p_idx, p) in card.profiles.iter().enumerate() {
            let label = if p.available {
                p.description.clone()
            } else {
                format!("{} (Unplugged)", p.description)
            };
            gtk_combo_box_text_append_text(combo, cstr(&label).as_ptr());
            if p.name == card.active_profile {
                active_idx = p_idx as i32;
            }
            prof_names.push(p.name.clone());
        }
        gtk_combo_box_set_active(combo, active_idx);
        connect_sig(combo, "changed", on_card_profile_changed, idx as *mut c_void);
        gtk_box_pack_end(row, combo, 0, 0, 0);
        gtk_box_pack_start(ui.cards_box, row, 0, 0, 0);

        ui.card_combos.push(CardProfileCombo {
            card_name: card.name.clone(),
            profile_names: prof_names,
        });
    }
    gtk_widget_show_all(ui.cards_box);
}

pub unsafe fn refresh_ui_from_snapshot(ui: &mut AudioGuiState, force_rebuild: bool) {
    ui.updating_ui = true;

    let out_cnt = ui.snapshot.outputs.len();
    let in_cnt = ui.snapshot.inputs.len();
    set_label(
        ui.lbl_header_sub,
        &format!(
            "{}  ·  {} output{}  ·  {} microphone{}",
            ui.snapshot.backend.label(),
            out_cnt,
            if out_cnt == 1 { "" } else { "s" },
            in_cnt,
            if in_cnt == 1 { "" } else { "s" },
        ),
    );

    let max_vol = if ui.snapshot.allow_overdrive {
        VOLUME_OVERDRIVE_MAX as f64
    } else {
        VOLUME_SAFE_MAX as f64
    };
    gtk_range_set_range(ui.out_ui.scale, 0.0, max_vol);
    gtk_toggle_button_set_active(ui.chk_overdrive, i32::from(ui.snapshot.allow_overdrive));

    let def_out = ui.snapshot.default_output().cloned();
    sync_channel_widgets(
        &mut ui.out_ui,
        (ui.snapshot.default_output_volume, ui.snapshot.default_output_muted),
        &ui.snapshot.outputs,
        def_out.as_ref(),
        "No output device detected",
        force_rebuild,
    );

    let def_in = ui.snapshot.default_input().cloned();
    sync_channel_widgets(
        &mut ui.in_ui,
        (ui.snapshot.default_input_volume, ui.snapshot.default_input_muted),
        &ui.snapshot.inputs,
        def_in.as_ref(),
        "No microphone input detected",
        force_rebuild,
    );

    let new_cards_sig = ui
        .snapshot
        .cards
        .iter()
        .map(|c| format!("{}={}", c.name, c.active_profile))
        .collect::<Vec<_>>()
        .join("|");
    if force_rebuild || new_cards_sig != ui.cards_sig {
        ui.cards_sig = new_cards_sig;
        rebuild_card_profiles_ui(ui);
    }

    let drv_str = if ui.snapshot.audit.kernel_drivers.is_empty() {
        "ALSA/PipeWire".to_string()
    } else {
        ui.snapshot.audit.kernel_drivers.join(", ")
    };
    let fw_str = if ui.snapshot.audit.firmware_present.is_empty() {
        "Standard HDA/USB".to_string()
    } else {
        ui.snapshot.audit.firmware_present.join(", ")
    };
    set_label(
        ui.lbl_hw_summary,
        &format!(
            "Drivers: {}  ·  Firmware: {}  ·  ACP: {}",
            drv_str,
            fw_str,
            if ui.snapshot.audit.has_alsa_card_profiles {
                "Ready"
            } else {
                "Fallback"
            }
        ),
    );

    ui.updating_ui = false;
}
