//! Main GTK3 customization studio window construction for `bes-taskbar`.

use std::ffi::c_void;
use std::path::Path;

use dragon_ui::gtk_sys::*;
use dragon_ui::system_status::load_active_theme_with_fallback;
use dragon_ui::taskbar_config::TaskbarConfig;

use super::callbacks::{
    on_accept_clicked, on_apply_clicked, on_autohide_switched, on_cancel_clicked, on_mode_toggled,
    on_pos_toggled, on_size_toggled, on_taskbar_key_press, on_taskbar_live_theme_changed,
    on_taskbar_window_destroy,
};
use super::css::apply_taskbar_theme;
use super::state::{
    on_wm_tab_preview_changed, update_footer_preview_status, update_gui_from_state,
    TaskbarSession, TaskbarUiState, UI,
};

unsafe fn add_section_card(parent: *mut c_void, title_markup: &str) -> *mut c_void {
    let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
    set_css_class(card, "section-card", true);
    gtk_box_pack_start(parent, card, 0, 0, 0);

    let lbl = gtk_label_new(std::ptr::null());
    gtk_label_set_markup(lbl, cstr(title_markup).as_ptr());
    gtk_label_set_xalign(lbl, 0.0);
    gtk_box_pack_start(card, lbl, 0, 0, 0);
    card
}

unsafe fn add_radio_choice(
    row: *mut c_void,
    group_leader: *mut c_void,
    label: &str,
    css_class: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
    tag: usize,
) -> *mut c_void {
    let radio = if group_leader.is_null() {
        gtk_radio_button_new_with_label(std::ptr::null_mut(), cstr(label).as_ptr())
    } else {
        gtk_radio_button_new_with_label_from_widget(group_leader, cstr(label).as_ptr())
    };
    set_css_class(radio, css_class, true);
    gtk_box_pack_start(row, radio, 1, 1, 0);
    g_signal_connect_data(
        radio,
        c"toggled".as_ptr(),
        Some(to_g_callback(cb)),
        tag as *mut c_void,
        None,
        0,
    );
    radio
}

unsafe fn add_footer_button(
    bar: *mut c_void,
    label: &str,
    css_class: &str,
    tooltip: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
) -> *mut c_void {
    let btn = gtk_button_new_with_label(cstr(label).as_ptr());
    set_css_class(btn, css_class, true);
    gtk_widget_set_tooltip_text(btn, cstr(tooltip).as_ptr());
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(cb)),
        std::ptr::null_mut(),
        None,
        0,
    );
    gtk_box_pack_start(bar, btn, 0, 0, 0);
    btn
}

/// Constructs and executes the graphical taskbar customization window with real-time
/// desktop preview and three lower action buttons (`Cancel`, `Apply`, `Accept`).
pub fn launch_gui(initial_config: TaskbarConfig) {
    if !is_gui_available() {
        eprintln!("[!] Graphical display server not available. Use CLI flags (run with --help).");
        return;
    }

    unsafe {
        let active_theme = load_active_theme_with_fallback(false);
        apply_taskbar_theme(&active_theme);

        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(window);
        gtk_window_set_title(window, c"Taskbar & Dock Settings".as_ptr());
        gtk_window_set_default_size(window, 780, 620);
        gtk_window_set_position(window, GTK_WIN_POS_CENTER);
        gtk_container_set_border_width(window, 0);

        for icon_path in [
            dragon_common::paths::resolve_icon_file("icon-taskbar.svg"),
            "/usr/share/icons/hicolor/scalable/apps/icon-taskbar.svg".to_string(),
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../assets/icons/icon-taskbar.svg"
            )
            .to_string(),
        ] {
            if Path::new(&icon_path).exists() {
                gtk_window_set_icon_from_file(window, cstr(&icon_path).as_ptr(), std::ptr::null_mut());
                break;
            }
        }

        let main_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
        gtk_container_add(window, main_box);

        // Header Bar
        let header_bar = gtk_box_new(GTK_ORIENTATION_VERTICAL, 3);
        set_css_class(header_bar, "header-bar", true);
        gtk_box_pack_start(main_box, header_bar, 0, 0, 0);

        let lbl_title = gtk_label_new(std::ptr::null());
        gtk_label_set_markup(
            lbl_title,
            c"<span font_weight='bold' size='x-large'>Taskbar &amp; Dock Appearance</span>".as_ptr(),
        );
        gtk_label_set_xalign(lbl_title, 0.0);
        gtk_box_pack_start(header_bar, lbl_title, 0, 0, 0);

        let lbl_sub = gtk_label_new(
            c"Changes preview live on your desktop immediately — use Cancel, Apply, or Accept below."
                .as_ptr(),
        );
        set_css_class(lbl_sub, "header-sub", true);
        gtk_label_set_xalign(lbl_sub, 0.0);
        gtk_box_pack_start(header_bar, lbl_sub, 0, 0, 0);

        // Tabbed Studio Notebook
        let notebook = gtk_notebook_new();
        gtk_box_pack_start(main_box, notebook, 1, 1, 0);

        let scrolled = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(scrolled, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_notebook_append_page(notebook, scrolled, gtk_label_new(c"Taskbar & Dock".as_ptr()));

        let wm_scrolled = crate::wm_tab::build_wm_tab(Some(on_wm_tab_preview_changed));
        gtk_notebook_append_page(
            notebook,
            wm_scrolled,
            gtk_label_new(c"Window Anchoring & Tiling".as_ptr()),
        );

        let content_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
        gtk_container_set_border_width(content_box, 12);
        gtk_container_add(scrolled, content_box);

        // Section 1: Appearance Style (Floating Bar, Taskbar, Dock)
        let card_style = add_section_card(
            content_box,
            "<span font_weight='bold'>1. Panel Layout &amp; Launcher Behavior</span>",
        );
        let box_mode = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_box_pack_start(card_style, box_mode, 0, 0, 2);
        let radio_floating = add_radio_choice(
            box_mode,
            std::ptr::null_mut(),
            "Floating Bar (Auto-Dock)",
            "mode-choice-btn",
            on_mode_toggled,
            0,
        );
        let radio_taskbar = add_radio_choice(
            box_mode,
            radio_floating,
            "Taskbar (Edge-to-Edge)",
            "mode-choice-btn",
            on_mode_toggled,
            1,
        );
        let radio_dock = add_radio_choice(
            box_mode,
            radio_floating,
            "Dock (Centered Island)",
            "mode-choice-btn",
            on_mode_toggled,
            2,
        );
        let lbl_style_desc = gtk_label_new(std::ptr::null());
        gtk_label_set_markup(
            lbl_style_desc,
            c"<span font_size='8500'>• <b>Floating Bar</b>: Rounded floating bar with workspace pills that auto-docks edge-to-edge on maximize.\n• <b>Taskbar</b>: Classic edge-to-edge bar with rollout Start Menu &amp; system tray.\n• <b>Dock</b>: Centered floating rounded dock with Launchpad window &amp; top-right status panel.</span>".as_ptr(),
        );
        set_css_class(lbl_style_desc, "header-sub", true);
        gtk_label_set_xalign(lbl_style_desc, 0.0);
        gtk_box_pack_start(card_style, lbl_style_desc, 0, 0, 2);

        // Section 2: Size Preset (Small / Medium / Large)
        let card_size = add_section_card(
            content_box,
            "<span font_weight='bold'>2. Panel / Dock &amp; Icon Size</span>",
        );
        let box_size = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_box_pack_start(card_size, box_size, 0, 0, 2);
        let radio_size_small = add_radio_choice(
            box_size,
            std::ptr::null_mut(),
            "Small (1.0x)",
            "pos-choice-btn",
            on_size_toggled,
            0,
        );
        let radio_size_medium = add_radio_choice(
            box_size,
            radio_size_small,
            "Medium (1.5x)",
            "pos-choice-btn",
            on_size_toggled,
            1,
        );
        let radio_size_large = add_radio_choice(
            box_size,
            radio_size_small,
            "Large (2.0x)",
            "pos-choice-btn",
            on_size_toggled,
            2,
        );

        // Section 3: Screen Border Position
        let card_pos = add_section_card(
            content_box,
            "<span font_weight='bold'>3. Screen Border Placement</span>",
        );
        let box_pos = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_box_pack_start(card_pos, box_pos, 0, 0, 2);
        let radio_pos_bottom = add_radio_choice(
            box_pos,
            std::ptr::null_mut(),
            "⬇ Bottom",
            "pos-choice-btn",
            on_pos_toggled,
            0,
        );
        let radio_pos_top =
            add_radio_choice(box_pos, radio_pos_bottom, "⬆ Top", "pos-choice-btn", on_pos_toggled, 1);
        let radio_pos_left = add_radio_choice(
            box_pos,
            radio_pos_bottom,
            "⬅ Left",
            "pos-choice-btn",
            on_pos_toggled,
            2,
        );
        let radio_pos_right = add_radio_choice(
            box_pos,
            radio_pos_bottom,
            "➡ Right",
            "pos-choice-btn",
            on_pos_toggled,
            3,
        );

        // Section 4: Visibility & Auto-hide
        let card_ah = add_section_card(
            content_box,
            "<span font_weight='bold'>4. Visibility &amp; Auto-hide</span>",
        );
        let row_switch = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        gtk_box_pack_start(card_ah, row_switch, 0, 0, 0);
        let switch_autohide = gtk_switch_new();
        gtk_box_pack_start(row_switch, switch_autohide, 0, 0, 0);
        g_signal_connect_data(
            switch_autohide,
            c"notify::active".as_ptr(),
            Some(to_g_callback_3(on_autohide_switched)),
            std::ptr::null_mut(),
            None,
            0,
        );
        let lbl_autohide_status = gtk_label_new(std::ptr::null());
        gtk_label_set_xalign(lbl_autohide_status, 0.0);
        gtk_box_pack_start(row_switch, lbl_autohide_status, 1, 1, 0);

        // Section 5: Theme-Synced Visual Monitor Preview
        let card_preview = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        set_css_class(card_preview, "preview-monitor-card", true);
        gtk_box_pack_start(content_box, card_preview, 1, 1, 0);

        let screen_surface = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
        set_css_class(screen_surface, "preview-screen-surface", true);
        gtk_box_pack_start(card_preview, screen_surface, 1, 1, 0);

        let slot_top = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
        gtk_box_pack_start(screen_surface, slot_top, 0, 0, 0);

        let middle_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
        gtk_box_pack_start(screen_surface, middle_row, 1, 1, 0);
        let slot_left = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
        gtk_box_pack_start(middle_row, slot_left, 0, 0, 0);
        let center_wallpaper = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
        gtk_box_pack_start(middle_row, center_wallpaper, 1, 1, 0);

        let top_right_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
        gtk_box_pack_start(center_wallpaper, top_right_row, 0, 0, 0);
        let preview_top_right_pill = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        set_css_class(preview_top_right_pill, "preview-status-pill", true);
        let preview_top_right_label = gtk_label_new(std::ptr::null());
        gtk_box_pack_start(preview_top_right_pill, preview_top_right_label, 0, 0, 0);
        gtk_box_pack_end(top_right_row, preview_top_right_pill, 0, 0, 0);

        let slot_right = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
        gtk_box_pack_start(middle_row, slot_right, 0, 0, 0);
        let slot_bottom = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
        gtk_box_pack_start(screen_surface, slot_bottom, 0, 0, 0);

        let preview_widget = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
        let preview_widget_label = gtk_label_new(std::ptr::null());
        gtk_box_pack_start(preview_widget, preview_widget_label, 1, 1, 0);

        let lbl_preview_badge = gtk_label_new(std::ptr::null());
        gtk_label_set_xalign(lbl_preview_badge, 0.5);
        gtk_box_pack_start(card_preview, lbl_preview_badge, 0, 0, 2);

        // Persistent Lower Footer Bar: Cancel, Apply, Accept
        let footer_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        set_css_class(footer_bar, "bes-footer-bar", true);
        gtk_box_pack_end(main_box, footer_bar, 0, 0, 0);

        let lbl_status = gtk_label_new(std::ptr::null());
        gtk_label_set_xalign(lbl_status, 0.0);
        gtk_label_set_line_wrap(lbl_status, 1);
        gtk_box_pack_start(footer_bar, lbl_status, 1, 1, 0);

        add_footer_button(
            footer_bar,
            "Cancel",
            "secondary-action-btn",
            "Close without applying unaccepted changes",
            on_cancel_clicked,
        );
        add_footer_button(
            footer_bar,
            "Apply",
            "apply-action-btn",
            "Save and apply changes while keeping this window open",
            on_apply_clicked,
        );
        add_footer_button(
            footer_bar,
            "Accept",
            "primary-action-btn",
            "Save and apply changes, then close this window",
            on_accept_clicked,
        );

        UI = Some(TaskbarUiState {
            session: TaskbarSession::new(initial_config),
            theme: active_theme,
            is_syncing: false,
            closing_handled: false,
            window,
            radio_floating,
            radio_taskbar,
            radio_dock,
            radio_size_small,
            radio_size_medium,
            radio_size_large,
            radio_pos_bottom,
            radio_pos_top,
            radio_pos_left,
            radio_pos_right,
            switch_autohide,
            lbl_autohide_status,
            lbl_preview_badge,
            lbl_status,
            slot_top,
            slot_bottom,
            slot_left,
            slot_right,
            preview_top_right_pill,
            preview_top_right_label,
            preview_widget,
            preview_widget_label,
        });

        g_signal_connect_data(
            window,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_taskbar_window_destroy)),
            std::ptr::null_mut(),
            None,
            0,
        );
        g_signal_connect_data(
            window,
            c"key-press-event".as_ptr(),
            Some(to_g_callback_draw(on_taskbar_key_press)),
            std::ptr::null_mut(),
            None,
            0,
        );

        register_live_theme_callback(on_taskbar_live_theme_changed);

        gtk_widget_show_all(window);
        update_gui_from_state();
        update_footer_preview_status();
        gtk_window_present(window);
        gtk_main();
    }
}
