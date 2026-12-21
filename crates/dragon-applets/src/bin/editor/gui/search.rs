//! Find & Replace search bar synchronization and incremental stepping for `bes-editor`.

use std::cell::RefCell;
use std::ffi::{c_void, CStr};

use dragon_ui::gtk_sys::*;

use crate::sourceview::{
    read_buffer_text, search_backward, search_forward, search_occurrences_count,
    update_search_settings,
};

use super::state::{read_entry_string, refresh_active_chrome, EditorUiState};

fn format_match_count(count: i32) -> String {
    if count < 0 {
        "...".to_string()
    } else if count == 0 {
        "No matches".to_string()
    } else if count == 1 {
        "1 match".to_string()
    } else {
        format!("{count} matches")
    }
}

pub(super) unsafe fn sync_search_on_active_tab(st: &EditorUiState) {
    let Some(idx) = st.active_tab_index() else {
        return;
    };
    let tab = &st.tabs[idx];
    let query = read_entry_string(st.entry_find);
    let case_s = gtk_toggle_button_get_active(st.btn_case) != 0;
    let word = gtk_toggle_button_get_active(st.btn_word) != 0;
    let regex = gtk_toggle_button_get_active(st.btn_regex) != 0;

    if tab.is_sourceview {
        update_search_settings(tab.search_settings, &query, case_s, word, regex);
        if query.is_empty() {
            gtk_label_set_text(st.lbl_match_count, cstr("").as_ptr());
        } else {
            let txt = format_match_count(search_occurrences_count(tab.search_context));
            gtk_label_set_text(st.lbl_match_count, cstr(&txt).as_ptr());
        }
    } else if query.is_empty() {
        gtk_label_set_text(st.lbl_match_count, cstr("").as_ptr());
    } else {
        let body = read_buffer_text(tab.buffer);
        let cnt = if case_s {
            body.matches(&query).count()
        } else {
            body.to_lowercase().matches(&query.to_lowercase()).count()
        };
        let txt = if cnt == 0 {
            "No matches".to_string()
        } else {
            format!("{cnt} matches")
        };
        gtk_label_set_text(st.lbl_match_count, cstr(&txt).as_ptr());
    }
}

pub(super) unsafe fn find_step(st: &EditorUiState, forward: bool) {
    let Some(idx) = st.active_tab_index() else {
        return;
    };
    let tab = &st.tabs[idx];
    let query = read_entry_string(st.entry_find);
    if query.is_empty() {
        return;
    }
    sync_search_on_active_tab(st);

    if tab.is_sourceview {
        let mut start = GtkTextIter::default();
        let mut end = GtkTextIter::default();
        let has_sel =
            gtk_text_buffer_get_selection_bounds(tab.buffer, &mut start, &mut end) != 0;
        let anchor = if has_sel {
            if forward { end } else { start }
        } else {
            let mut cur = GtkTextIter::default();
            let mark = gtk_text_buffer_get_insert(tab.buffer);
            gtk_text_buffer_get_iter_at_mark(tab.buffer, &mut cur, mark);
            cur
        };

        let found = if forward {
            search_forward(tab.search_context, tab.buffer, &anchor)
        } else {
            search_backward(tab.search_context, tab.buffer, &anchor)
        };
        if let Some((mut m_start, _m_end)) = found {
            gtk_text_view_scroll_to_iter(tab.view, &mut m_start, 0.15, 0, 0.0, 0.0);
            refresh_active_chrome(st);
            let cnt = search_occurrences_count(tab.search_context);
            if cnt > 0 {
                let msg = format_match_count(cnt);
                gtk_label_set_text(st.lbl_match_count, cstr(&msg).as_ptr());
            }
        } else {
            gtk_label_set_text(st.lbl_match_count, cstr("No matches").as_ptr());
        }
    } else {
        // Pure GTK3 fallback substring search when GtkSourceView 4 is absent.
        let body = read_buffer_text(tab.buffer);
        let case_s = gtk_toggle_button_get_active(st.btn_case) != 0;
        let hay = if case_s { body.clone() } else { body.to_lowercase() };
        let needle = if case_s { query.clone() } else { query.to_lowercase() };
        if let Some(byte_pos) = hay.find(&needle) {
            let line_idx = body[..byte_pos].bytes().filter(|&b| b == b'\n').count() as i32;
            let line_start = body[..byte_pos].rfind('\n').map(|p| p + 1).unwrap_or(0);
            let col_start = body[line_start..byte_pos].chars().count() as i32;
            let col_end = col_start + query.chars().count() as i32;
            let mut it_s = GtkTextIter::default();
            let mut it_e = GtkTextIter::default();
            gtk_text_buffer_get_iter_at_line_offset(tab.buffer, &mut it_s, line_idx, col_start);
            gtk_text_buffer_get_iter_at_line_offset(tab.buffer, &mut it_e, line_idx, col_end);
            gtk_text_buffer_select_range(tab.buffer, &it_s, &it_e);
            gtk_text_view_scroll_to_iter(tab.view, &mut it_s, 0.15, 0, 0.0, 0.0);
            refresh_active_chrome(st);
        }
    }
}

pub(super) unsafe fn toggle_find_bar(cell: &RefCell<EditorUiState>, show: bool, show_replace: bool) {
    let st = cell.borrow();
    gtk_widget_set_visible(st.box_find_bar, i32::from(show));
    gtk_widget_set_visible(st.box_replace_row, i32::from(show && show_replace));
    set_css_class(st.btn_find, "editor-btn-active", show);
    if show {
        // Seed search entry with active selection when short & single-line.
        if let Some(idx) = st.active_tab_index() {
            let tab = &st.tabs[idx];
            let mut s = GtkTextIter::default();
            let mut e = GtkTextIter::default();
            if gtk_text_buffer_get_selection_bounds(tab.buffer, &mut s, &mut e) != 0 {
                let ptr = gtk_text_buffer_get_text(tab.buffer, &s, &e, 1);
                if !ptr.is_null() {
                    let sel = CStr::from_ptr(ptr).to_string_lossy().into_owned();
                    g_free(ptr as *mut c_void);
                    if !sel.is_empty() && sel.len() <= 80 && !sel.contains('\n') {
                        gtk_entry_set_text(st.entry_find, cstr(&sel).as_ptr());
                    }
                }
            }
        }
        gtk_widget_grab_focus(st.entry_find);
        sync_search_on_active_tab(&st);
    } else if let Some(idx) = st.active_tab_index() {
        let tab = &st.tabs[idx];
        if tab.is_sourceview {
            update_search_settings(tab.search_settings, "", false, false, false);
        }
        gtk_widget_grab_focus(tab.view);
    }
}
