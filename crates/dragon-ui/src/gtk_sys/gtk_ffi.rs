//! Direct C-ABI bindings for `libgtk-3.so.0`.

use std::ffi::{c_char, c_void};

use super::types::{gboolean, GList, GtkTextIter};

#[link(name = ":libgtk-3.so.0")]
extern "C" {
    // Lifecycle and main loop

    /// Initializes GTK without exiting on failure (`1` on success, `0` if unavailable).
    pub fn gtk_init_check(argc: *mut i32, argv: *mut *mut *mut u8) -> gboolean;
    pub fn gtk_main();
    pub fn gtk_main_quit();

    // Windows, header bars, and containers
    pub fn gtk_window_new(window_type: i32) -> *mut c_void;
    pub fn gtk_window_set_title(window: *mut c_void, title: *const c_char);
    pub fn gtk_window_set_icon_from_file(
        window: *mut c_void,
        filename: *const c_char,
        err: *mut *mut c_void,
    ) -> gboolean;
    pub fn gtk_window_set_default_size(window: *mut c_void, width: i32, height: i32);
    pub fn gtk_window_set_position(window: *mut c_void, position: i32);
    pub fn gtk_window_set_resizable(window: *mut c_void, resizable: gboolean);
    pub fn gtk_window_set_decorated(window: *mut c_void, setting: gboolean);
    pub fn gtk_window_set_skip_taskbar_hint(window: *mut c_void, setting: gboolean);
    pub fn gtk_window_fullscreen(window: *mut c_void);
    pub fn gtk_window_set_keep_above(window: *mut c_void, setting: gboolean);
    pub fn gtk_window_close(window: *mut c_void);
    pub fn gtk_window_present(window: *mut c_void);
    pub fn gtk_window_set_titlebar(window: *mut c_void, titlebar: *mut c_void);
    pub fn gtk_window_set_transient_for(window: *mut c_void, parent: *mut c_void);
    pub fn gtk_window_set_modal(window: *mut c_void, modal: gboolean);

    /// Returns a newly allocated `GList` of all top-level windows (free with `g_list_free`).
    pub fn gtk_window_list_toplevels() -> *mut GList;

    pub fn gtk_header_bar_new() -> *mut c_void;
    pub fn gtk_header_bar_set_title(header_bar: *mut c_void, title: *const c_char);
    pub fn gtk_header_bar_set_subtitle(header_bar: *mut c_void, subtitle: *const c_char);
    pub fn gtk_header_bar_set_show_close_button(header_bar: *mut c_void, setting: gboolean);
    pub fn gtk_header_bar_pack_start(header_bar: *mut c_void, child: *mut c_void);
    pub fn gtk_header_bar_pack_end(header_bar: *mut c_void, child: *mut c_void);

    pub fn gtk_container_set_border_width(container: *mut c_void, border_width: u32);
    pub fn gtk_container_add(container: *mut c_void, widget: *mut c_void);
    pub fn gtk_container_remove(container: *mut c_void, widget: *mut c_void);
    pub fn gtk_widget_get_parent(widget: *mut c_void) -> *mut c_void;

    // Layout boxes and grids
    pub fn gtk_box_new(orientation: i32, spacing: i32) -> *mut c_void;
    pub fn gtk_box_pack_start(
        box_widget: *mut c_void,
        child: *mut c_void,
        expand: gboolean,
        fill: gboolean,
        padding: u32,
    );
    pub fn gtk_box_pack_end(
        box_widget: *mut c_void,
        child: *mut c_void,
        expand: gboolean,
        fill: gboolean,
        padding: u32,
    );
    pub fn gtk_grid_new() -> *mut c_void;
    pub fn gtk_grid_attach(
        grid: *mut c_void,
        child: *mut c_void,
        left: i32,
        top: i32,
        width: i32,
        height: i32,
    );
    pub fn gtk_grid_set_column_spacing(grid: *mut c_void, spacing: u32);
    pub fn gtk_grid_set_row_spacing(grid: *mut c_void, spacing: u32);
    pub fn gtk_grid_set_column_homogeneous(grid: *mut c_void, homogeneous: gboolean);

    // Labels and images
    pub fn gtk_label_new(text: *const c_char) -> *mut c_void;
    pub fn gtk_label_set_text(label: *mut c_void, text: *const c_char);
    pub fn gtk_label_set_markup(label: *mut c_void, markup: *const c_char);
    pub fn gtk_label_set_xalign(label: *mut c_void, xalign: f32);
    /// Sets Pango ellipsize mode (`1 = START`, `2 = MIDDLE`, `3 = END`).
    pub fn gtk_label_set_ellipsize(label: *mut c_void, mode: i32);
    pub fn gtk_label_set_max_width_chars(label: *mut c_void, n_chars: i32);
    pub fn gtk_label_set_line_wrap(label: *mut c_void, wrap: gboolean);
    pub fn gtk_label_set_justify(label: *mut c_void, jtype: i32);

    pub fn gtk_image_new() -> *mut c_void;
    pub fn gtk_image_new_from_pixbuf(pixbuf: *mut c_void) -> *mut c_void;
    pub fn gtk_image_set_from_pixbuf(image: *mut c_void, pixbuf: *mut c_void);
    pub fn gtk_image_clear(image: *mut c_void);

    // Buttons, switches, and popup menus
    pub fn gtk_button_new() -> *mut c_void;
    pub fn gtk_button_new_with_label(label: *const c_char) -> *mut c_void;
    pub fn gtk_button_set_label(button: *mut c_void, label: *const c_char);
    /// Configures button relief style (`2 = GTK_RELIEF_NONE`).
    pub fn gtk_button_set_relief(button: *mut c_void, relief: i32);
    pub fn gtk_radio_button_new_with_label(group: *mut c_void, label: *const c_char) -> *mut c_void;
    pub fn gtk_radio_button_new_with_label_from_widget(
        radio_group_member: *mut c_void,
        label: *const c_char,
    ) -> *mut c_void;
    pub fn gtk_check_button_new_with_label(label: *const c_char) -> *mut c_void;
    pub fn gtk_toggle_button_new_with_label(label: *const c_char) -> *mut c_void;
    pub fn gtk_toggle_button_get_active(toggle: *mut c_void) -> gboolean;
    pub fn gtk_toggle_button_set_active(toggle: *mut c_void, is_active: gboolean);
    pub fn gtk_switch_new() -> *mut c_void;
    pub fn gtk_switch_get_active(switch_widget: *mut c_void) -> gboolean;
    pub fn gtk_switch_set_active(switch_widget: *mut c_void, is_active: gboolean);

    pub fn gtk_menu_new() -> *mut c_void;
    pub fn gtk_menu_item_new_with_label(label: *const c_char) -> *mut c_void;
    pub fn gtk_separator_menu_item_new() -> *mut c_void;
    pub fn gtk_menu_shell_append(menu_shell: *mut c_void, child: *mut c_void);
    pub fn gtk_menu_item_set_submenu(menu_item: *mut c_void, submenu: *mut c_void);
    pub fn gtk_menu_popup_at_pointer(menu: *mut c_void, trigger_event: *const c_void);

    // Sliders, spin buttons, combo boxes, entries, and progress bars
    pub fn gtk_scale_new_with_range(
        orientation: i32,
        min: f64,
        max: f64,
        step: f64,
    ) -> *mut c_void;
    pub fn gtk_range_get_value(range: *mut c_void) -> f64;
    pub fn gtk_range_set_range(range: *mut c_void, min: f64, max: f64);
    pub fn gtk_range_set_value(range: *mut c_void, value: f64);
    pub fn gtk_scale_set_draw_value(scale: *mut c_void, draw_value: gboolean);
    pub fn gtk_spin_button_new_with_range(min: f64, max: f64, step: f64) -> *mut c_void;
    pub fn gtk_spin_button_get_value_as_int(spin: *mut c_void) -> i32;
    pub fn gtk_spin_button_set_value(spin: *mut c_void, value: f64);

    pub fn gtk_combo_box_text_new() -> *mut c_void;
    pub fn gtk_combo_box_text_append_text(combo: *mut c_void, text: *const c_char);
    pub fn gtk_combo_box_text_remove_all(combo: *mut c_void);
    pub fn gtk_combo_box_get_active(combo: *mut c_void) -> i32;
    pub fn gtk_combo_box_set_active(combo: *mut c_void, index: i32);
    /// Returns the active item text (must be freed with `g_free`).
    pub fn gtk_combo_box_text_get_active_text(combo: *mut c_void) -> *mut c_char;

    pub fn gtk_entry_new() -> *mut c_void;
    pub fn gtk_search_entry_new() -> *mut c_void;
    pub fn gtk_entry_set_width_chars(entry: *mut c_void, n_chars: i32);
    pub fn gtk_entry_set_text(entry: *mut c_void, text: *const c_char);
    /// Returns a borrowed pointer to the entry's internal UTF-8 buffer.
    pub fn gtk_entry_get_text(entry: *mut c_void) -> *const c_char;
    pub fn gtk_entry_set_visibility(entry: *mut c_void, visible: gboolean);
    pub fn gtk_entry_set_placeholder_text(entry: *mut c_void, text: *const c_char);

    pub fn gtk_progress_bar_new() -> *mut c_void;
    pub fn gtk_progress_bar_set_fraction(pbar: *mut c_void, fraction: f64);
    pub fn gtk_progress_bar_set_text(pbar: *mut c_void, text: *const c_char);
    pub fn gtk_progress_bar_set_show_text(pbar: *mut c_void, show_text: gboolean);
    pub fn gtk_progress_bar_pulse(pbar: *mut c_void);
    pub fn gtk_progress_bar_set_pulse_step(pbar: *mut c_void, fraction: f64);

    // Separators, frames, notebooks, scrolled views, and adjustments
    pub fn gtk_separator_new(orientation: i32) -> *mut c_void;
    pub fn gtk_frame_new(label: *const c_char) -> *mut c_void;

    pub fn gtk_notebook_new() -> *mut c_void;
    pub fn gtk_notebook_append_page(
        notebook: *mut c_void,
        child: *mut c_void,
        tab_label: *mut c_void,
    ) -> i32;
    pub fn gtk_notebook_set_current_page(notebook: *mut c_void, page_num: i32);
    pub fn gtk_notebook_get_current_page(notebook: *mut c_void) -> i32;
    pub fn gtk_notebook_set_show_tabs(notebook: *mut c_void, show_tabs: gboolean);
    pub fn gtk_notebook_set_show_border(notebook: *mut c_void, show_border: gboolean);
    pub fn gtk_notebook_remove_page(notebook: *mut c_void, page_num: i32);
    pub fn gtk_notebook_get_n_pages(notebook: *mut c_void) -> i32;
    pub fn gtk_notebook_get_nth_page(notebook: *mut c_void, page_num: i32) -> *mut c_void;
    pub fn gtk_notebook_set_tab_label(
        notebook: *mut c_void,
        child: *mut c_void,
        tab_label: *mut c_void,
    );
    pub fn gtk_notebook_set_scrollable(notebook: *mut c_void, scrollable: gboolean);
    pub fn gtk_notebook_set_tab_reorderable(
        notebook: *mut c_void,
        child: *mut c_void,
        reorderable: gboolean,
    );

    pub fn gtk_scrolled_window_new(hadjustment: *mut c_void, vadjustment: *mut c_void) -> *mut c_void;
    pub fn gtk_scrolled_window_set_policy(
        scrolled_window: *mut c_void,
        hscrollbar_policy: i32,
        vscrollbar_policy: i32,
    );
    pub fn gtk_scrolled_window_get_vadjustment(scrolled_window: *mut c_void) -> *mut c_void;
    pub fn gtk_adjustment_get_upper(adjustment: *mut c_void) -> f64;
    pub fn gtk_adjustment_get_page_size(adjustment: *mut c_void) -> f64;
    pub fn gtk_adjustment_set_value(adjustment: *mut c_void, value: f64);

    // TextView, TextBuffer, and TextIter
    pub fn gtk_text_view_new() -> *mut c_void;
    pub fn gtk_text_view_set_editable(view: *mut c_void, setting: gboolean);
    pub fn gtk_text_view_set_cursor_visible(view: *mut c_void, setting: gboolean);
    pub fn gtk_text_view_set_monospace(view: *mut c_void, monospace: gboolean);
    pub fn gtk_text_view_set_wrap_mode(view: *mut c_void, wrap_mode: i32);
    pub fn gtk_text_view_set_left_margin(view: *mut c_void, left_margin: i32);
    pub fn gtk_text_view_set_right_margin(view: *mut c_void, right_margin: i32);
    pub fn gtk_text_view_set_top_margin(view: *mut c_void, top_margin: i32);
    pub fn gtk_text_view_set_bottom_margin(view: *mut c_void, bottom_margin: i32);
    pub fn gtk_text_view_scroll_to_iter(
        view: *mut c_void,
        iter: *mut GtkTextIter,
        within_margin: f64,
        use_align: gboolean,
        xalign: f64,
        yalign: f64,
    ) -> gboolean;
    pub fn gtk_text_view_scroll_to_mark(
        view: *mut c_void,
        mark: *mut c_void,
        within_margin: f64,
        use_align: gboolean,
        xalign: f64,
        yalign: f64,
    );
    pub fn gtk_text_view_get_buffer(view: *mut c_void) -> *mut c_void;

    pub fn gtk_text_buffer_set_text(buffer: *mut c_void, text: *const c_char, len: i32);
    pub fn gtk_text_buffer_get_start_iter(buffer: *mut c_void, iter: *mut GtkTextIter);
    pub fn gtk_text_buffer_get_end_iter(buffer: *mut c_void, iter: *mut GtkTextIter);
    pub fn gtk_text_buffer_get_bounds(
        buffer: *mut c_void,
        start: *mut GtkTextIter,
        end: *mut GtkTextIter,
    );
    /// Returns a newly allocated UTF-8 copy of `[start, end)` (must be freed with `g_free`).
    pub fn gtk_text_buffer_get_text(
        buffer: *mut c_void,
        start: *const GtkTextIter,
        end: *const GtkTextIter,
        include_hidden_chars: gboolean,
    ) -> *mut c_char;
    pub fn gtk_text_buffer_get_insert(buffer: *mut c_void) -> *mut c_void;
    pub fn gtk_text_buffer_get_iter_at_mark(
        buffer: *mut c_void,
        iter: *mut GtkTextIter,
        mark: *mut c_void,
    );
    pub fn gtk_text_buffer_get_iter_at_line(
        buffer: *mut c_void,
        iter: *mut GtkTextIter,
        line_number: i32,
    );
    pub fn gtk_text_buffer_get_iter_at_line_offset(
        buffer: *mut c_void,
        iter: *mut GtkTextIter,
        line_number: i32,
        char_offset: i32,
    );
    pub fn gtk_text_buffer_place_cursor(buffer: *mut c_void, where_iter: *const GtkTextIter);
    pub fn gtk_text_buffer_select_range(
        buffer: *mut c_void,
        ins: *const GtkTextIter,
        bound: *const GtkTextIter,
    );
    pub fn gtk_text_buffer_get_selection_bounds(
        buffer: *mut c_void,
        start: *mut GtkTextIter,
        end: *mut GtkTextIter,
    ) -> gboolean;
    pub fn gtk_text_buffer_get_line_count(buffer: *mut c_void) -> i32;
    pub fn gtk_text_buffer_get_char_count(buffer: *mut c_void) -> i32;
    pub fn gtk_text_buffer_get_modified(buffer: *mut c_void) -> gboolean;
    pub fn gtk_text_buffer_set_modified(buffer: *mut c_void, setting: gboolean);
    pub fn gtk_text_buffer_insert_at_cursor(buffer: *mut c_void, text: *const c_char, len: i32);
    pub fn gtk_text_buffer_insert(
        buffer: *mut c_void,
        iter: *mut GtkTextIter,
        text: *const c_char,
        len: i32,
    );
    pub fn gtk_text_iter_get_line(iter: *const GtkTextIter) -> i32;
    pub fn gtk_text_iter_get_line_offset(iter: *const GtkTextIter) -> i32;
    pub fn gtk_text_iter_get_offset(iter: *const GtkTextIter) -> i32;

    // File chooser dialogs and filters

    /// Creates an in-process modal GTK3 file chooser dialog (NULL-terminated button pairs).
    pub fn gtk_file_chooser_dialog_new(
        title: *const c_char,
        parent: *mut c_void,
        action: i32,
        first_button_text: *const c_char,
        ...
    ) -> *mut c_void;
    pub fn gtk_dialog_run(dialog: *mut c_void) -> i32;
    /// Returns the selected filesystem path (must be freed with `g_free`).
    pub fn gtk_file_chooser_get_filename(chooser: *mut c_void) -> *mut c_char;
    pub fn gtk_file_chooser_set_current_folder(
        chooser: *mut c_void,
        filename: *const c_char,
    ) -> gboolean;
    pub fn gtk_file_chooser_set_current_name(chooser: *mut c_void, name: *const c_char);
    pub fn gtk_file_chooser_set_do_overwrite_confirmation(
        chooser: *mut c_void,
        do_overwrite_confirmation: gboolean,
    );
    pub fn gtk_file_chooser_add_filter(chooser: *mut c_void, filter: *mut c_void);
    pub fn gtk_file_filter_new() -> *mut c_void;
    pub fn gtk_file_filter_set_name(filter: *mut c_void, name: *const c_char);
    pub fn gtk_file_filter_add_pattern(filter: *mut c_void, pattern: *const c_char);
    pub fn gtk_file_filter_add_mime_type(filter: *mut c_void, mime_type: *const c_char);

    // Widget state, events, drawing, and CSS styling
    pub fn gtk_widget_get_visible(widget: *mut c_void) -> gboolean;
    pub fn gtk_widget_show_all(widget: *mut c_void);
    pub fn gtk_widget_hide(widget: *mut c_void);
    pub fn gtk_widget_show(widget: *mut c_void);
    pub fn gtk_widget_set_visible(widget: *mut c_void, visible: gboolean);
    pub fn gtk_widget_set_size_request(widget: *mut c_void, width: i32, height: i32);
    pub fn gtk_widget_set_halign(widget: *mut c_void, align: i32);
    pub fn gtk_widget_set_valign(widget: *mut c_void, align: i32);
    pub fn gtk_widget_set_hexpand(widget: *mut c_void, expand: gboolean);
    pub fn gtk_widget_set_vexpand(widget: *mut c_void, expand: gboolean);
    pub fn gtk_widget_destroy(widget: *mut c_void);
    pub fn gtk_widget_set_sensitive(widget: *mut c_void, sensitive: gboolean);
    pub fn gtk_widget_queue_draw(widget: *mut c_void);
    pub fn gtk_widget_set_name(widget: *mut c_void, name: *const c_char);
    /// Assigns an explicit GDK visual onto a widget (must be called before realizing).
    pub fn gtk_widget_set_visual(widget: *mut c_void, visual: *mut c_void);
    pub fn gtk_widget_get_allocated_width(widget: *mut c_void) -> i32;
    pub fn gtk_widget_get_allocated_height(widget: *mut c_void) -> i32;
    pub fn gtk_widget_add_events(widget: *mut c_void, events: i32);
    pub fn gtk_widget_set_tooltip_text(widget: *mut c_void, text: *const c_char);
    pub fn gtk_widget_grab_focus(widget: *mut c_void);
    pub fn gtk_widget_has_focus(widget: *mut c_void) -> gboolean;

    pub fn gtk_drawing_area_new() -> *mut c_void;
    pub fn gtk_event_box_new() -> *mut c_void;
    pub fn gtk_event_box_set_visible_window(event_box: *mut c_void, visible_window: gboolean);

    pub fn gtk_widget_get_style_context(widget: *mut c_void) -> *mut c_void;
    pub fn gtk_style_context_add_class(context: *mut c_void, class_name: *const c_char);
    pub fn gtk_style_context_remove_class(context: *mut c_void, class_name: *const c_char);
    pub fn gtk_style_context_add_provider(
        context: *mut c_void,
        provider: *mut c_void,
        priority: u32,
    );
    pub fn gtk_style_context_remove_provider(context: *mut c_void, provider: *mut c_void);
    pub fn gtk_css_provider_new() -> *mut c_void;
    pub fn gtk_css_provider_load_from_data(
        provider: *mut c_void,
        data: *const c_char,
        length: isize,
        error: *mut *mut c_void,
    ) -> gboolean;
    pub fn gtk_style_context_add_provider_for_screen(
        screen: *mut c_void,
        provider: *mut c_void,
        priority: u32,
    );
    pub fn gtk_style_context_remove_provider_for_screen(
        screen: *mut c_void,
        provider: *mut c_void,
    );
    pub fn gtk_settings_get_default() -> *mut c_void;
}
