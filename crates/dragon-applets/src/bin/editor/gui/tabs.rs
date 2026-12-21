//! Multi-tab lifecycle (create, open, save, close, and quit confirmation) for `bes-editor`.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use dragon_ui::gtk_sys::*;

use crate::config::save_config;
use crate::document::{
    display_tab_name, load_document, save_document_atomic, LineEnding, TextEncoding,
};
use crate::sourceview::{
    create_editor_view_and_buffer, read_buffer_text, set_buffer_text_non_undoable,
};

use super::callbacks::{
    on_buffer_changed, on_buffer_mark_set, on_search_count_changed, on_tab_close_clicked,
};
use super::dialogs::{prompt_save_path, prompt_unsaved_choice};
use super::search::sync_search_on_active_tab;
use super::state::{
    apply_config_to_tab, connect_cb, make_button, refresh_active_chrome, set_notice, EditorTab,
    EditorUiState, TabCallbackCtx,
};

pub(super) unsafe fn create_new_tab(
    cell: &RefCell<EditorUiState>,
    path: Option<PathBuf>,
    initial_content: &str,
    encoding: TextEncoding,
    line_ending: LineEnding,
    modified_time: Option<SystemTime>,
    read_only: bool,
) -> usize {
    let ui_ptr = cell as *const RefCell<EditorUiState>;
    let (page_idx, view) = {
        let mut st = cell.borrow_mut();
        let tab_id = st.next_tab_id;
        st.next_tab_id += 1;
        let untitled_num = if path.is_none() {
            let n = st.next_untitled_num;
            st.next_untitled_num += 1;
            n
        } else {
            0
        };

        let (view, buffer, search_settings, search_context, is_sourceview) =
            create_editor_view_and_buffer();
        set_css_class(view, "editor-view", true);
        gtk_text_view_set_monospace(view, 1);
        gtk_text_view_set_editable(view, i32::from(!read_only));
        gtk_text_view_set_left_margin(view, 10);
        gtk_text_view_set_right_margin(view, 10);
        gtk_text_view_set_top_margin(view, 8);
        gtk_text_view_set_bottom_margin(view, 12);

        set_buffer_text_non_undoable(buffer, is_sourceview, initial_content);
        gtk_text_buffer_set_modified(buffer, 0);

        let mut start_iter = GtkTextIter::default();
        gtk_text_buffer_get_start_iter(buffer, &mut start_iter);
        gtk_text_buffer_place_cursor(buffer, &start_iter);

        let scrolled = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(scrolled, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_widget_set_hexpand(scrolled, 1);
        gtk_widget_set_vexpand(scrolled, 1);
        gtk_container_add(scrolled, view);

        let tab_hdr = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        let initial_title = display_tab_name(path.as_deref(), untitled_num);
        let tab_title_label = gtk_label_new(cstr(&initial_title).as_ptr());
        let btn_close = make_button("×", "editor-tab-close", Some("Close Tab (Ctrl+W)"));
        gtk_button_set_relief(btn_close, 2);
        gtk_box_pack_start(tab_hdr, tab_title_label, 1, 1, 0);
        gtk_box_pack_end(tab_hdr, btn_close, 0, 0, 0);
        gtk_widget_show_all(tab_hdr);
        gtk_widget_show_all(scrolled);

        let close_ctx = Box::into_raw(Box::new(TabCallbackCtx { ui_ptr, tab_id }));
        connect_cb(btn_close, "clicked", on_tab_close_clicked, close_ctx as *mut c_void);

        let raw_ui = ui_ptr as *mut c_void;
        connect_cb(buffer, "changed", on_buffer_changed, raw_ui);
        connect_cb(buffer, "modified-changed", on_buffer_changed, raw_ui);
        g_signal_connect_data(
            buffer,
            cstr("mark-set").as_ptr(),
            Some(std::mem::transmute::<
                unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void),
                unsafe extern "C" fn(),
            >(on_buffer_mark_set)),
            raw_ui,
            None,
            0,
        );
        if is_sourceview && !search_context.is_null() {
            g_signal_connect_data(
                search_context,
                cstr("notify::occurrences-count").as_ptr(),
                Some(to_g_callback_3(on_search_count_changed)),
                raw_ui,
                None,
                0,
            );
        }

        let mut tab = EditorTab {
            id: tab_id,
            untitled_num,
            path,
            encoding,
            line_ending,
            language_name: "Plain Text".to_string(),
            modified_time,
            read_only,
            page_widget: scrolled,
            view,
            buffer,
            search_settings,
            search_context,
            is_sourceview,
            tab_title_label,
        };
        let is_dark = st.theme.is_dark();
        let cfg = st.config.clone();
        apply_config_to_tab(&mut tab, &cfg, is_dark);

        let page_idx = gtk_notebook_append_page(st.notebook, scrolled, tab_hdr);
        gtk_notebook_set_tab_reorderable(st.notebook, scrolled, 1);
        st.tabs.push(tab);
        st.updating_ui = true;
        gtk_notebook_set_current_page(st.notebook, page_idx);
        st.updating_ui = false;
        (page_idx as usize, view)
    };

    {
        let st = cell.borrow();
        refresh_active_chrome(&st);
        sync_search_on_active_tab(&st);
    }
    gtk_widget_grab_focus(view);
    page_idx
}

pub(super) unsafe fn open_path_in_editor(cell: &RefCell<EditorUiState>, path: &Path) -> bool {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());

    {
        let st = cell.borrow();
        if let Some(existing_idx) = st
            .tabs
            .iter()
            .position(|t| t.path.as_deref() == Some(canonical.as_path()))
        {
            gtk_notebook_set_current_page(st.notebook, existing_idx as i32);
            gtk_widget_grab_focus(st.tabs[existing_idx].view);
            set_notice(&st, &format!("Switched to {}", canonical.display()));
            return true;
        }
    }

    match load_document(&canonical) {
        Ok(doc) => {
            let reuse_first = {
                let st = cell.borrow();
                st.tabs.len() == 1
                    && st.tabs[0].path.is_none()
                    && gtk_text_buffer_get_modified(st.tabs[0].buffer) == 0
                    && gtk_text_buffer_get_char_count(st.tabs[0].buffer) == 0
            };

            let had_nul = doc.had_nul_bytes;
            let opened_path = doc.path.clone();
            let opened_bytes = doc.file_size;

            if reuse_first {
                let mut st = cell.borrow_mut();
                let is_dark = st.theme.is_dark();
                let cfg = st.config.clone();
                let tab = &mut st.tabs[0];
                tab.path = Some(doc.path);
                tab.encoding = doc.encoding;
                tab.line_ending = doc.line_ending;
                tab.modified_time = doc.modified_time;
                tab.read_only = doc.read_only;
                gtk_text_view_set_editable(tab.view, i32::from(!doc.read_only));
                set_buffer_text_non_undoable(tab.buffer, tab.is_sourceview, &doc.content_lf);
                gtk_text_buffer_set_modified(tab.buffer, 0);
                let mut start_iter = GtkTextIter::default();
                gtk_text_buffer_get_start_iter(tab.buffer, &mut start_iter);
                gtk_text_buffer_place_cursor(tab.buffer, &start_iter);
                apply_config_to_tab(tab, &cfg, is_dark);
                let view = tab.view;
                refresh_active_chrome(&st);
                gtk_widget_grab_focus(view);
            } else {
                create_new_tab(
                    cell,
                    Some(doc.path),
                    &doc.content_lf,
                    doc.encoding,
                    doc.line_ending,
                    doc.modified_time,
                    doc.read_only,
                );
            }

            let mut st = cell.borrow_mut();
            st.config.record_recent_file(&opened_path);
            save_config(&st.config);
            if had_nul {
                set_notice(&st, "Opened with NUL bytes replaced (binary content)");
            } else {
                set_notice(
                    &st,
                    &format!("Opened {} ({opened_bytes} B)", opened_path.display()),
                );
            }
            true
        }
        Err(err) => {
            set_notice(&cell.borrow(), &format!("Open failed: {err}"));
            false
        }
    }
}

pub(super) unsafe fn save_tab_at(
    cell: &RefCell<EditorUiState>,
    idx: usize,
    force_prompt: bool,
) -> bool {
    let (parent, current_path, suggested, text, encoding, ending) = {
        let st = cell.borrow();
        let Some(tab) = st.tabs.get(idx) else {
            return false;
        };
        let suggested = match &tab.path {
            Some(p) => p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("untitled.txt")
                .to_string(),
            None => format!("untitled-{}.txt", tab.untitled_num.max(1)),
        };
        (
            st.window,
            tab.path.clone(),
            suggested,
            read_buffer_text(tab.buffer),
            tab.encoding,
            tab.line_ending,
        )
    };

    let target_path = if !force_prompt {
        match current_path {
            Some(p) => p,
            None => match prompt_save_path(parent, None, &suggested) {
                Some(chosen) => chosen,
                None => return false,
            },
        }
    } else {
        match prompt_save_path(parent, current_path.as_deref(), &suggested) {
            Some(chosen) => chosen,
            None => return false,
        }
    };

    match save_document_atomic(&target_path, &text, encoding, ending) {
        Ok((mtime, _bytes)) => {
            let mut st = cell.borrow_mut();
            let is_dark = st.theme.is_dark();
            let cfg = st.config.clone();
            if let Some(tab) = st.tabs.get_mut(idx) {
                tab.path = Some(target_path.clone());
                tab.modified_time = mtime;
                tab.read_only = false;
                gtk_text_view_set_editable(tab.view, 1);
                gtk_text_buffer_set_modified(tab.buffer, 0);
                apply_config_to_tab(tab, &cfg, is_dark);
            }
            st.config.record_recent_file(&target_path);
            save_config(&st.config);
            refresh_active_chrome(&st);
            let fname = target_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            set_notice(&st, &format!("Saved {fname}"));
            true
        }
        Err(err) => {
            set_notice(&cell.borrow(), &format!("Save failed: {err}"));
            false
        }
    }
}

pub(super) unsafe fn close_tab_by_index(cell: &RefCell<EditorUiState>, idx: usize) -> bool {
    let (parent, modified, name) = {
        let st = cell.borrow();
        let Some(tab) = st.tabs.get(idx) else {
            return false;
        };
        (
            st.window,
            gtk_text_buffer_get_modified(tab.buffer) != 0,
            display_tab_name(tab.path.as_deref(), tab.untitled_num),
        )
    };

    if modified {
        match prompt_unsaved_choice(parent, &name) {
            1 if !save_tab_at(cell, idx, false) => return false,
            1 | 2 => {}
            _ => return false,
        }
    }

    let need_blank = {
        let mut st = cell.borrow_mut();
        if idx >= st.tabs.len() {
            return false;
        }
        let nb_page = st.notebook_page_for_tab(idx);
        st.updating_ui = true;
        st.tabs.remove(idx);
        if let Some(p) = nb_page {
            gtk_notebook_remove_page(st.notebook, p);
        }
        st.updating_ui = false;
        st.tabs.is_empty()
    };

    if need_blank {
        create_new_tab(cell, None, "", TextEncoding::Utf8, LineEnding::Lf, None, false);
    } else {
        let st = cell.borrow();
        refresh_active_chrome(&st);
        sync_search_on_active_tab(&st);
    }
    true
}

pub(super) unsafe fn confirm_close_all_tabs(cell: &RefCell<EditorUiState>) -> bool {
    let tab_count = cell.borrow().tabs.len();
    for idx in 0..tab_count {
        let (parent, modified, name) = {
            let st = cell.borrow();
            let Some(tab) = st.tabs.get(idx) else {
                break;
            };
            (
                st.window,
                gtk_text_buffer_get_modified(tab.buffer) != 0,
                display_tab_name(tab.path.as_deref(), tab.untitled_num),
            )
        };
        if modified {
            gtk_notebook_set_current_page(cell.borrow().notebook, idx as i32);
            match prompt_unsaved_choice(parent, &name) {
                1 if !save_tab_at(cell, idx, false) => return false,
                1 | 2 => {}
                _ => return false,
            }
        }
    }
    true
}
