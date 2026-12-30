//! GTK3 window construction and event-loop lifecycle for BesOS **Appearance**.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use dragon_ui::gtk_sys::*;
use dragon_ui::system_status::{load_active_background, normalize_wallpaper_path};
use dragon_common::icon_color::load_aronnax_icon_color;

use crate::config::load_active_theme;

use super::browser::{
    rebuild_file_browser_list, sync_theme_labels, update_background_preview, AppearanceUiState,
    APPEARANCE_UI,
};
use super::callbacks::{
    on_accent_color_clicked, on_active_border_state_set, on_apply_clicked, on_cancel_clicked,
    on_dark_mode_state_set, on_external_theme_changed, on_glass_mode_state_set, on_nav_home,
    on_nav_pictures, on_nav_up, on_nav_wallpapers, on_save_clicked, on_search_changed,
};
use super::css::apply_appearance_css;
use super::model::{
    initial_background_dir, list_directory_images, AppearanceActionState, BrowserItemKind,
};

unsafe fn add_toggle_switch_row(
    parent: *mut c_void,
    label: &str,
    active: bool,
    tooltip: &str,
    cb: unsafe extern "C" fn(*mut c_void, gboolean, *mut c_void) -> gboolean,
) -> *mut c_void {
    let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
    gtk_box_pack_start(parent, row, 0, 0, 1);

    let lbl = gtk_label_new(cstr(label).as_ptr());
    gtk_label_set_xalign(lbl, 0.0);
    set_css_class(lbl, "appearance-switch-label", true);
    gtk_box_pack_start(row, lbl, 1, 1, 0);

    let switch = gtk_switch_new();
    gtk_switch_set_active(switch, i32::from(active));
    gtk_widget_set_valign(switch, GTK_ALIGN_CENTER);
    gtk_widget_set_tooltip_text(switch, cstr(tooltip).as_ptr());
    g_signal_connect_data(
        switch,
        c"state-set".as_ptr(),
        Some(to_g_callback_switch(cb)),
        std::ptr::null_mut(),
        None,
        0,
    );
    gtk_box_pack_end(row, switch, 0, 0, 0);

    switch
}

unsafe fn add_nav_pill(
    bar: *mut c_void,
    label: &str,
    expand: bool,
    tooltip: Option<&str>,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
) {
    let btn = gtk_button_new_with_label(cstr(label).as_ptr());
    set_css_class(btn, "nav-pill-btn", true);
    if let Some(tip) = tooltip {
        gtk_widget_set_tooltip_text(btn, cstr(tip).as_ptr());
    }
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(cb)),
        std::ptr::null_mut(),
        None,
        0,
    );
    let exp = i32::from(expand);
    gtk_box_pack_start(bar, btn, exp, exp, 0);
}

unsafe fn add_footer_button(
    row: *mut c_void,
    label: &str,
    classes: &[&str],
    tooltip: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
) -> *mut c_void {
    let btn = gtk_button_new_with_label(cstr(label).as_ptr());
    for cls in classes {
        set_css_class(btn, cls, true);
    }
    gtk_widget_set_tooltip_text(btn, cstr(tooltip).as_ptr());
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(cb)),
        std::ptr::null_mut(),
        None,
        0,
    );
    gtk_box_pack_start(row, btn, 0, 0, 0);
    btn
}

/// Launches the streamlined GTK3 BesOS **Appearance** window.
pub fn run_appearance_gui() -> anyhow::Result<()> {
    if !is_gui_available() {
        println!("Graphical display not available. Running in command-line mode.\n");
        return crate::ui_window::run_cli_interactive();
    }

    apply_besos_theme();

    let active_theme = load_active_theme();
    let is_dark = active_theme.is_dark();
    let is_glass = active_theme.is_glass();
    let has_active_border = active_theme.active_window_border;
    let initial_accent = active_theme.accent_color();
    let initial_icon_color = load_aronnax_icon_color();
    let active_bg = load_active_background();
    let initial_dir = initial_background_dir(&active_bg.wallpaper);
    let initial_selected = {
        let wp_pb = PathBuf::from(&active_bg.wallpaper);
        if wp_pb.is_file() {
            Some(wp_pb)
        } else {
            let norm = PathBuf::from(normalize_wallpaper_path(&active_bg.wallpaper));
            if norm.is_file() {
                Some(norm)
            } else {
                list_directory_images(&initial_dir, "")
                    .into_iter()
                    .find(|it| it.kind == BrowserItemKind::Image)
                    .map(|it| it.path)
            }
        }
    };

    unsafe {
        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(window);
        gtk_window_set_title(window, c"Appearance".as_ptr());

        for path in [
            dragon_common::paths::resolve_icon_svg("icon-appearance"),
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../assets/icons/icon-appearance.svg"
            )
            .to_string(),
        ] {
            if Path::new(&path).exists() {
                gtk_window_set_icon_from_file(window, cstr(&path).as_ptr(), std::ptr::null_mut());
                break;
            }
        }

        gtk_window_set_default_size(window, 880, 622);
        gtk_window_set_position(window, GTK_WIN_POS_CENTER);
        g_signal_connect_data(
            window,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_window_destroy)),
            std::ptr::null_mut(),
            None,
            0,
        );

        let window_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
        gtk_container_add(window, window_box);

        let root_scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(root_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_box_pack_start(window_box, root_scroll, 1, 1, 0);

        let main_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        gtk_container_set_border_width(main_box, 12);
        gtk_container_add(root_scroll, main_box);

        // Top Card: Color Mode + Surface Style + Active Window Border (seamless below CSD titlebar)
        let theme_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
        set_css_class(theme_card, "card", true);
        set_css_class(theme_card, "appearance-theme-card", true);
        gtk_box_pack_start(main_box, theme_card, 0, 0, 0);

        let theme_head_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_box_pack_start(theme_card, theme_head_row, 0, 0, 0);
        let lbl_theme_head = gtk_label_new(std::ptr::null());
        gtk_label_set_markup(lbl_theme_head, c"<b>Theme</b>".as_ptr());
        gtk_label_set_xalign(lbl_theme_head, 0.0);
        gtk_box_pack_start(theme_head_row, lbl_theme_head, 1, 1, 0);

        let lbl_active_theme_badge = gtk_label_new(c"Solid Light".as_ptr());
        set_css_class(lbl_active_theme_badge, "appearance-badge-active", true);
        gtk_box_pack_end(theme_head_row, lbl_active_theme_badge, 0, 0, 0);

        let switch_dark_mode = add_toggle_switch_row(
            theme_card,
            "Dark Mode",
            is_dark,
            "Off: Solid Light / Glass Light · On: Solid Dark / Glass Dark (off by default)",
            on_dark_mode_state_set,
        );
        gtk_box_pack_start(
            theme_card,
            gtk_separator_new(GTK_ORIENTATION_HORIZONTAL),
            0,
            0,
            0,
        );
        let switch_glass_mode = add_toggle_switch_row(
            theme_card,
            "Glass Mode",
            is_glass,
            "Off: Solid surfaces · On: Translucent Frosted Glass surfaces (off by default)",
            on_glass_mode_state_set,
        );
        gtk_box_pack_start(
            theme_card,
            gtk_separator_new(GTK_ORIENTATION_HORIZONTAL),
            0,
            0,
            0,
        );
        let switch_active_border = add_toggle_switch_row(
            theme_card,
            "Active Window Border",
            has_active_border,
            "Highlight the focused window with a 2px accent border (off by default)",
            on_active_border_state_set,
        );
        gtk_box_pack_start(
            theme_card,
            gtk_separator_new(GTK_ORIENTATION_HORIZONTAL),
            0,
            0,
            0,
        );

        let accent_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        gtk_box_pack_start(theme_card, accent_row, 0, 0, 1);
        let lbl_accent = gtk_label_new(c"Accent Color".as_ptr());
        gtk_label_set_xalign(lbl_accent, 0.0);
        set_css_class(lbl_accent, "appearance-switch-label", true);
        gtk_box_pack_start(accent_row, lbl_accent, 1, 1, 0);

        let btn_accent_color = gtk_button_new();
        set_css_class(btn_accent_color, "appearance-color-btn", true);
        gtk_widget_set_valign(btn_accent_color, GTK_ALIGN_CENTER);
        gtk_widget_set_tooltip_text(
            btn_accent_color,
            c"Choose system accent color (uses lighter shades automatically in Dark Mode)".as_ptr(),
        );
        let accent_btn_inner = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 7);
        let img_accent_swatch = create_accent_swatch_image(initial_accent, is_dark, 18, false);
        let accent_btn_text = format!("Color · {}", initial_accent.short_label());
        let lbl_accent_btn = gtk_label_new(cstr(&accent_btn_text).as_ptr());
        gtk_box_pack_start(accent_btn_inner, img_accent_swatch, 0, 0, 0);
        gtk_box_pack_start(accent_btn_inner, lbl_accent_btn, 0, 0, 0);
        gtk_container_add(btn_accent_color, accent_btn_inner);
        g_signal_connect_data(
            btn_accent_color,
            c"clicked".as_ptr(),
            Some(to_g_callback(on_accent_color_clicked)),
            std::ptr::null_mut(),
            None,
            0,
        );
        gtk_box_pack_end(accent_row, btn_accent_color, 0, 0, 0);

        // Middle Split Pane: Image Browser (left) + Background Preview (right)
        let split_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        gtk_box_pack_start(main_box, split_box, 1, 1, 0);

        let left_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
        set_css_class(left_card, "bes-section", true);
        gtk_widget_set_size_request(left_card, 265, -1);
        gtk_box_pack_start(split_box, left_card, 0, 1, 0);

        let left_head = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        gtk_box_pack_start(left_card, left_head, 0, 0, 0);
        let lbl_browser_title = gtk_label_new(std::ptr::null());
        gtk_label_set_markup(lbl_browser_title, c"<b>Background Images</b>".as_ptr());
        gtk_label_set_xalign(lbl_browser_title, 0.0);
        gtk_box_pack_start(left_head, lbl_browser_title, 1, 1, 0);

        let lbl_item_count = gtk_label_new(c"".as_ptr());
        set_css_class(lbl_item_count, "appearance-path", true);
        gtk_box_pack_end(left_head, lbl_item_count, 0, 0, 0);

        let nav_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 4);
        gtk_box_pack_start(left_card, nav_bar, 0, 0, 0);
        add_nav_pill(nav_bar, "Wallpapers", true, None, on_nav_wallpapers);
        add_nav_pill(nav_bar, "Pictures", true, None, on_nav_pictures);
        add_nav_pill(nav_bar, "Home", true, None, on_nav_home);
        add_nav_pill(nav_bar, "↑ Up", false, Some("Go to parent folder"), on_nav_up);

        let lbl_current_dir = gtk_label_new(c"".as_ptr());
        gtk_label_set_xalign(lbl_current_dir, 0.0);
        gtk_label_set_ellipsize(lbl_current_dir, PANGO_ELLIPSIZE_START);
        gtk_label_set_max_width_chars(lbl_current_dir, 36);
        set_css_class(lbl_current_dir, "appearance-path", true);
        gtk_box_pack_start(left_card, lbl_current_dir, 0, 0, 0);

        let entry_search = gtk_search_entry_new();
        gtk_entry_set_placeholder_text(entry_search, c"Search image files...".as_ptr());
        g_signal_connect_data(
            entry_search,
            c"changed".as_ptr(),
            Some(to_g_callback(on_search_changed)),
            std::ptr::null_mut(),
            None,
            0,
        );
        gtk_box_pack_start(left_card, entry_search, 0, 0, 0);

        let scroll_files = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(scroll_files, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
        gtk_widget_set_vexpand(scroll_files, 1);
        gtk_box_pack_start(left_card, scroll_files, 1, 1, 0);
        let file_list_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 3);
        gtk_container_add(scroll_files, file_list_box);

        gtk_box_pack_start(split_box, gtk_separator_new(GTK_ORIENTATION_VERTICAL), 0, 0, 0);

        // Right Pane: Background Preview
        let right_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        set_css_class(right_card, "bes-section", true);
        gtk_box_pack_start(split_box, right_card, 1, 1, 0);

        let right_head = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_box_pack_start(right_card, right_head, 0, 0, 0);
        let lbl_prev_title = gtk_label_new(std::ptr::null());
        gtk_label_set_markup(lbl_prev_title, c"<b>Background Preview</b>".as_ptr());
        gtk_label_set_xalign(lbl_prev_title, 0.0);
        gtk_box_pack_start(right_head, lbl_prev_title, 1, 1, 0);

        let lbl_preview_badge = gtk_label_new(c"Preview".as_ptr());
        set_css_class(lbl_preview_badge, "appearance-badge", true);
        gtk_box_pack_end(right_head, lbl_preview_badge, 0, 0, 0);

        let preview_frame = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
        set_css_class(preview_frame, "appearance-preview-frame", true);
        gtk_widget_set_size_request(preview_frame, 210, 146);
        gtk_box_pack_start(right_card, preview_frame, 1, 1, 0);

        let img_preview = gtk_image_new();
        gtk_widget_set_halign(img_preview, GTK_ALIGN_CENTER);
        gtk_widget_set_valign(img_preview, GTK_ALIGN_CENTER);
        gtk_widget_set_hexpand(img_preview, 1);
        gtk_widget_set_vexpand(img_preview, 1);
        gtk_box_pack_start(preview_frame, img_preview, 1, 1, 0);

        let meta_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
        gtk_box_pack_start(right_card, meta_box, 0, 0, 0);
        let lbl_preview_name = gtk_label_new(c"".as_ptr());
        gtk_label_set_xalign(lbl_preview_name, 0.0);
        gtk_label_set_ellipsize(lbl_preview_name, PANGO_ELLIPSIZE_END);
        gtk_box_pack_start(meta_box, lbl_preview_name, 0, 0, 0);

        let lbl_preview_meta = gtk_label_new(c"".as_ptr());
        gtk_label_set_xalign(lbl_preview_meta, 0.0);
        gtk_label_set_ellipsize(lbl_preview_meta, PANGO_ELLIPSIZE_START);
        set_css_class(lbl_preview_meta, "appearance-path", true);
        gtk_box_pack_start(meta_box, lbl_preview_meta, 0, 0, 0);

        // Pinned Footer Action Bar (outside root_scroll so Cancel / Apply / Save are always visible)
        let footer_sep = gtk_separator_new(GTK_ORIENTATION_HORIZONTAL);
        gtk_box_pack_start(window_box, footer_sep, 0, 0, 0);
        let footer_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        set_css_class(footer_row, "appearance-footer-wrap", true);
        gtk_box_pack_end(window_box, footer_row, 0, 0, 0);

        let lbl_status = gtk_label_new(
            c"Toggle theme options live or select a background to preview, then click Save.".as_ptr(),
        );
        gtk_label_set_xalign(lbl_status, 0.0);
        gtk_label_set_ellipsize(lbl_status, PANGO_ELLIPSIZE_END);
        set_css_class(lbl_status, "appearance-path", true);
        gtk_box_pack_start(footer_row, lbl_status, 1, 1, 0);

        let btn_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_box_pack_end(footer_row, btn_row, 0, 0, 0);
        let btn_cancel = add_footer_button(
            btn_row,
            "Cancel",
            &["appearance-cancel-btn"],
            "Discard uncommitted changes (reverts live Apply) and close Appearance",
            on_cancel_clicked,
        );
        let btn_apply = add_footer_button(
            btn_row,
            "Apply",
            &["appearance-apply-btn"],
            "Apply selected theme and background live while keeping Appearance open",
            on_apply_clicked,
        );
        let btn_save = add_footer_button(
            btn_row,
            "Save",
            &["accent-btn", "appearance-save-btn"],
            "Apply and save your theme and desktop background, then close Appearance",
            on_save_clicked,
        );

        let css_provider = gtk_css_provider_new();
        let display = gdk_display_get_default();
        if !display.is_null() {
            let screen = gdk_display_get_default_screen(display);
            if !screen.is_null() {
                gtk_style_context_add_provider_for_screen(
                    screen,
                    css_provider,
                    GTK_STYLE_PROVIDER_PRIORITY_USER + 2,
                );
            }
        }
        apply_appearance_css(css_provider, is_dark, is_glass, initial_accent);

        let session = AppearanceActionState::new(
            active_theme,
            active_bg.wallpaper,
            active_bg.color,
            initial_selected,
        );
        APPEARANCE_UI = Some(AppearanceUiState {
            session,
            icon_color: initial_icon_color,
            is_syncing: false,
            current_dir: initial_dir,
            search_query: String::new(),
            items: Vec::new(),
            window,
            switch_dark_mode,
            switch_glass_mode,
            switch_active_border,
            img_accent_swatch,
            lbl_accent_btn,
            lbl_active_theme_badge,
            lbl_current_dir,
            lbl_item_count,
            entry_search,
            file_list_box,
            row_widgets: Vec::new(),
            img_preview,
            lbl_preview_badge,
            lbl_preview_name,
            lbl_preview_meta,
            btn_cancel,
            btn_apply,
            btn_save,
            lbl_status,
            css_provider,
        });

        register_live_theme_callback(on_external_theme_changed);

        if let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) {
            sync_theme_labels(s);
            let _ = update_background_preview(s);
        }
        rebuild_file_browser_list();

        gtk_widget_show_all(window);
        gtk_window_present(window);
        gtk_main();
        APPEARANCE_UI = None;
    }

    Ok(())
}
