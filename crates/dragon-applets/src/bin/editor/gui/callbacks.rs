//! GTK3 signal and keyboard shortcut callbacks for `bes-editor`.

use std::cell::RefCell;
use std::ffi::c_void;

use dragon_ui::gtk_sys::*;

use crate::config::{save_config, DEFAULT_FONT_PT};
use crate::document::{is_modified_externally, LineEnding, TextEncoding};
use crate::sourceview::{redo, replace_all, replace_match, undo};

use super::dialogs::prompt_open_file;
use super::search::{find_step, sync_search_on_active_tab, toggle_find_bar};
use super::state::{
    apply_config_to_all_tabs, jump_to_line, read_entry_string, refresh_active_chrome, set_notice,
    EditorUiState, TabCallbackCtx,
};
use super::tabs::{close_tab_by_index, confirm_close_all_tabs, create_new_tab, save_tab_at};

const GDK_KEY_RETURN: u32 = 0xff0d;
const GDK_KEY_KP_ENTER: u32 = 0xff8d;
const GDK_KEY_F3: u32 = 0xffc0;
const GDK_KEY_PLUS: u32 = 0x002b;
const GDK_KEY_EQUAL: u32 = 0x003d;
const GDK_KEY_MINUS: u32 = 0x002d;
const GDK_KEY_KP_ADD: u32 = 0xffab;
const GDK_KEY_KP_SUBTRACT: u32 = 0xffad;
const GDK_KEY_0: u32 = 0x0030;
const GDK_KEY_KP_0: u32 = 0xffb0;

unsafe fn update_config_and_apply(data: *mut c_void, mutator: impl FnOnce(&mut EditorUiState)) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let Ok(mut st) = cell.try_borrow_mut() else {
        return;
    };
    if st.updating_ui {
        return;
    }
    mutator(&mut st);
    save_config(&st.config);
    apply_config_to_all_tabs(&mut st);
}

unsafe fn perform_undo_or_redo(data: *mut c_void, is_redo: bool) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let st = cell.borrow();
    if let Some(idx) = st.active_tab_index() {
        let tab = &st.tabs[idx];
        let changed = if is_redo {
            redo(tab.buffer, tab.is_sourceview)
        } else {
            undo(tab.buffer, tab.is_sourceview)
        };
        if changed {
            refresh_active_chrome(&st);
        }
    }
}

pub(super) unsafe extern "C" fn on_buffer_changed(_buf: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let Ok(st) = cell.try_borrow() else {
        return;
    };
    if !st.updating_ui {
        refresh_active_chrome(&st);
    }
}

pub(super) unsafe extern "C" fn on_buffer_mark_set(
    _buf: *mut c_void,
    _iter: *mut c_void,
    _mark: *mut c_void,
    data: *mut c_void,
) {
    on_buffer_changed(_buf, data);
}

pub(super) unsafe extern "C" fn on_search_count_changed(
    _ctx: *mut c_void,
    _pspec: *mut c_void,
    data: *mut c_void,
) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let Ok(st) = cell.try_borrow() else {
        return;
    };
    if gtk_widget_get_visible(st.box_find_bar) != 0 {
        sync_search_on_active_tab(&st);
    }
}

pub(super) unsafe extern "C" fn on_notebook_switch_page(
    _nb: *mut c_void,
    _page: *mut c_void,
    _page_num: u32,
    data: *mut c_void,
) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let Ok(st) = cell.try_borrow() else {
        return;
    };
    if !st.updating_ui {
        // Refresh on next tick after GTK finishes updating current_page index.
        g_idle_add(Some(on_idle_refresh_chrome), data);
    }
}

unsafe extern "C" fn on_idle_refresh_chrome(data: *mut c_void) -> gboolean {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let Ok(st) = cell.try_borrow() else {
        return 0;
    };
    refresh_active_chrome(&st);
    if let Some(idx) = st.active_tab_index() {
        let tab = &st.tabs[idx];
        if let Some(ref p) = tab.path {
            if is_modified_externally(p, tab.modified_time) {
                set_notice(&st, "File changed on disk — save carefully or reopen");
            }
        }
    }
    if gtk_widget_get_visible(st.box_find_bar) != 0 {
        sync_search_on_active_tab(&st);
    }
    0
}

pub(super) unsafe extern "C" fn on_tab_close_clicked(_btn: *mut c_void, data: *mut c_void) {
    let ctx = &*(data as *const TabCallbackCtx);
    let cell = &*ctx.ui_ptr;
    let idx = cell.borrow().tab_index_by_id(ctx.tab_id);
    if let Some(i) = idx {
        close_tab_by_index(cell, i);
    }
}

pub(super) unsafe extern "C" fn on_new_clicked(_btn: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    create_new_tab(cell, None, "", TextEncoding::Utf8, LineEnding::Lf, None, false);
    set_notice(&cell.borrow(), "New document");
}

pub(super) unsafe extern "C" fn on_open_clicked(_btn: *mut c_void, data: *mut c_void) {
    prompt_open_file(&*(data as *const RefCell<EditorUiState>));
}

pub(super) unsafe extern "C" fn on_save_clicked(_btn: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let idx = cell.borrow().active_tab_index();
    if let Some(i) = idx {
        save_tab_at(cell, i, false);
    }
}

pub(super) unsafe extern "C" fn on_save_as_clicked(_btn: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let idx = cell.borrow().active_tab_index();
    if let Some(i) = idx {
        save_tab_at(cell, i, true);
    }
}

pub(super) unsafe extern "C" fn on_undo_clicked(_btn: *mut c_void, data: *mut c_void) {
    perform_undo_or_redo(data, false);
}

pub(super) unsafe extern "C" fn on_redo_clicked(_btn: *mut c_void, data: *mut c_void) {
    perform_undo_or_redo(data, true);
}

pub(super) unsafe extern "C" fn on_find_toggle_clicked(_btn: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let visible = gtk_widget_get_visible(cell.borrow().box_find_bar) != 0;
    toggle_find_bar(cell, !visible, false);
}

pub(super) unsafe extern "C" fn on_replace_row_toggle(_btn: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let st = cell.borrow();
    let vis = gtk_widget_get_visible(st.box_replace_row) != 0;
    gtk_widget_set_visible(st.box_replace_row, i32::from(!vis));
    if !vis {
        gtk_widget_grab_focus(st.entry_replace);
    }
}

pub(super) unsafe extern "C" fn on_find_close_clicked(_btn: *mut c_void, data: *mut c_void) {
    toggle_find_bar(&*(data as *const RefCell<EditorUiState>), false, false);
}

pub(super) unsafe extern "C" fn on_find_changed(_entry: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    if let Ok(st) = cell.try_borrow() {
        sync_search_on_active_tab(&st);
    }
}

pub(super) unsafe extern "C" fn on_find_next_clicked(_btn: *mut c_void, data: *mut c_void) {
    find_step(&(*(data as *const RefCell<EditorUiState>)).borrow(), true);
}

pub(super) unsafe extern "C" fn on_find_prev_clicked(_btn: *mut c_void, data: *mut c_void) {
    find_step(&(*(data as *const RefCell<EditorUiState>)).borrow(), false);
}

pub(super) unsafe extern "C" fn on_replace_one_clicked(_btn: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let st = cell.borrow();
    let Some(idx) = st.active_tab_index() else {
        return;
    };
    let tab = &st.tabs[idx];
    if !tab.is_sourceview || tab.read_only {
        return;
    }
    let replacement = read_entry_string(st.entry_replace);
    let mut s = GtkTextIter::default();
    let mut e = GtkTextIter::default();
    if gtk_text_buffer_get_selection_bounds(tab.buffer, &mut s, &mut e) != 0
        && replace_match(tab.search_context, tab.buffer, s, e, &replacement)
    {
        set_notice(&st, "Replaced match");
    }
    find_step(&st, true);
}

pub(super) unsafe extern "C" fn on_replace_all_clicked(_btn: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let st = cell.borrow();
    let Some(idx) = st.active_tab_index() else {
        return;
    };
    let tab = &st.tabs[idx];
    if !tab.is_sourceview || tab.read_only {
        return;
    }
    sync_search_on_active_tab(&st);
    let replacement = read_entry_string(st.entry_replace);
    let count = replace_all(tab.search_context, &replacement);
    refresh_active_chrome(&st);
    sync_search_on_active_tab(&st);
    set_notice(&st, &format!("Replaced {count} occurrence(s)"));
}

pub(super) unsafe extern "C" fn on_wrap_toggled(_btn: *mut c_void, data: *mut c_void) {
    update_config_and_apply(data, |st| {
        st.config.word_wrap = gtk_toggle_button_get_active(st.btn_wrap) != 0;
    });
}

pub(super) unsafe extern "C" fn on_lines_toggled(_btn: *mut c_void, data: *mut c_void) {
    update_config_and_apply(data, |st| {
        st.config.show_line_numbers = gtk_toggle_button_get_active(st.btn_lines) != 0;
    });
}

pub(super) unsafe extern "C" fn on_syntax_toggled(_btn: *mut c_void, data: *mut c_void) {
    update_config_and_apply(data, |st| {
        st.config.syntax_highlighting = gtk_toggle_button_get_active(st.btn_syntax) != 0;
    });
}

pub(super) unsafe extern "C" fn on_zoom_out_clicked(_btn: *mut c_void, data: *mut c_void) {
    update_config_and_apply(data, |st| {
        st.config.step_font_size(-1);
    });
}

pub(super) unsafe extern "C" fn on_zoom_in_clicked(_btn: *mut c_void, data: *mut c_void) {
    update_config_and_apply(data, |st| {
        st.config.step_font_size(1);
    });
}

pub(super) unsafe extern "C" fn on_goto_toggle_clicked(_btn: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let st = cell.borrow();
    let vis = gtk_widget_get_visible(st.box_goto_bar) != 0;
    gtk_widget_set_visible(st.box_goto_bar, i32::from(!vis));
    if !vis {
        gtk_entry_set_text(st.entry_goto, cstr("").as_ptr());
        gtk_widget_grab_focus(st.entry_goto);
    } else if let Some(idx) = st.active_tab_index() {
        gtk_widget_grab_focus(st.tabs[idx].view);
    }
}

pub(super) unsafe extern "C" fn on_goto_execute(_w: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let raw = read_entry_string(cell.borrow().entry_goto);
    if let Ok(line_num) = raw.trim().parse::<usize>() {
        gtk_widget_set_visible(cell.borrow().box_goto_bar, 0);
        jump_to_line(cell, line_num.max(1));
    }
}

pub(super) unsafe extern "C" fn on_eol_clicked(_btn: *mut c_void, data: *mut c_void) {
    let cell = &*(data as *const RefCell<EditorUiState>);
    let mut st = cell.borrow_mut();
    if let Some(idx) = st.active_tab_index() {
        let next = st.tabs[idx].line_ending.toggle();
        st.tabs[idx].line_ending = next;
        gtk_text_buffer_set_modified(st.tabs[idx].buffer, 1);
        refresh_active_chrome(&st);
        set_notice(&st, &format!("Line endings set to {}", next.label()));
    }
}

pub(super) unsafe extern "C" fn on_window_key_press(
    _win: *mut c_void,
    event_ptr: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    if event_ptr.is_null() {
        return 0;
    }
    let ev = &*(event_ptr as *const GdkEventKey);
    let cell = &*(data as *const RefCell<EditorUiState>);
    let ctrl = (ev.state & GDK_CONTROL_MASK) != 0;
    let shift = (ev.state & GDK_SHIFT_MASK) != 0;
    let kv = ev.keyval;

    if kv == GDK_KEY_ESCAPE {
        if gtk_widget_get_visible(cell.borrow().box_find_bar) != 0 {
            toggle_find_bar(cell, false, false);
            return 1;
        }
        if gtk_widget_get_visible(cell.borrow().box_goto_bar) != 0 {
            gtk_widget_set_visible(cell.borrow().box_goto_bar, 0);
            if let Some(idx) = cell.borrow().active_tab_index() {
                gtk_widget_grab_focus(cell.borrow().tabs[idx].view);
            }
            return 1;
        }
        return 0;
    }
    if kv == GDK_KEY_F3 {
        find_step(&cell.borrow(), !shift);
        return 1;
    }
    if !ctrl {
        return 0;
    }

    let lower = if (0x41..=0x5a).contains(&kv) {
        kv + 0x20
    } else {
        kv
    };
    match lower {
        0x6e => on_new_clicked(std::ptr::null_mut(), data),
        0x6f => prompt_open_file(cell),
        0x73 => {
            if let Some(i) = cell.borrow().active_tab_index() {
                save_tab_at(cell, i, shift);
            }
        }
        0x77 => {
            if let Some(i) = cell.borrow().active_tab_index() {
                close_tab_by_index(cell, i);
            }
        }
        0x71 => {
            if confirm_close_all_tabs(cell) {
                gtk_main_quit();
            }
        }
        0x66 => toggle_find_bar(cell, true, false),
        0x68 => toggle_find_bar(cell, true, true),
        0x67 => on_goto_toggle_clicked(std::ptr::null_mut(), data),
        0x7a => perform_undo_or_redo(data, shift),
        0x79 => perform_undo_or_redo(data, true),
        GDK_KEY_PLUS | GDK_KEY_EQUAL | GDK_KEY_KP_ADD => on_zoom_in_clicked(std::ptr::null_mut(), data),
        GDK_KEY_MINUS | GDK_KEY_KP_SUBTRACT => on_zoom_out_clicked(std::ptr::null_mut(), data),
        GDK_KEY_0 | GDK_KEY_KP_0 => {
            update_config_and_apply(data, |st| st.config.font_size_pt = DEFAULT_FONT_PT);
        }
        _ => return 0,
    }
    1
}

pub(super) unsafe extern "C" fn on_find_entry_key_press(
    _entry: *mut c_void,
    event_ptr: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    if event_ptr.is_null() {
        return 0;
    }
    let ev = &*(event_ptr as *const GdkEventKey);
    if ev.keyval == GDK_KEY_RETURN || ev.keyval == GDK_KEY_KP_ENTER {
        let shift = (ev.state & GDK_SHIFT_MASK) != 0;
        let cell = &*(data as *const RefCell<EditorUiState>);
        find_step(&cell.borrow(), !shift);
        return 1;
    }
    0
}

pub(super) unsafe extern "C" fn on_window_delete_event(
    _win: *mut c_void,
    _event: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    let cell = &*(data as *const RefCell<EditorUiState>);
    i32::from(!confirm_close_all_tabs(cell))
}
