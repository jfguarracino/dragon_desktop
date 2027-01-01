//! Adaptive GTK3 Taskbar rollout menu and Dock Launchpad builders for `bes-start-menu`.

use std::ffi::c_void;
use std::ptr;

use dragon_ui::gtk_sys::*;
use dragon_ui::power_ui::{build_lock_squircle_widget, build_power_squircle_widget};
use dragon_ui::taskbar_config::TaskbarMode;
use dragon_ui::theme_model::{BesTheme, ComponentType};
use dragon_common::menu_catalog::MenuCategory;

use crate::content::rebuild_content_pane;
use crate::css::apply_launcher_theme;
use crate::navigation::{
    on_category_clicked, on_close_clicked, on_launcher_destroy, on_launcher_key_press,
    on_lock_clicked, on_power_clicked, on_search_activate, on_search_changed,
};
use crate::state::{load_category_icon, set_launcher_state, with_launcher, LauncherState};

unsafe fn create_lock_launcher_button(icon_sz: i32) -> *mut c_void {
    let btn = gtk_button_new();
    set_css_class(btn, "lock-launcher-btn", true);
    gtk_widget_set_tooltip_text(btn, c"Lock Screen (Super+L)".as_ptr());
    gtk_container_add(btn, build_lock_squircle_widget(icon_sz));
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(on_lock_clicked)),
        ptr::null_mut(),
        None,
        0,
    );
    btn
}

unsafe fn create_power_launcher_button(icon_sz: i32, label_text: &str) -> *mut c_void {
    let btn = gtk_button_new();
    set_css_class(btn, "power-launcher-btn", true);
    gtk_widget_set_tooltip_text(
        btn,
        c"Open Power Options (Cancel, Suspend, Hibernate, Restart, Shut Down)".as_ptr(),
    );
    let hbox = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    gtk_box_pack_start(hbox, build_power_squircle_widget(icon_sz), 0, 0, 0);
    let lbl = gtk_label_new(ptr::null());
    gtk_label_set_markup(lbl, cstr(&format!("<b>{}</b>", label_text)).as_ptr());
    gtk_label_set_xalign(lbl, 0.0);
    gtk_box_pack_start(hbox, lbl, 0, 0, 0);
    gtk_container_add(btn, hbox);
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(on_power_clicked)),
        ptr::null_mut(),
        None,
        0,
    );
    btn
}

/// Builds a horizontal action row with the Lock Screen icon positioned immediately left of Power.
unsafe fn create_system_action_row(
    icon_sz: i32,
    power_label: &str,
) -> (*mut c_void, *mut c_void, *mut c_void) {
    let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    let btn_lock = create_lock_launcher_button(icon_sz);
    let btn_power = create_power_launcher_button(icon_sz, power_label);
    gtk_box_pack_start(row, btn_lock, 0, 0, 0);
    gtk_box_pack_start(row, btn_power, 0, 0, 0);
    (row, btn_lock, btn_power)
}

unsafe fn build_close_button() -> *mut c_void {
    let btn_close = gtk_button_new_with_label(c"Close".as_ptr());
    set_css_class(btn_close, "close-action-btn", true);
    g_signal_connect_data(
        btn_close,
        c"clicked".as_ptr(),
        Some(to_g_callback(on_close_clicked)),
        ptr::null_mut(),
        None,
        0,
    );
    btn_close
}

unsafe fn build_search_entry() -> *mut c_void {
    let search = gtk_search_entry_new();
    gtk_entry_set_placeholder_text(search, c"Search apps & recent files...".as_ptr());
    g_signal_connect_data(
        search,
        c"changed".as_ptr(),
        Some(to_g_callback(on_search_changed)),
        ptr::null_mut(),
        None,
        0,
    );
    search
}

unsafe fn build_categories_sidebar(
    include_power_in_sidebar: bool,
    accent: &str,
) -> (*mut c_void, Vec<*mut c_void>, *mut c_void, *mut c_void) {
    let sidebar = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
    set_css_class(sidebar, "menu-sidebar", true);
    gtk_widget_set_size_request(sidebar, 206, -1);

    let cat_hdr = gtk_label_new(ptr::null());
    let mk = format!(
        "<span font_weight='bold' size='small' foreground='{}'>CATEGORIES</span>",
        accent
    );
    gtk_label_set_markup(cat_hdr, cstr(&mk).as_ptr());
    gtk_label_set_xalign(cat_hdr, 0.0);
    gtk_box_pack_start(sidebar, cat_hdr, 0, 0, 4);

    let side_scroll = gtk_scrolled_window_new(ptr::null_mut(), ptr::null_mut());
    gtk_scrolled_window_set_policy(side_scroll, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    let cat_list = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
    gtk_container_add(side_scroll, cat_list);
    gtk_box_pack_start(sidebar, side_scroll, 1, 1, 0);

    let mut cat_buttons = Vec::with_capacity(MenuCategory::ALL.len());
    for (idx, &cat) in MenuCategory::ALL.iter().enumerate() {
        let btn = gtk_button_new();
        set_css_class(btn, "sidebar-btn", true);
        set_css_class(btn, "cat-btn-active", idx == 0);
        let hbox = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        if let Some(ic) = load_category_icon(cat, 18) {
            gtk_box_pack_start(hbox, ic, 0, 0, 0);
        }
        let lbl = gtk_label_new(cstr(cat.label()).as_ptr());
        gtk_label_set_xalign(lbl, 0.0);
        gtk_box_pack_start(hbox, lbl, 1, 1, 0);
        gtk_container_add(btn, hbox);
        g_signal_connect_data(
            btn,
            c"clicked".as_ptr(),
            Some(to_g_callback(on_category_clicked)),
            idx as *mut c_void,
            None,
            0,
        );
        gtk_box_pack_start(cat_list, btn, 0, 0, 0);
        cat_buttons.push(btn);
    }

    let mut btn_lock = ptr::null_mut();
    let mut btn_power = ptr::null_mut();
    if include_power_in_sidebar {
        let (action_row, l_btn, p_btn) = create_system_action_row(28, "Power");
        btn_lock = l_btn;
        btn_power = p_btn;
        gtk_box_pack_end(sidebar, action_row, 0, 0, 4);
    }

    (sidebar, cat_buttons, btn_lock, btn_power)
}

unsafe fn build_right_results_pane() -> (*mut c_void, *mut c_void, *mut c_void, *mut c_void) {
    let right_pane = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    set_css_class(right_pane, "menu-apps-pane", true);

    let lbl_section = gtk_label_new(ptr::null());
    set_css_class(lbl_section, "section-banner", true);
    gtk_label_set_xalign(lbl_section, 0.0);
    gtk_box_pack_start(right_pane, lbl_section, 0, 0, 0);

    let scrolled = gtk_scrolled_window_new(ptr::null_mut(), ptr::null_mut());
    gtk_scrolled_window_set_policy(scrolled, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    gtk_box_pack_start(right_pane, scrolled, 1, 1, 0);

    let content_host = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    gtk_container_add(scrolled, content_host);

    (right_pane, lbl_section, content_host, scrolled)
}

unsafe fn build_taskbar_rollout_ui(window: *mut c_void, theme: &BesTheme) {
    let task_fg = theme
        .get_component_color(ComponentType::Taskbar)
        .contrasting_text_hex();

    gtk_window_set_title(window, c"BesOS Start Menu".as_ptr());
    gtk_window_set_default_size(window, 640, 585);
    gtk_window_set_decorated(window, 0);
    set_css_class(window, "launcher-window-frameless", true);

    let root = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    set_css_class(root, "launcher-card", true);
    gtk_container_add(window, root);

    let header = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
    set_css_class(header, "launcher-header", true);
    let (dragon_logo, besos_logo) = if theme.is_dark() {
        ("dragon-logo-dark.svg", "besos-logo-dark.svg")
    } else {
        ("dragon-logo-light.svg", "besos-logo-light.svg")
    };
    if let Some(img) = load_scaled_icon_widget(&[dragon_logo, besos_logo, "dragon-icon.svg", "besos-icon.svg"], 28) {
        gtk_box_pack_start(header, img, 0, 0, 0);
    }
    let lbl_title = gtk_label_new(ptr::null());
    let mk = format!(
        "<span font_weight='bold' size='large' foreground='{}'>BesOS Menu</span>",
        task_fg
    );
    gtk_label_set_markup(lbl_title, cstr(&mk).as_ptr());
    gtk_box_pack_start(header, lbl_title, 0, 0, 0);

    let search = build_search_entry();
    gtk_box_pack_end(header, search, 1, 1, 0);
    gtk_box_pack_start(root, header, 0, 0, 0);

    let body = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
    gtk_box_pack_start(root, body, 1, 1, 0);

    let (sidebar, cat_buttons, btn_lock, btn_power) =
        build_categories_sidebar(true, &theme.menu_accent);
    gtk_box_pack_start(body, sidebar, 0, 0, 0);

    let (right_pane, lbl_section, content_host, content_scrolled) = build_right_results_pane();
    gtk_box_pack_start(body, right_pane, 1, 1, 0);

    let lbl_status = gtk_label_new(c"".as_ptr());
    let footer = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    gtk_container_set_border_width(footer, 8);
    gtk_box_pack_start(footer, lbl_status, 1, 1, 0);
    gtk_box_pack_end(footer, build_close_button(), 0, 0, 0);
    gtk_box_pack_end(right_pane, footer, 0, 0, 0);

    let mut state = LauncherState::new(
        false,
        search,
        cat_buttons,
        btn_lock,
        btn_power,
        content_scrolled,
        lbl_section,
        content_host,
        lbl_status,
    );
    rebuild_content_pane(&mut state);
    set_launcher_state(state);
}

unsafe fn build_dock_launchpad_ui(window: *mut c_void, theme: &BesTheme) {
    let task_fg = theme
        .get_component_color(ComponentType::Taskbar)
        .contrasting_text_hex();

    gtk_window_set_title(window, c"BesOS Applications".as_ptr());
    gtk_window_set_default_size(window, 1020, 585);
    gtk_window_set_decorated(window, 1);

    let hb = gtk_header_bar_new();
    gtk_header_bar_set_show_close_button(hb, 1);
    set_css_class(hb, "launchpad-titlebar", true);

    let left_hdr = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    let (dragon_logo, besos_logo) = if theme.is_dark() {
        ("dragon-logo-dark.svg", "besos-logo-dark.svg")
    } else {
        ("dragon-logo-light.svg", "besos-logo-light.svg")
    };
    if let Some(img) = load_scaled_icon_widget(&[dragon_logo, besos_logo, "dragon-icon.svg", "besos-icon.svg"], 28) {
        gtk_box_pack_start(left_hdr, img, 0, 0, 0);
    }

    let title_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 1);
    let lbl_title = gtk_label_new(ptr::null());
    let mk = format!(
        "<span font_weight='bold' size='large' foreground='{}'>BesOS Applications</span>",
        task_fg
    );
    gtk_label_set_markup(lbl_title, cstr(&mk).as_ptr());
    gtk_label_set_xalign(lbl_title, 0.0);
    let lbl_sub =
        gtk_label_new(c"Browse categories from the side pane or search apps & recent files".as_ptr());
    set_css_class(lbl_sub, "dim-sub", true);
    gtk_label_set_xalign(lbl_sub, 0.0);
    gtk_box_pack_start(title_box, lbl_title, 0, 0, 0);
    gtk_box_pack_start(title_box, lbl_sub, 0, 0, 0);
    gtk_box_pack_start(left_hdr, title_box, 0, 0, 0);
    gtk_header_bar_pack_start(hb, left_hdr);

    let search = build_search_entry();
    gtk_widget_set_size_request(search, 230, -1);
    gtk_header_bar_pack_end(hb, search);
    gtk_window_set_titlebar(window, hb);

    let root = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    gtk_container_add(window, root);

    let body = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
    gtk_box_pack_start(root, body, 1, 1, 0);

    let (sidebar, cat_buttons, _, _) = build_categories_sidebar(false, &theme.menu_accent);
    gtk_box_pack_start(body, sidebar, 0, 0, 0);

    let (right_pane, lbl_section, content_host, content_scrolled) = build_right_results_pane();
    gtk_box_pack_start(body, right_pane, 1, 1, 0);

    let (action_row, btn_lock, btn_power) = create_system_action_row(34, "Power");
    let status_txt = format!("Theme: {} ({})", theme.name, theme.taskbar_color);
    let lbl_status = gtk_label_new(cstr(&status_txt).as_ptr());
    set_css_class(lbl_status, "dim-sub", true);
    gtk_label_set_xalign(lbl_status, 0.5);

    let footer = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    gtk_container_set_border_width(footer, 12);
    gtk_box_pack_start(footer, action_row, 0, 0, 0);
    gtk_box_pack_start(footer, lbl_status, 1, 1, 0);
    gtk_box_pack_end(footer, build_close_button(), 0, 0, 0);
    gtk_box_pack_end(root, footer, 0, 0, 0);

    let mut state = LauncherState::new(
        true,
        search,
        cat_buttons,
        btn_lock,
        btn_power,
        content_scrolled,
        lbl_section,
        content_host,
        lbl_status,
    );
    rebuild_content_pane(&mut state);
    set_launcher_state(state);
}

pub fn launch_launcher_window(mode: TaskbarMode, active_theme: &BesTheme) {
    unsafe {
        apply_launcher_theme(active_theme);

        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(window);
        gtk_window_set_position(window, GTK_WIN_POS_CENTER);
        gtk_container_set_border_width(window, 0);

        g_signal_connect_data(
            window,
            c"key-press-event".as_ptr(),
            Some(to_g_callback_draw(on_launcher_key_press)),
            ptr::null_mut(),
            None,
            0,
        );
        g_signal_connect_data(
            window,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_launcher_destroy)),
            ptr::null_mut(),
            None,
            0,
        );

        match mode {
            TaskbarMode::FloatingBar | TaskbarMode::Taskbar => {
                build_taskbar_rollout_ui(window, active_theme)
            }
            TaskbarMode::Dock => build_dock_launchpad_ui(window, active_theme),
        }

        let search_entry = with_launcher(|s| s.search_entry).unwrap_or(ptr::null_mut());
        if !search_entry.is_null() {
            g_signal_connect_data(
                search_entry,
                c"activate".as_ptr(),
                Some(to_g_callback(on_search_activate)),
                ptr::null_mut(),
                None,
                0,
            );
        }

        gtk_widget_show_all(window);
        if !search_entry.is_null() {
            gtk_widget_grab_focus(search_entry);
        }
        gtk_window_present(window);
        gtk_main();
    }
}
