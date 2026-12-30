//! Standalone GTK3 **Display Settings** window construction.

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;

use crate::display::*;
use crate::ui_display::*;

use super::cli_interactive::run_cli_interactive;

unsafe fn make_styled_btn(
    label: &str,
    css_class: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
) -> *mut c_void {
    let btn = gtk_button_new_with_label(cstr(label).as_ptr());
    set_css_class(btn, css_class, true);
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(cb)),
        std::ptr::null_mut(),
        None,
        0,
    );
    btn
}

unsafe fn attach_grid_label(grid: *mut c_void, markup: &str, col: i32, row: i32) {
    let lbl = gtk_label_new(std::ptr::null());
    gtk_label_set_markup(lbl, cstr(markup).as_ptr());
    gtk_label_set_xalign(lbl, 0.0);
    gtk_grid_attach(grid, lbl, col, row, 1, 1);
}

unsafe fn connect_changed(
    widget: *mut c_void,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
) {
    g_signal_connect_data(
        widget,
        c"changed".as_ptr(),
        Some(to_g_callback(cb)),
        std::ptr::null_mut(),
        None,
        0,
    );
}

/// Launches the standalone GTK3 **Display Settings** window.
///
/// Fits all display controls plus a pinned Apply/Revert footer cleanly on `1280×800`
/// and `1366×768` laptops without hiding controls below a scroll fold.
pub fn run_display_gui() -> anyhow::Result<()> {
    unsafe {
        g_set_prgname(c"bes-display".as_ptr());
    }
    if !is_gui_available() {
        println!("Graphical display not available. Running in command-line mode.\n");
        return run_cli_interactive();
    }

    apply_besos_theme();
    let (sys_acc, sys_dark) = dragon_common::accent::load_active_system_accent();
    let acc_hex = sys_acc.hex_for_theme(sys_dark);
    let acc_rgb = dragon_ui::color::ColorRgb::from_hex(acc_hex)
        .unwrap_or(dragon_ui::color::ColorRgb { r: 0, g: 168, b: 150 });
    apply_css_for_screen(&format!(
        "
        .display-compact-card {{
            padding: 8px 12px;
        }}
        .display-footer {{
            padding: 8px 4px 2px 4px;
        }}
        .display-revert-bar {{
            background-color: rgba({}, {}, {}, 0.16);
            border: 1px solid {acc_hex};
            border-radius: 10px;
            padding: 7px 12px;
        }}
        ",
        acc_rgb.r, acc_rgb.g, acc_rgb.b
    ));

    let display_config = detect_system_displays();
    let last_applied_config = display_config.clone();
    let last_connected_names: Vec<String> = display_config
        .displays
        .iter()
        .map(|d| d.name.clone())
        .collect();

    unsafe {
        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(window);
        gtk_window_set_title(window, c"Display Settings".as_ptr());

        for path in [
            dragon_common::paths::resolve_icon_svg("icon-display"),
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../assets/icons/icon-display.svg"
            )
            .to_string(),
        ] {
            if std::path::Path::new(&path).exists() {
                gtk_window_set_icon_from_file(window, cstr(&path).as_ptr(), std::ptr::null_mut());
                break;
            }
        }

        gtk_window_set_default_size(window, 980, 620);
        gtk_window_set_position(window, GTK_WIN_POS_CENTER);
        gtk_container_set_border_width(window, 10);
        g_signal_connect_data(
            window,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_display_window_destroy)),
            std::ptr::null_mut(),
            None,
            0,
        );

        let outer_vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        gtk_container_add(window, outer_vbox);

        let scroll_root = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(scroll_root, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_box_pack_start(outer_vbox, scroll_root, 1, 1, 0);

        let page_displays = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
        gtk_container_set_border_width(page_displays, 2);
        gtk_container_add(scroll_root, page_displays);

        // Header
        let disp_header = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        gtk_box_pack_start(page_displays, disp_header, 0, 0, 0);
        if let Some(icon_w) = load_scaled_icon_widget(&["icon-display.svg"], 30) {
            gtk_box_pack_start(disp_header, icon_w, 0, 0, 0);
        }

        let disp_title_col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
        gtk_box_pack_start(disp_header, disp_title_col, 1, 1, 0);

        let lbl_disp_title = gtk_label_new(c"Display Configuration & Layout".as_ptr());
        gtk_label_set_xalign(lbl_disp_title, 0.0);
        set_css_class(lbl_disp_title, "header-title", true);
        gtk_box_pack_start(disp_title_col, lbl_disp_title, 0, 0, 0);

        let lbl_disp_sub = gtk_label_new(
            c"Configure connected monitors, multi-display layout, resolution, refresh rate, rotation, and UI scale.".as_ptr(),
        );
        gtk_label_set_xalign(lbl_disp_sub, 0.0);
        gtk_label_set_line_wrap(lbl_disp_sub, 1);
        set_css_class(lbl_disp_sub, "header-sub", true);
        gtk_box_pack_start(disp_title_col, lbl_disp_sub, 0, 0, 0);

        let btn_detect = make_styled_btn("↺ Detect Displays", "secondary-btn", on_click_detect_displays);
        gtk_widget_set_valign(btn_detect, GTK_ALIGN_CENTER);
        gtk_box_pack_start(disp_header, btn_detect, 0, 0, 0);

        // Display Summary & Multi-Display Mode Strip
        let card_disp_summary = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        set_css_class(card_disp_summary, "bes-section", true);
        gtk_box_pack_start(page_displays, card_disp_summary, 0, 0, 0);

        let lbl_disp_summary = gtk_label_new(std::ptr::null());
        gtk_label_set_xalign(lbl_disp_summary, 0.0);
        gtk_label_set_ellipsize(lbl_disp_summary, PANGO_ELLIPSIZE_END);
        gtk_box_pack_start(card_disp_summary, lbl_disp_summary, 1, 1, 2);
        gtk_box_pack_start(card_disp_summary, gtk_separator_new(GTK_ORIENTATION_VERTICAL), 0, 0, 2);

        let lbl_mode_tag = gtk_label_new(std::ptr::null());
        gtk_label_set_markup(lbl_mode_tag, c"<span font_weight='bold'>Multi-Display Mode:</span>".as_ptr());
        gtk_box_pack_start(card_disp_summary, lbl_mode_tag, 0, 0, 2);

        let combo_disp_mode = gtk_combo_box_text_new();
        gtk_combo_box_text_append_text(combo_disp_mode, c"Expanded Desktop (Extend)".as_ptr());
        gtk_combo_box_text_append_text(combo_disp_mode, c"Mirrored (Duplicate)".as_ptr());
        gtk_combo_box_set_active(combo_disp_mode, 0);
        connect_changed(combo_disp_mode, on_display_mode_changed);
        gtk_box_pack_start(card_disp_summary, combo_disp_mode, 0, 0, 2);

        gtk_box_pack_start(page_displays, gtk_separator_new(GTK_ORIENTATION_HORIZONTAL), 0, 0, 0);

        // Compact Screen Brightness Strip
        let card_brightness = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
        set_css_class(card_brightness, "bes-section", true);
        gtk_box_pack_start(page_displays, card_brightness, 0, 0, 0);

        let br_ctrl_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_box_pack_start(card_brightness, br_ctrl_row, 0, 0, 0);

        let lbl_br_title = gtk_label_new(std::ptr::null());
        gtk_label_set_markup(lbl_br_title, c"<span font_weight='bold'>Brightness:</span>".as_ptr());
        gtk_box_pack_start(br_ctrl_row, lbl_br_title, 0, 0, 0);

        let btn_br_dec = make_styled_btn("-10%", "secondary-btn", on_brightness_dec_clicked);
        gtk_box_pack_start(br_ctrl_row, btn_br_dec, 0, 0, 0);

        let scale_brightness =
            gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, 10.0, 100.0, 1.0);
        gtk_scale_set_draw_value(scale_brightness, 0);
        gtk_range_set_value(scale_brightness, 100.0);
        g_signal_connect_data(
            scale_brightness,
            c"value-changed".as_ptr(),
            Some(to_g_callback(on_brightness_slider_changed)),
            std::ptr::null_mut(),
            None,
            0,
        );
        gtk_box_pack_start(br_ctrl_row, scale_brightness, 1, 1, 0);

        let btn_br_inc = make_styled_btn("+10%", "secondary-btn", on_brightness_inc_clicked);
        gtk_box_pack_start(br_ctrl_row, btn_br_inc, 0, 0, 0);

        let lbl_brightness_pct = gtk_label_new(std::ptr::null());
        gtk_label_set_markup(lbl_brightness_pct, c"<span font_weight='bold'>100%</span>".as_ptr());
        gtk_widget_set_size_request(lbl_brightness_pct, 44, -1);
        gtk_box_pack_start(br_ctrl_row, lbl_brightness_pct, 0, 0, 2);

        let lbl_brightness_mode = gtk_label_new(c"Detecting backlight...".as_ptr());
        set_css_class(lbl_brightness_mode, "header-sub", true);
        gtk_box_pack_end(br_ctrl_row, lbl_brightness_mode, 0, 0, 2);

        gtk_box_pack_start(page_displays, gtk_separator_new(GTK_ORIENTATION_HORIZONTAL), 0, 0, 0);

        // Visual Monitor Arrangement Map Section
        let card_monitor_map = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        set_css_class(card_monitor_map, "bes-section", true);
        gtk_box_pack_start(page_displays, card_monitor_map, 0, 0, 0);

        let lbl_map_title = gtk_label_new(std::ptr::null());
        gtk_label_set_markup(
            lbl_map_title,
            c"<span font_weight='bold'>Connected Displays (Click a screen to configure):</span>".as_ptr(),
        );
        gtk_label_set_xalign(lbl_map_title, 0.0);
        gtk_box_pack_start(card_monitor_map, lbl_map_title, 0, 0, 0);

        let box_arrangement = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        gtk_box_pack_start(card_monitor_map, box_arrangement, 0, 0, 2);

        // Monitor Controls Card
        let card_disp_controls = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
        set_css_class(card_disp_controls, "card", true);
        set_css_class(card_disp_controls, "display-compact-card", true);
        gtk_box_pack_start(page_displays, card_disp_controls, 0, 0, 0);

        let head_disp_ctrl = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_box_pack_start(card_disp_controls, head_disp_ctrl, 0, 0, 0);

        let lbl_selected_disp_title = gtk_label_new(std::ptr::null());
        gtk_label_set_xalign(lbl_selected_disp_title, 0.0);
        gtk_label_set_ellipsize(lbl_selected_disp_title, PANGO_ELLIPSIZE_END);
        gtk_box_pack_start(head_disp_ctrl, lbl_selected_disp_title, 1, 1, 0);
        gtk_box_pack_start(head_disp_ctrl, gtk_label_new(c"Select Monitor:".as_ptr()), 0, 0, 2);

        let combo_select_display = gtk_combo_box_text_new();
        connect_changed(combo_select_display, on_select_display_changed);
        gtk_box_pack_start(head_disp_ctrl, combo_select_display, 0, 0, 2);

        let grid_ctrls = gtk_grid_new();
        gtk_grid_set_column_spacing(grid_ctrls, 14);
        gtk_grid_set_row_spacing(grid_ctrls, 8);
        gtk_box_pack_start(card_disp_controls, grid_ctrls, 0, 0, 2);

        // Row 0: Active Switch & Primary Button
        attach_grid_label(grid_ctrls, "<span font_weight='bold'>Active Display:</span>", 0, 0);
        let switch_disp_active = gtk_switch_new();
        gtk_widget_set_halign(switch_disp_active, GTK_ALIGN_START);
        gtk_widget_set_valign(switch_disp_active, GTK_ALIGN_CENTER);
        g_signal_connect_data(
            switch_disp_active,
            c"state-set".as_ptr(),
            Some(to_g_callback_switch(on_toggle_display_active)),
            std::ptr::null_mut(),
            None,
            0,
        );
        gtk_grid_attach(grid_ctrls, switch_disp_active, 1, 0, 1, 1);

        attach_grid_label(grid_ctrls, "<span font_weight='bold'>Primary Display:</span>", 2, 0);
        let box_prim_ctrl = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_grid_attach(grid_ctrls, box_prim_ctrl, 3, 0, 1, 1);
        let btn_disp_primary =
            make_styled_btn("★ Make Primary", "secondary-btn", on_click_make_primary);
        gtk_box_pack_start(box_prim_ctrl, btn_disp_primary, 0, 0, 0);
        let lbl_disp_primary_tag = gtk_label_new(std::ptr::null());
        gtk_box_pack_start(box_prim_ctrl, lbl_disp_primary_tag, 0, 0, 2);

        // Row 1: Resolution & Refresh Rate
        attach_grid_label(grid_ctrls, "<span font_weight='bold'>Resolution:</span>", 0, 1);
        let combo_disp_res = gtk_combo_box_text_new();
        gtk_widget_set_hexpand(combo_disp_res, 1);
        connect_changed(combo_disp_res, on_change_resolution);
        gtk_grid_attach(grid_ctrls, combo_disp_res, 1, 1, 1, 1);

        attach_grid_label(grid_ctrls, "<span font_weight='bold'>Refresh Rate:</span>", 2, 1);
        let combo_disp_rate = gtk_combo_box_text_new();
        gtk_widget_set_hexpand(combo_disp_rate, 1);
        connect_changed(combo_disp_rate, on_change_refresh_rate);
        gtk_grid_attach(grid_ctrls, combo_disp_rate, 3, 1, 1, 1);

        // Row 2: Rotation & UI Scale
        attach_grid_label(grid_ctrls, "<span font_weight='bold'>Rotation:</span>", 0, 2);
        let combo_disp_rot = gtk_combo_box_text_new();
        for rot in DisplayRotation::all() {
            gtk_combo_box_text_append_text(combo_disp_rot, cstr(rot.display_name()).as_ptr());
        }
        gtk_combo_box_set_active(combo_disp_rot, 0);
        gtk_widget_set_hexpand(combo_disp_rot, 1);
        connect_changed(combo_disp_rot, on_change_rotation);
        gtk_grid_attach(grid_ctrls, combo_disp_rot, 1, 2, 1, 1);

        attach_grid_label(grid_ctrls, "<span font_weight='bold'>UI Scale:</span>", 2, 2);
        let combo_disp_scale = gtk_combo_box_text_new();
        for &(_, desc) in STANDARD_SCALES {
            gtk_combo_box_text_append_text(combo_disp_scale, cstr(desc).as_ptr());
        }
        gtk_combo_box_set_active(combo_disp_scale, 0);
        gtk_widget_set_hexpand(combo_disp_scale, 1);
        connect_changed(combo_disp_scale, on_change_scale);
        gtk_grid_attach(grid_ctrls, combo_disp_scale, 3, 2, 1, 1);

        // Pinned Always-Visible Footer: 15s Safe Revert Banner + Apply Button + Status
        let box_revert_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        set_css_class(box_revert_bar, "display-revert-bar", true);
        let lbl_revert_prompt =
            gtk_label_new(c"Keep these display settings? Automatically reverting in 15s...".as_ptr());
        gtk_label_set_xalign(lbl_revert_prompt, 0.0);
        gtk_box_pack_start(box_revert_bar, lbl_revert_prompt, 1, 1, 2);
        gtk_box_pack_start(
            box_revert_bar,
            make_styled_btn("Keep Changes", "accent-btn", on_click_keep_changes),
            0,
            0,
            0,
        );
        gtk_box_pack_start(
            box_revert_bar,
            make_styled_btn("Revert Now", "secondary-btn", on_click_revert_changes),
            0,
            0,
            0,
        );
        gtk_box_pack_start(outer_vbox, box_revert_bar, 0, 0, 0);
        gtk_box_pack_start(outer_vbox, gtk_separator_new(GTK_ORIENTATION_HORIZONTAL), 0, 0, 0);

        let act_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        set_css_class(act_box, "display-footer", true);
        gtk_box_pack_start(outer_vbox, act_box, 0, 0, 0);
        gtk_box_pack_start(
            act_box,
            make_styled_btn("✓ Apply Display Settings", "accent-btn", on_click_apply_displays),
            0,
            0,
            0,
        );

        let lbl_disp_status =
            gtk_label_new(c"Ready. Select any display to configure and click Apply.".as_ptr());
        gtk_label_set_xalign(lbl_disp_status, 0.0);
        gtk_label_set_line_wrap(lbl_disp_status, 1);
        gtk_box_pack_start(act_box, lbl_disp_status, 1, 1, 2);

        DISPLAY_UI = Some(DisplayUiState {
            is_syncing: false,
            display_config,
            last_applied_config,
            selected_display_idx: 0,
            last_brightness_pct: 100,
            has_pending_changes: false,
            revert_countdown_secs: 0,
            poll_tick: 0,
            last_connected_names,
            current_res_options: Vec::new(),
            current_rate_options: Vec::new(),
            lbl_disp_summary,
            combo_disp_mode,
            scale_brightness,
            lbl_brightness_pct,
            lbl_brightness_mode,
            box_arrangement,
            combo_select_display,
            lbl_selected_disp_title,
            switch_disp_active,
            btn_disp_primary,
            lbl_disp_primary_tag,
            combo_disp_res,
            combo_disp_rate,
            combo_disp_rot,
            combo_disp_scale,
            lbl_disp_status,
            box_revert_bar,
            lbl_revert_prompt,
            event_monitor_boxes: Vec::new(),
            box_monitor_cards: Vec::new(),
            lbl_monitor_cards_info: Vec::new(),
        });

        rebuild_monitor_widgets();
        update_display_controls_from_state();
        sync_brightness_widgets();
        g_timeout_add(1000, Some(on_display_poll_timer), std::ptr::null_mut());

        gtk_widget_show_all(window);
        gtk_widget_hide(box_revert_bar);
        gtk_window_present(window);
        gtk_main();
    }

    Ok(())
}
