//! Native BesOS GTK3 CSD Graphical Plain Text Editor (`bes-editor`).
//!
//! Powered by Debian's `libgtksourceview-4-0` backend (`GtkSourceView`,
//! `GtkSourceBuffer`, multi-step Undo/Redo, line numbers, bracket matching,
//! syntax language manager, theme-matched color schemes, and incremental
//! `GtkSourceSearchContext` Find & Replace) with seamless fallback to GTK3
//! `GtkTextView`/`GtkTextBuffer` when unavailable.

#[path = "gui/callbacks.rs"]
mod callbacks;
#[path = "gui/css.rs"]
mod css;
#[path = "gui/dialogs.rs"]
mod dialogs;
#[path = "gui/search.rs"]
mod search;
#[path = "gui/state.rs"]
mod state;
#[path = "gui/tabs.rs"]
mod tabs;

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;

use dragon_ui::gtk_sys::*;
use dragon_ui::system_status::load_active_theme_with_fallback;
use dragon_ui::theme_model::BesTheme;

use crate::config::load_config;
use crate::document::{LineEnding, TextEncoding};
use crate::sourceview::{init_sourceview_if_available, is_gtksourceview_available};

use callbacks::*;
pub use css::build_editor_css;
use state::{
    apply_config_to_all_tabs, connect_cb, connect_event_cb, jump_to_line, make_button, make_label,
    make_toggle, set_notice, EditorUiState,
};
use tabs::{create_new_tab, open_path_in_editor};

/// Launches the BesOS GTK3 Plain Text Editor GUI window and main event loop.
pub fn launch_editor_gui(initial_files: &[PathBuf], initial_line: Option<usize>) {
    unsafe {
        g_set_prgname(cstr("bes-editor").as_ptr());
        gtk_init_check(std::ptr::null_mut(), std::ptr::null_mut());
        init_sourceview_if_available();
        apply_besos_theme();

        let theme = load_active_theme_with_fallback(false);
        let config = load_config();
        apply_css_for_screen(&build_editor_css(&theme, config.font_size_pt));

        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(window);
        gtk_window_set_title(window, cstr("Text Editor").as_ptr());
        gtk_window_set_default_size(window, 960, 640);
        gtk_window_set_position(window, GTK_WIN_POS_CENTER);
        let icon_path = dragon_common::paths::resolve_icon_svg("icon-editor");
        if std::path::Path::new(&icon_path).exists() {
            gtk_window_set_icon_from_file(window, cstr(&icon_path).as_ptr(), std::ptr::null_mut());
        }

        let header = gtk_header_bar_new();
        gtk_header_bar_set_title(header, cstr("Text Editor").as_ptr());
        gtk_header_bar_set_subtitle(header, cstr("BesOS Plain Text Editor").as_ptr());
        gtk_header_bar_set_show_close_button(header, 1);
        if let Some(hdr_icon) = load_scaled_icon_widget(&["icon-editor.svg"], 20) {
            gtk_header_bar_pack_start(header, hdr_icon);
        }
        gtk_window_set_titlebar(window, header);

        let outer_vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);

        // Primary action toolbar
        let toolbar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        set_css_class(toolbar, "editor-toolbar", true);

        let btn_new = make_button("New", "editor-btn", Some("New Tab (Ctrl+N)"));
        let btn_open = make_button("Open", "editor-btn", Some("Open File (Ctrl+O)"));
        let btn_save = make_button("Save", "editor-btn-primary", Some("Save Document (Ctrl+S)"));
        let btn_save_as = make_button("Save As", "editor-btn", Some("Save Copy As (Ctrl+Shift+S)"));
        let sep1 = gtk_separator_new(GTK_ORIENTATION_VERTICAL);
        let btn_undo = make_button("Undo", "editor-btn", Some("Undo (Ctrl+Z)"));
        let btn_redo = make_button("Redo", "editor-btn", Some("Redo (Ctrl+Shift+Z)"));
        let sep2 = gtk_separator_new(GTK_ORIENTATION_VERTICAL);
        let btn_find = make_button("Find", "editor-btn", Some("Find / Replace (Ctrl+F / Ctrl+H)"));
        let btn_goto = make_button("Go to Ln", "editor-btn", Some("Jump to Line (Ctrl+G)"));

        for (w, pad) in [
            (btn_new, 0),
            (btn_open, 0),
            (btn_save, 0),
            (btn_save_as, 0),
            (sep1, 2),
            (btn_undo, 0),
            (btn_redo, 0),
            (sep2, 2),
            (btn_find, 0),
            (btn_goto, 0),
        ] {
            gtk_box_pack_start(toolbar, w, 0, 0, pad);
        }

        let btn_zoom_in = make_button("A+", "editor-btn", Some("Increase Font Size (Ctrl++)"));
        let lbl_zoom = make_label(&format!("{}pt", config.font_size_pt), "status-text");
        let btn_zoom_out = make_button("A-", "editor-btn", Some("Decrease Font Size (Ctrl+-)"));
        let btn_syntax = make_toggle(
            "Syntax",
            "editor-btn",
            config.syntax_highlighting,
            "Toggle GtkSourceView Syntax Highlighting",
        );
        let btn_lines = make_toggle(
            "Lines",
            "editor-btn",
            config.show_line_numbers,
            "Show Line Numbers",
        );
        let btn_wrap = make_toggle("Wrap", "editor-btn", config.word_wrap, "Word Wrap Long Lines");

        for (w, pad) in [
            (btn_zoom_in, 0),
            (lbl_zoom, 2),
            (btn_zoom_out, 0),
            (btn_syntax, 2),
            (btn_lines, 0),
            (btn_wrap, 0),
        ] {
            gtk_box_pack_end(toolbar, w, 0, 0, pad);
        }

        let toolbar_scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(toolbar_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_NEVER);
        gtk_container_add(toolbar_scroll, toolbar);
        gtk_box_pack_start(outer_vbox, toolbar_scroll, 0, 0, 0);

        // Collapsible Find & Replace bar
        let box_find_bar = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        set_css_class(box_find_bar, "editor-find-bar", true);

        let row_find = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        let entry_find = gtk_search_entry_new();
        gtk_entry_set_placeholder_text(entry_find, cstr("Find in document...").as_ptr());
        gtk_widget_set_size_request(entry_find, 140, -1);

        let lbl_match_count = make_label("", "status-text");
        gtk_widget_set_size_request(lbl_match_count, 84, -1);

        let btn_prev = make_button("Prev", "editor-btn", None);
        let btn_next = make_button("Next", "editor-btn", None);
        let btn_case = make_toggle("Aa", "editor-btn", false, "Match Case");
        let btn_word = make_toggle("Word", "editor-btn", false, "Whole Word");
        let btn_regex = make_toggle(".*", "editor-btn", false, "Regular Expression");
        let btn_show_replace = make_button("Replace", "editor-btn", None);
        let btn_close_find = make_button("×", "editor-btn", Some("Close Find Bar (Esc)"));

        gtk_box_pack_start(row_find, entry_find, 1, 1, 0);
        gtk_box_pack_start(row_find, lbl_match_count, 0, 0, 2);
        for w in [btn_prev, btn_next, btn_case, btn_word, btn_regex, btn_show_replace] {
            gtk_box_pack_start(row_find, w, 0, 0, 0);
        }
        gtk_box_pack_end(row_find, btn_close_find, 0, 0, 0);
        gtk_box_pack_start(box_find_bar, row_find, 0, 0, 0);

        let box_replace_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        let entry_replace = gtk_entry_new();
        gtk_entry_set_placeholder_text(entry_replace, cstr("Replace with...").as_ptr());
        let btn_replace_one = make_button("Replace", "editor-btn", None);
        let btn_replace_all = make_button("Replace All", "editor-btn-primary", None);
        gtk_box_pack_start(box_replace_row, entry_replace, 1, 1, 0);
        gtk_box_pack_start(box_replace_row, btn_replace_one, 0, 0, 0);
        gtk_box_pack_start(box_replace_row, btn_replace_all, 0, 0, 0);
        gtk_box_pack_start(box_find_bar, box_replace_row, 0, 0, 0);
        gtk_box_pack_start(outer_vbox, box_find_bar, 0, 0, 0);

        // Collapsible Go to Line strip
        let box_goto_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        set_css_class(box_goto_bar, "editor-goto-bar", true);
        let lbl_goto = make_label("Go to line:", "status-text");
        let entry_goto = gtk_entry_new();
        gtk_entry_set_placeholder_text(entry_goto, cstr("Line number").as_ptr());
        gtk_widget_set_size_request(entry_goto, 140, -1);
        let btn_goto_go = make_button("Jump", "editor-btn-primary", None);
        let btn_goto_close = make_button("×", "editor-btn", None);
        gtk_box_pack_start(box_goto_bar, lbl_goto, 0, 0, 0);
        gtk_box_pack_start(box_goto_bar, entry_goto, 0, 0, 0);
        gtk_box_pack_start(box_goto_bar, btn_goto_go, 0, 0, 0);
        gtk_box_pack_end(box_goto_bar, btn_goto_close, 0, 0, 0);
        gtk_box_pack_start(outer_vbox, box_goto_bar, 0, 0, 0);

        // Multi-tab editor notebook
        let notebook = gtk_notebook_new();
        gtk_notebook_set_scrollable(notebook, 1);
        gtk_notebook_set_show_border(notebook, 0);
        gtk_widget_set_hexpand(notebook, 1);
        gtk_widget_set_vexpand(notebook, 1);
        gtk_box_pack_start(outer_vbox, notebook, 1, 1, 0);

        // Bottom status bar
        let statusbar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        set_css_class(statusbar, "editor-statusbar", true);
        let lbl_cursor = make_label("Ln 1, Col 1", "status-text");
        let lbl_stats = make_label("0 words · 1 line · 0 chars", "status-text");
        let lbl_notice = make_label("", "status-notice");
        let backend_txt = if is_gtksourceview_available() {
            "GtkSourceView 4"
        } else {
            "GTK3"
        };
        let lbl_backend = make_label(backend_txt, "status-pill");
        let lbl_lang = make_label("Plain Text", "status-pill");
        let lbl_encoding = make_label("UTF-8", "status-pill");
        let btn_eol = make_button("LF", "status-pill", Some("Click to switch LF / CRLF line endings"));

        gtk_box_pack_start(statusbar, lbl_cursor, 0, 0, 0);
        gtk_box_pack_start(statusbar, lbl_stats, 0, 0, 6);
        gtk_box_pack_start(statusbar, lbl_notice, 1, 1, 6);
        for w in [lbl_backend, lbl_lang, lbl_encoding, btn_eol] {
            gtk_box_pack_end(statusbar, w, 0, 0, 0);
        }

        gtk_box_pack_end(outer_vbox, statusbar, 0, 0, 0);
        gtk_container_add(window, outer_vbox);

        let state = Rc::new(RefCell::new(EditorUiState {
            theme,
            config,
            window,
            header,
            notebook,
            btn_undo,
            btn_redo,
            btn_find,
            btn_wrap,
            btn_lines,
            btn_syntax,
            lbl_zoom,
            box_find_bar,
            box_replace_row,
            entry_find,
            entry_replace,
            lbl_match_count,
            btn_case,
            btn_word,
            btn_regex,
            box_goto_bar,
            entry_goto,
            lbl_cursor,
            lbl_stats,
            lbl_notice,
            btn_eol,
            lbl_encoding,
            lbl_lang,
            tabs: Vec::new(),
            next_tab_id: 1,
            next_untitled_num: 1,
            updating_ui: false,
        }));

        let raw_ptr = Rc::as_ptr(&state) as *mut c_void;

        connect_event_cb(window, "delete-event", on_window_delete_event, raw_ptr);
        connect_cb(window, "destroy", on_window_destroy, std::ptr::null_mut());
        connect_event_cb(window, "key-press-event", on_window_key_press, raw_ptr);
        connect_event_cb(entry_find, "key-press-event", on_find_entry_key_press, raw_ptr);

        let bindings: &[(*mut c_void, &str, unsafe extern "C" fn(*mut c_void, *mut c_void))] = &[
            (btn_new, "clicked", on_new_clicked),
            (btn_open, "clicked", on_open_clicked),
            (btn_save, "clicked", on_save_clicked),
            (btn_save_as, "clicked", on_save_as_clicked),
            (btn_undo, "clicked", on_undo_clicked),
            (btn_redo, "clicked", on_redo_clicked),
            (btn_find, "clicked", on_find_toggle_clicked),
            (btn_goto, "clicked", on_goto_toggle_clicked),
            (btn_wrap, "toggled", on_wrap_toggled),
            (btn_lines, "toggled", on_lines_toggled),
            (btn_syntax, "toggled", on_syntax_toggled),
            (btn_zoom_out, "clicked", on_zoom_out_clicked),
            (btn_zoom_in, "clicked", on_zoom_in_clicked),
            (entry_find, "changed", on_find_changed),
            (btn_prev, "clicked", on_find_prev_clicked),
            (btn_next, "clicked", on_find_next_clicked),
            (btn_case, "toggled", on_find_changed),
            (btn_word, "toggled", on_find_changed),
            (btn_regex, "toggled", on_find_changed),
            (btn_show_replace, "clicked", on_replace_row_toggle),
            (btn_close_find, "clicked", on_find_close_clicked),
            (btn_replace_one, "clicked", on_replace_one_clicked),
            (entry_replace, "activate", on_replace_one_clicked),
            (btn_replace_all, "clicked", on_replace_all_clicked),
            (entry_goto, "activate", on_goto_execute),
            (btn_goto_go, "clicked", on_goto_execute),
            (btn_goto_close, "clicked", on_goto_toggle_clicked),
            (btn_eol, "clicked", on_eol_clicked),
        ];
        for &(widget, signal, cb) in bindings {
            connect_cb(widget, signal, cb, raw_ptr);
        }

        g_signal_connect_data(
            notebook,
            cstr("switch-page").as_ptr(),
            Some(std::mem::transmute::<
                unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void),
                unsafe extern "C" fn(),
            >(on_notebook_switch_page)),
            raw_ptr,
            None,
            0,
        );

        gtk_widget_show_all(window);
        gtk_widget_set_visible(box_find_bar, 0);
        gtk_widget_set_visible(box_replace_row, 0);
        gtk_widget_set_visible(box_goto_bar, 0);

        if initial_files.is_empty() {
            create_new_tab(&state, None, "", TextEncoding::Utf8, LineEnding::Lf, None, false);
        } else {
            let mut opened_any = false;
            for path in initial_files {
                if path.exists() {
                    opened_any |= open_path_in_editor(&state, path);
                } else {
                    create_new_tab(
                        &state,
                        Some(path.clone()),
                        "",
                        TextEncoding::Utf8,
                        LineEnding::Lf,
                        None,
                        false,
                    );
                    set_notice(&state.borrow(), &format!("New file: {}", path.display()));
                    opened_any = true;
                }
            }
            if !opened_any {
                create_new_tab(&state, None, "", TextEncoding::Utf8, LineEnding::Lf, None, false);
            }
            if let Some(ln) = initial_line {
                jump_to_line(&state, ln);
            }
        }

        register_live_theme_hook(on_editor_live_theme_changed, raw_ptr);

        gtk_main();
        drop(state);
    }
}

unsafe fn on_editor_live_theme_changed(theme: &BesTheme, data: *mut c_void) {
    if data.is_null() {
        return;
    }
    let cell = &*(data as *const RefCell<EditorUiState>);
    if let Ok(mut st) = cell.try_borrow_mut() {
        st.theme = theme.clone();
        apply_config_to_all_tabs(&mut st);
    }
}
