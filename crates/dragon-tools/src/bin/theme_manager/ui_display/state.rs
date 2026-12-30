//! Display Settings GTK UI state, monitor card construction, and control synchronization.

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;
use dragon_common::brightness::{get_current_brightness, BrightnessInfo};

use crate::display::*;

use super::callbacks::on_click_monitor_card;

pub(super) const REVERT_TIMEOUT_SECS: u32 = 15;

/// UI state exclusively powering the standalone **Display Settings** window.
pub(crate) struct DisplayUiState {
    pub(crate) is_syncing: bool,
    pub(crate) display_config: DisplayConfig,
    pub(crate) last_applied_config: DisplayConfig,
    pub(crate) selected_display_idx: usize,
    pub(crate) last_brightness_pct: u32,
    pub(crate) has_pending_changes: bool,
    pub(crate) revert_countdown_secs: u32,
    pub(crate) poll_tick: u32,
    pub(crate) last_connected_names: Vec<String>,

    /// Hardware options currently populated into `combo_disp_res` and `combo_disp_rate`.
    pub(crate) current_res_options: Vec<(u32, u32)>,
    pub(crate) current_rate_options: Vec<u32>,

    pub(crate) lbl_disp_summary: *mut c_void,
    pub(crate) combo_disp_mode: *mut c_void,
    pub(crate) scale_brightness: *mut c_void,
    pub(crate) lbl_brightness_pct: *mut c_void,
    pub(crate) lbl_brightness_mode: *mut c_void,
    pub(crate) box_arrangement: *mut c_void,
    pub(crate) combo_select_display: *mut c_void,
    pub(crate) lbl_selected_disp_title: *mut c_void,
    pub(crate) switch_disp_active: *mut c_void,
    pub(crate) btn_disp_primary: *mut c_void,
    pub(crate) lbl_disp_primary_tag: *mut c_void,
    pub(crate) combo_disp_res: *mut c_void,
    pub(crate) combo_disp_rate: *mut c_void,
    pub(crate) combo_disp_rot: *mut c_void,
    pub(crate) combo_disp_scale: *mut c_void,
    pub(crate) lbl_disp_status: *mut c_void,
    pub(crate) box_revert_bar: *mut c_void,
    pub(crate) lbl_revert_prompt: *mut c_void,

    pub(crate) event_monitor_boxes: Vec<*mut c_void>,
    pub(crate) box_monitor_cards: Vec<*mut c_void>,
    pub(crate) lbl_monitor_cards_info: Vec<*mut c_void>,
}

pub(crate) static mut DISPLAY_UI: Option<DisplayUiState> = None;

pub(crate) unsafe fn set_status_text(s: &DisplayUiState, msg: &str) {
    gtk_label_set_text(s.lbl_disp_status, cstr(msg).as_ptr());
}

pub(super) unsafe fn apply_brightness_labels(
    s: &mut DisplayUiState,
    info: &BrightnessInfo,
    update_slider: bool,
) {
    if update_slider {
        s.is_syncing = true;
        gtk_range_set_value(s.scale_brightness, info.pct as f64);
    }
    s.last_brightness_pct = info.pct;
    gtk_label_set_markup(
        s.lbl_brightness_pct,
        cstr(&format!("<span font_weight='bold'>{}%</span>", info.pct)).as_ptr(),
    );
    gtk_label_set_text(s.lbl_brightness_mode, cstr(&info.backend.display_label()).as_ptr());
    if update_slider {
        s.is_syncing = false;
    }
}

pub(crate) unsafe fn sync_brightness_widgets() {
    if let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) {
        let info = get_current_brightness();
        apply_brightness_labels(s, &info, true);
    }
}

/// Dynamically destroys and rebuilds the Monitor Arrangement cards and `Select Monitor` dropdown
/// so newly hotplugged HDMI/DP/VGA displays appear immediately without reopening the app.
pub(crate) unsafe fn rebuild_monitor_widgets() {
    let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) else {
        return;
    };
    let prev_sync = s.is_syncing;
    s.is_syncing = true;

    for ev_box in s.event_monitor_boxes.drain(..) {
        gtk_widget_destroy(ev_box);
    }
    s.box_monitor_cards.clear();
    s.lbl_monitor_cards_info.clear();

    for idx in 0..s.display_config.displays.len().min(6) {
        let ev_box = gtk_event_box_new();
        gtk_event_box_set_visible_window(ev_box, 0);

        let m_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
        set_css_class(m_card, "display-monitor-card", true);
        gtk_container_add(ev_box, m_card);

        let lbl_info = gtk_label_new(std::ptr::null());
        gtk_label_set_xalign(lbl_info, 0.0);
        gtk_box_pack_start(m_card, lbl_info, 1, 1, 2);

        g_signal_connect_data(
            ev_box,
            c"button-press-event".as_ptr(),
            Some(to_g_callback_draw(on_click_monitor_card)),
            idx as *mut c_void,
            None,
            0,
        );

        s.event_monitor_boxes.push(ev_box);
        s.box_monitor_cards.push(m_card);
        s.lbl_monitor_cards_info.push(lbl_info);
        gtk_box_pack_start(s.box_arrangement, ev_box, 1, 1, 2);
    }
    gtk_widget_show_all(s.box_arrangement);

    gtk_combo_box_text_remove_all(s.combo_select_display);
    for d in &s.display_config.displays {
        let role = if d.is_primary { "Primary" } else { "Secondary" };
        let item_text = if d.make_model.is_empty() {
            format!("{} ({role})", d.name)
        } else {
            format!("{} — {} ({role})", d.name, d.make_model)
        };
        gtk_combo_box_text_append_text(s.combo_select_display, cstr(&item_text).as_ptr());
    }

    s.is_syncing = prev_sync;
}

unsafe fn sync_resolution_and_rate_combos(s: &mut DisplayUiState, curr: &DisplayInfo) {
    let res_options = resolutions_for_display(curr);
    s.current_res_options = res_options.clone();
    gtk_combo_box_text_remove_all(s.combo_disp_res);
    let mut res_idx: i32 = 0;
    for (idx, &(w, h)) in res_options.iter().enumerate() {
        let label = format_resolution_label(w, h, curr.preferred_resolution);
        gtk_combo_box_text_append_text(s.combo_disp_res, cstr(&label).as_ptr());
        if curr.resolution == (w, h) {
            res_idx = idx as i32;
        }
    }
    gtk_combo_box_set_active(s.combo_disp_res, res_idx);

    let rate_options = refresh_rates_for_resolution(curr, curr.resolution.0, curr.resolution.1);
    s.current_rate_options = rate_options.clone();
    gtk_combo_box_text_remove_all(s.combo_disp_rate);
    let mut rate_idx: i32 = 0;
    for (idx, &rate) in rate_options.iter().enumerate() {
        gtk_combo_box_text_append_text(s.combo_disp_rate, cstr(&format!("{rate} Hz")).as_ptr());
        if curr.refresh_rate == rate {
            rate_idx = idx as i32;
        }
    }
    gtk_combo_box_set_active(s.combo_disp_rate, rate_idx);
}

pub(crate) unsafe fn update_display_controls_from_state() {
    let Some(ref mut s) = *std::ptr::addr_of_mut!(DISPLAY_UI) else {
        return;
    };
    s.is_syncing = true;

    let num_displays = s.display_config.displays.len();
    let connected_count = s.display_config.displays.iter().filter(|d| d.connected).count();

    let mode_desc = match s.display_config.mode {
        DisplayLayoutMode::Single => "Single Display",
        DisplayLayoutMode::Mirrored => "Mirrored (Duplicate)",
        DisplayLayoutMode::Expanded => "Expanded Desktop (Extend)",
    };
    let summary_text = format!(
        "<span font_weight='bold' size='medium'>{} Connected {}</span>  <span size='small'>• Mode: <b>{}</b> • Primary: <b>{}</b></span>",
        connected_count,
        if connected_count == 1 { "Display" } else { "Displays" },
        mode_desc,
        escape_markup(&s.display_config.primary)
    );
    gtk_label_set_markup(s.lbl_disp_summary, cstr(&summary_text).as_ptr());

    let mode_idx = i32::from(s.display_config.mode == DisplayLayoutMode::Mirrored);
    gtk_combo_box_set_active(s.combo_disp_mode, mode_idx);
    gtk_widget_set_sensitive(s.combo_disp_mode, i32::from(connected_count > 1));

    if s.selected_display_idx >= num_displays {
        s.selected_display_idx = 0;
    }
    let sel_idx = s.selected_display_idx;

    if let Some(curr) = s.display_config.displays.get(sel_idx).cloned() {
        let model_suffix = if curr.make_model.is_empty() {
            String::new()
        } else {
            format!(" · {}", escape_markup(&curr.make_model))
        };
        let title_text = format!(
            "<span font_weight='bold' size='medium'>Selected: {}{}</span> <span size='small'>({})</span>",
            escape_markup(&curr.name),
            model_suffix,
            if curr.is_primary { "Primary Output" } else { "Secondary Output" }
        );
        gtk_label_set_markup(s.lbl_selected_disp_title, cstr(&title_text).as_ptr());
        gtk_combo_box_set_active(s.combo_select_display, sel_idx as i32);

        let enabled_count = s.display_config.displays.iter().filter(|d| d.enabled).count();
        gtk_switch_set_active(s.switch_disp_active, i32::from(curr.enabled));
        gtk_widget_set_sensitive(
            s.switch_disp_active,
            i32::from(!(curr.enabled && enabled_count <= 1)),
        );

        let (sys_acc, sys_dark) = dragon_common::accent::load_active_system_accent();
        let prim_bg = sys_acc.hex_for_theme(sys_dark);
        let prim_fg = dragon_ui::system_status::rollout_accent_fg_hex(prim_bg, sys_dark);
        let prim_markup = format!(
            "<span background='{prim_bg}' foreground='{prim_fg}' font_weight='bold'> ★ PRIMARY </span>"
        );
        if curr.is_primary {
            gtk_label_set_markup(s.lbl_disp_primary_tag, cstr(&prim_markup).as_ptr());
            gtk_button_set_label(s.btn_disp_primary, c"★ Primary Display".as_ptr());
            gtk_widget_set_sensitive(s.btn_disp_primary, 0);
        } else {
            gtk_label_set_markup(s.lbl_disp_primary_tag, c"<span>Secondary</span>".as_ptr());
            gtk_button_set_label(s.btn_disp_primary, c"★ Make Primary".as_ptr());
            gtk_widget_set_sensitive(s.btn_disp_primary, i32::from(curr.enabled));
        }

        sync_resolution_and_rate_combos(s, &curr);

        let rot_idx = match curr.rotation {
            DisplayRotation::Normal => 0,
            DisplayRotation::Clockwise90 => 1,
            DisplayRotation::Inverted180 => 2,
            DisplayRotation::CounterClockwise270 => 3,
        };
        gtk_combo_box_set_active(s.combo_disp_rot, rot_idx);

        let scale_idx = STANDARD_SCALES
            .iter()
            .position(|&(val, _)| (curr.scale - val).abs() < 0.05)
            .unwrap_or(0) as i32;
        gtk_combo_box_set_active(s.combo_disp_scale, scale_idx);
    }

    for (i, d) in s.display_config.displays.iter().enumerate() {
        if i >= s.lbl_monitor_cards_info.len() {
            break;
        }
        let is_sel = i == sel_idx;
        let card_lbl = s.lbl_monitor_cards_info[i];
        let card_box = s.box_monitor_cards[i];

        let (sys_acc, sys_dark) = dragon_common::accent::load_active_system_accent();
        let prim_bg = sys_acc.hex_for_theme(sys_dark);
        let prim_fg = dragon_ui::system_status::rollout_accent_fg_hex(prim_bg, sys_dark);
        let primary_badge = if d.is_primary {
            format!(" <span background='{prim_bg}' foreground='{prim_fg}' font_weight='bold'> ★ PRIMARY </span>")
        } else {
            String::new()
        };
        let status_badge = if !d.enabled {
            " <span foreground='#EF4444' font_weight='bold'>[OFF]</span>"
        } else {
            ""
        };
        let model_line = if d.make_model.is_empty() {
            String::new()
        } else {
            format!("\n<span size='small'>{}</span>", escape_markup(&d.make_model))
        };
        let rot_label = match d.rotation {
            DisplayRotation::Normal => "0°",
            DisplayRotation::Clockwise90 => "90°",
            DisplayRotation::Inverted180 => "180°",
            DisplayRotation::CounterClockwise270 => "270°",
        };

        let card_markup = format!(
            "<span font_weight='bold' size='medium'>{}</span>{}{}{}\n\
            <span><b>{} × {}</b> @ {} Hz · Scale {:.0}% · {}</span>\n\
            <span size='small'>Position: ({}, {})</span>",
            escape_markup(&d.name),
            primary_badge,
            status_badge,
            model_line,
            d.resolution.0,
            d.resolution.1,
            d.refresh_rate,
            d.scale * 100.0,
            rot_label,
            d.position.0,
            d.position.1,
        );
        gtk_label_set_markup(card_lbl, cstr(&card_markup).as_ptr());

        set_css_class(card_box, "display-monitor-card-disabled", !d.enabled);
        set_css_class(card_box, "display-monitor-card-selected", d.enabled && is_sel);
        set_css_class(card_box, "display-monitor-card", d.enabled && !is_sel);
    }

    s.is_syncing = false;
}
