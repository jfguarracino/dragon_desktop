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
    on_active_border_clicked, on_apply_clicked, on_cancel_clicked, on_color_mode_clicked,
    on_external_theme_changed, on_nav_home, on_nav_pictures, on_nav_up, on_nav_wallpapers,
    on_save_clicked, on_search_changed, on_surface_style_clicked,
};
use super::css::apply_appearance_css;
use super::model::{
    initial_background_dir, list_directory_images, AppearanceActionState, BrowserItemKind,
};

unsafe fn add_segmented_pill_row(
    parent: *mut c_void,
    label: &str,
    off_text: &str,
    on_text: &str,
    tooltip: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
) -> (*mut c_void, *mut c_void) {
    let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
    gtk_box_pack_start(parent, row, 0, 0, 0);

    let lbl_hint = gtk_label_new(cstr(label).as_ptr());
    gtk_label_set_xalign(lbl_hint, 0.0);
    set_css_class(lbl_hint, "header-sub", true);
    gtk_box_pack_start(row, lbl_hint, 1, 1, 0);

    let track = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 3);
    set_css_class(track, "dragon-seg-track", true);
    gtk_widget_set_valign(track, GTK_ALIGN_CENTER);
    gtk_widget_set_tooltip_text(track, cstr(tooltip).as_ptr());
    gtk_box_pack_end(row, track, 0, 0, 0);

    let btn_off = gtk_button_new_with_label(cstr(off_text).as_ptr());
    set_css_class(btn_off, "dragon-seg-btn", true);
    g_signal_connect_data(
        btn_off,
        c"clicked".as_ptr(),
        Some(to_g_callback(cb)),
        std::ptr::null_mut(),
        None,
        0,
    );
    gtk_box_pack_start(track, btn_off, 1, 1, 0);

    let btn_on = gtk_button_new_with_label(cstr(on_text).as_ptr());
    set_css_class(btn_on, "dragon-seg-btn", true);
    g_signal_connect_data(
        btn_on,
        c"clicked".as_ptr(),
        Some(to_g_callback(cb)),
        std::ptr::dangling_mut::<c_void>(),
        None,
        0,
    );
    gtk_box_pack_start(track, btn_on, 1, 1, 0);

    (btn_off, btn_on)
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
            dragon_common::paths::resolve_icon_file("icon-appearance.svg"),
            dragon_common::paths::resolve_icon_png("icon-appearance"),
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

        gtk_window_set_default_size(window, 840, 628);
        gtk_window_set_position(window, GTK_WIN_POS_CENTER);
        g_signal_connect_data(
            window,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_window_destroy)),
            std::ptr::null_mut(),
            None,
            0,
        );

        let root_scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(root_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_container_add(window, root_scroll);

        let main_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        gtk_container_set_border_width(main_box, 12);
        gtk_container_add(root_scroll, main_box);

        // Header
        let header_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        gtk_box_pack_start(main_box, header_box, 0, 0, 0);
        if let Some(icon_w) =
            load_scaled_icon_widget(&["icon-appearance.svg", "icon-appearance.png"], 34)
        {
            gtk_box_pack_start(header_box, icon_w, 0, 0, 0);
        }
        let title_col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 1);
        gtk_box_pack_start(header_box, title_col, 1, 1, 0);

        let lbl_title = gtk_label_new(c"Appearance".as_ptr());
        gtk_label_set_xalign(lbl_title, 0.0);
        set_css_class(lbl_title, "header-title", true);
        gtk_box_pack_start(title_col, lbl_title, 0, 0, 0);

        let lbl_sub = gtk_label_new(
            c"Choose Solid or Glass style, Light or Dark mode, and your desktop background."
                .as_ptr(),
        );
        gtk_label_set_xalign(lbl_sub, 0.0);
        set_css_class(lbl_sub, "header-sub", true);
        gtk_box_pack_start(title_col, lbl_sub, 0, 0, 0);

        // Top Card: Color Mode + Surface Style
        let theme_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
        set_css_class(theme_card, "card", true);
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

        let (btn_light, btn_dark) = add_segmented_pill_row(
            theme_card,
            "Color Mode",
            "Light",
            "Dark",
            "Choose Alabaster Mist Light or Deep Slate-Ink Dark palette",
            on_color_mode_clicked,
        );
        gtk_box_pack_start(
            theme_card,
            gtk_separator_new(GTK_ORIENTATION_HORIZONTAL),
            0,
            0,
            0,
        );
        let (btn_solid, btn_glass) = add_segmented_pill_row(
            theme_card,
            "Surface Style",
            "Solid",
            "Frosted Glass",
            "Switch between crisp Solid surfaces and translucent Frosted Glass",
            on_surface_style_clicked,
        );
        gtk_box_pack_start(
            theme_card,
            gtk_separator_new(GTK_ORIENTATION_HORIZONTAL),
            0,
            0,
            0,
        );
        let (btn_border_off, btn_border_on) = add_segmented_pill_row(
            theme_card,
            "Active Window Border",
            "Off",
            "On",
            "Highlight the focused window with a 2px teal accent border (off by default)",
            on_active_border_clicked,
        );

        // Middle Split Pane: Image Browser (left) + Background Preview (right)
        let split_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        gtk_box_pack_start(main_box, split_box, 1, 1, 0);

        let left_card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
        set_css_class(left_card, "bes-section", true);
        gtk_widget_set_size_request(left_card, 210, -1);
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
        gtk_widget_set_size_request(preview_frame, 210, 180);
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

        // Footer Action Bar: Status + [ Cancel ] [ Apply ] [ Save ]
        gtk_box_pack_start(main_box, gtk_separator_new(GTK_ORIENTATION_HORIZONTAL), 0, 0, 0);
        let footer_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        gtk_box_pack_end(main_box, footer_row, 0, 0, 0);

        let lbl_status = gtk_label_new(
            c"Select a background or theme to preview, then click Apply or Save.".as_ptr(),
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
        apply_appearance_css(css_provider, is_dark, is_glass);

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
            btn_light,
            btn_dark,
            btn_solid,
            btn_glass,
            btn_border_off,
            btn_border_on,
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
