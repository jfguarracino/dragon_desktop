//! Shared GTK3 widget state, chrome synchronization, and widget construction helpers for `bes-editor`.

use std::cell::RefCell;
use std::ffi::{c_void, CStr};
use std::path::PathBuf;
use std::time::SystemTime;

use dragon_ui::gtk_sys::*;
use dragon_ui::theme_model::BesTheme;

use crate::config::EditorConfig;
use crate::document::{compute_stats, display_tab_name, LineEnding, TextEncoding};
use crate::sourceview::{
    apply_theme_scheme, apply_view_options, detect_and_apply_language, read_buffer_text,
    undo_redo_state,
};

use super::css::build_editor_css;

pub(super) struct EditorTab {
    pub id: u64,
    pub untitled_num: usize,
    pub path: Option<PathBuf>,
    pub encoding: TextEncoding,
    pub line_ending: LineEnding,
    pub language_name: String,
    pub modified_time: Option<SystemTime>,
    pub read_only: bool,
    pub page_widget: *mut c_void,
    pub view: *mut c_void,
    pub buffer: *mut c_void,
    pub search_settings: *mut c_void,
    pub search_context: *mut c_void,
    pub is_sourceview: bool,
    pub tab_title_label: *mut c_void,
}

pub(super) struct EditorUiState {
    pub theme: BesTheme,
    pub config: EditorConfig,
    pub window: *mut c_void,
    pub header: *mut c_void,
    pub notebook: *mut c_void,
    pub btn_undo: *mut c_void,
    pub btn_redo: *mut c_void,
    pub btn_find: *mut c_void,
    pub btn_wrap: *mut c_void,
    pub btn_lines: *mut c_void,
    pub btn_syntax: *mut c_void,
    pub lbl_zoom: *mut c_void,
    pub box_find_bar: *mut c_void,
    pub box_replace_row: *mut c_void,
    pub entry_find: *mut c_void,
    pub entry_replace: *mut c_void,
    pub lbl_match_count: *mut c_void,
    pub btn_case: *mut c_void,
    pub btn_word: *mut c_void,
    pub btn_regex: *mut c_void,
    pub box_goto_bar: *mut c_void,
    pub entry_goto: *mut c_void,
    pub lbl_cursor: *mut c_void,
    pub lbl_stats: *mut c_void,
    pub lbl_notice: *mut c_void,
    pub btn_eol: *mut c_void,
    pub lbl_encoding: *mut c_void,
    pub lbl_lang: *mut c_void,
    pub tabs: Vec<EditorTab>,
    pub next_tab_id: u64,
    pub next_untitled_num: usize,
    pub updating_ui: bool,
}

pub(super) struct TabCallbackCtx {
    pub ui_ptr: *const RefCell<EditorUiState>,
    pub tab_id: u64,
}

impl EditorUiState {
    pub(super) fn active_tab_index(&self) -> Option<usize> {
        let cur = unsafe { gtk_notebook_get_current_page(self.notebook) };
        if cur < 0 {
            return None;
        }
        let page = unsafe { gtk_notebook_get_nth_page(self.notebook, cur) };
        if !page.is_null() {
            if let Some(pos) = self.tabs.iter().position(|t| t.page_widget == page) {
                return Some(pos);
            }
        }
        ((cur as usize) < self.tabs.len()).then_some(cur as usize)
    }

    pub(super) fn notebook_page_for_tab(&self, tab_idx: usize) -> Option<i32> {
        let target = self.tabs.get(tab_idx)?.page_widget;
        let n = unsafe { gtk_notebook_get_n_pages(self.notebook) };
        (0..n).find(|&i| unsafe { gtk_notebook_get_nth_page(self.notebook, i) } == target)
    }

    pub(super) fn tab_index_by_id(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }
}

pub(super) unsafe fn make_button(label: &str, css_class: &str, tooltip: Option<&str>) -> *mut c_void {
    let btn = gtk_button_new_with_label(cstr(label).as_ptr());
    set_css_class(btn, css_class, true);
    if let Some(tip) = tooltip {
        gtk_widget_set_tooltip_text(btn, cstr(tip).as_ptr());
    }
    btn
}

pub(super) unsafe fn make_toggle(
    label: &str,
    css_class: &str,
    active: bool,
    tooltip: &str,
) -> *mut c_void {
    let btn = gtk_toggle_button_new_with_label(cstr(label).as_ptr());
    set_css_class(btn, css_class, true);
    gtk_toggle_button_set_active(btn, i32::from(active));
    gtk_widget_set_tooltip_text(btn, cstr(tooltip).as_ptr());
    btn
}

pub(super) unsafe fn make_label(text: &str, css_class: &str) -> *mut c_void {
    let lbl = gtk_label_new(cstr(text).as_ptr());
    set_css_class(lbl, css_class, true);
    lbl
}

pub(super) unsafe fn connect_cb(
    widget: *mut c_void,
    signal: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
    data: *mut c_void,
) {
    g_signal_connect_data(
        widget,
        cstr(signal).as_ptr(),
        Some(to_g_callback(cb)),
        data,
        None,
        0,
    );
}

pub(super) unsafe fn connect_event_cb(
    widget: *mut c_void,
    signal: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> gboolean,
    data: *mut c_void,
) {
    g_signal_connect_data(
        widget,
        cstr(signal).as_ptr(),
        Some(to_g_callback_draw(cb)),
        data,
        None,
        0,
    );
}

pub(super) unsafe fn read_entry_string(entry: *mut c_void) -> String {
    if entry.is_null() {
        return String::new();
    }
    let ptr = gtk_entry_get_text(entry);
    if ptr.is_null() {
        String::new()
    } else {
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    }
}

pub(super) unsafe fn set_notice(st: &EditorUiState, msg: &str) {
    gtk_label_set_text(st.lbl_notice, cstr(msg).as_ptr());
}

pub(super) unsafe fn update_tab_label(tab: &EditorTab) {
    let modified = gtk_text_buffer_get_modified(tab.buffer) != 0;
    let base = display_tab_name(tab.path.as_deref(), tab.untitled_num);
    let label = if modified { format!("● {base}") } else { base };
    gtk_label_set_text(tab.tab_title_label, cstr(&label).as_ptr());
}

pub(super) unsafe fn refresh_active_chrome(st: &EditorUiState) {
    let Some(idx) = st.active_tab_index() else {
        gtk_header_bar_set_title(st.header, cstr("Text Editor").as_ptr());
        gtk_header_bar_set_subtitle(st.header, cstr("BesOS Plain Text Editor").as_ptr());
        return;
    };
    let tab = &st.tabs[idx];
    let modified = gtk_text_buffer_get_modified(tab.buffer) != 0;
    let base_name = display_tab_name(tab.path.as_deref(), tab.untitled_num);
    let win_title = if modified {
        format!("● {base_name} — Text Editor")
    } else {
        format!("{base_name} — Text Editor")
    };
    let hdr_title = if modified {
        format!("● {base_name}")
    } else {
        base_name
    };
    let subtitle = match &tab.path {
        Some(p) if tab.read_only => format!("{} (Read-Only)", p.display()),
        Some(p) => p.display().to_string(),
        None => "Unsaved Plain Text Document".to_string(),
    };
    gtk_window_set_title(st.window, cstr(&win_title).as_ptr());
    gtk_header_bar_set_title(st.header, cstr(&hdr_title).as_ptr());
    gtk_header_bar_set_subtitle(st.header, cstr(&subtitle).as_ptr());
    update_tab_label(tab);

    let (can_u, can_r) = undo_redo_state(tab.buffer, tab.is_sourceview);
    gtk_widget_set_sensitive(st.btn_undo, i32::from(can_u));
    gtk_widget_set_sensitive(st.btn_redo, i32::from(can_r));

    let insert_mark = gtk_text_buffer_get_insert(tab.buffer);
    let mut cur_iter = GtkTextIter::default();
    gtk_text_buffer_get_iter_at_mark(tab.buffer, &mut cur_iter, insert_mark);
    let ln = gtk_text_iter_get_line(&cur_iter) + 1;
    let col = gtk_text_iter_get_line_offset(&cur_iter) + 1;

    let mut sel_s = GtkTextIter::default();
    let mut sel_e = GtkTextIter::default();
    let cursor_text = if gtk_text_buffer_get_selection_bounds(tab.buffer, &mut sel_s, &mut sel_e) != 0
    {
        let sel_chars = (gtk_text_iter_get_offset(&sel_e) - gtk_text_iter_get_offset(&sel_s)).abs();
        format!("Ln {ln}, Col {col} ({sel_chars} sel)")
    } else {
        format!("Ln {ln}, Col {col}")
    };
    gtk_label_set_text(st.lbl_cursor, cstr(&cursor_text).as_ptr());

    let full_text = read_buffer_text(tab.buffer);
    let stats = compute_stats(&full_text);
    let stats_txt = format!(
        "{} {} · {} {} · {} chars",
        stats.words,
        if stats.words == 1 { "word" } else { "words" },
        stats.lines,
        if stats.lines == 1 { "line" } else { "lines" },
        stats.chars
    );
    gtk_label_set_text(st.lbl_stats, cstr(&stats_txt).as_ptr());

    gtk_button_set_label(st.btn_eol, cstr(tab.line_ending.label()).as_ptr());
    gtk_label_set_text(st.lbl_encoding, cstr(tab.encoding.label()).as_ptr());
    gtk_label_set_text(st.lbl_lang, cstr(&tab.language_name).as_ptr());
    let zoom_txt = format!("{}pt", st.config.font_size_pt);
    gtk_label_set_text(st.lbl_zoom, cstr(&zoom_txt).as_ptr());
}

pub(super) unsafe fn apply_config_to_tab(tab: &mut EditorTab, cfg: &EditorConfig, is_dark: bool) {
    let wrap = if cfg.word_wrap {
        GTK_WRAP_WORD_CHAR
    } else {
        GTK_WRAP_NONE
    };
    gtk_text_view_set_wrap_mode(tab.view, wrap);
    apply_view_options(tab.view, tab.buffer, tab.is_sourceview, cfg);
    apply_theme_scheme(tab.buffer, tab.is_sourceview, is_dark);
    tab.language_name = detect_and_apply_language(
        tab.buffer,
        tab.is_sourceview,
        tab.path.as_deref(),
        cfg.syntax_highlighting,
    );
}

pub(super) unsafe fn apply_config_to_all_tabs(st: &mut EditorUiState) {
    let is_dark = st.theme.is_dark();
    let cfg = st.config.clone();
    for tab in &mut st.tabs {
        apply_config_to_tab(tab, &cfg, is_dark);
    }
    apply_css_for_screen(&build_editor_css(&st.theme, st.config.font_size_pt));
    refresh_active_chrome(st);
}

pub(super) unsafe fn jump_to_line(cell: &RefCell<EditorUiState>, line_1_based: usize) {
    let st = cell.borrow();
    let Some(idx) = st.active_tab_index() else {
        return;
    };
    let tab = &st.tabs[idx];
    let total = gtk_text_buffer_get_line_count(tab.buffer).max(1);
    let target = (line_1_based.saturating_sub(1) as i32).clamp(0, total - 1);
    let mut iter = GtkTextIter::default();
    gtk_text_buffer_get_iter_at_line(tab.buffer, &mut iter, target);
    gtk_text_buffer_place_cursor(tab.buffer, &iter);
    gtk_text_view_scroll_to_iter(tab.view, &mut iter, 0.15, 1, 0.0, 0.35);
    gtk_widget_grab_focus(tab.view);
    refresh_active_chrome(&st);
}
