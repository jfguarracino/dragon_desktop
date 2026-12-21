//! Dynamic FFI bridge to Debian's `libgtksourceview-4.so.0` (`libgtksourceview-4-0`).
//!
//! Uses `dlopen` / `dlsym` at runtime so `bes-editor`:
//! 1. Uses Debian's full GtkSourceView 4 engine (line numbers gutter, current-line
//!    highlight, multi-step undo/redo, bracket matching, syntax language manager,
//!    theme-matched color schemes, and incremental Find & Replace with live match
//!    highlighting) whenever `libgtksourceview-4.so.0` is present.
//! 2. Falls back gracefully to GTK3's built-in `GtkTextView`/`GtkTextBuffer` if
//!    invoked in a stripped environment lacking `libgtksourceview-4-0`.

#[path = "sourceview/ffi.rs"]
mod ffi;
#[path = "sourceview/search.rs"]
mod search;

use std::ffi::{c_void, CStr, CString};
use std::path::Path;

use dragon_ui::gtk_sys::{
    g_free, gtk_text_buffer_get_bounds, gtk_text_buffer_get_text, gtk_text_buffer_set_text,
    gtk_text_view_get_buffer, gtk_text_view_new, GtkTextIter,
};

use ffi::{api, SMART_HOME_END_BEFORE};
pub use ffi::{init_sourceview_if_available, is_gtksourceview_available};
pub use search::{
    replace_all, replace_match, search_backward, search_forward, search_occurrences_count,
    update_search_settings,
};

/// Creates `(view_widget, text_buffer, search_settings, search_context, is_sourceview)`.
pub unsafe fn create_editor_view_and_buffer() -> (
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    bool,
) {
    if let Some(a) = api() {
        let buffer = (a.buffer_new)(std::ptr::null_mut());
        let view = (a.view_new_with_buffer)(buffer);
        let settings = (a.search_settings_new)();
        (a.search_settings_set_wrap_around)(settings, 1);
        let ctx = (a.search_context_new)(buffer, settings);
        (a.search_context_set_highlight)(ctx, 1);
        (a.buffer_set_highlight_matching_brackets)(buffer, 1);
        if let Some(f) = a.view_set_smart_backspace {
            f(view, 1);
        }
        if let Some(f) = a.view_set_smart_home_end {
            f(view, SMART_HOME_END_BEFORE);
        }
        return (view, buffer, settings, ctx, true);
    }

    let view = gtk_text_view_new();
    let buffer = gtk_text_view_get_buffer(view);
    (view, buffer, std::ptr::null_mut(), std::ptr::null_mut(), false)
}

/// Configures GtkSourceView gutter, indentation, and highlight options.
///
/// # Safety
/// `view` and `buffer` must be valid GTK/GtkSourceView widget/buffer pointers when `is_sourceview` is true.
pub unsafe fn apply_view_options(
    view: *mut c_void,
    buffer: *mut c_void,
    is_sourceview: bool,
    cfg: &crate::config::EditorConfig,
) {
    if !is_sourceview {
        return;
    }
    if let Some(a) = api() {
        (a.view_set_show_line_numbers)(view, i32::from(cfg.show_line_numbers));
        (a.view_set_highlight_current_line)(view, i32::from(cfg.highlight_current_line));
        (a.view_set_auto_indent)(view, i32::from(cfg.auto_indent));
        (a.view_set_tab_width)(view, cfg.tab_width.clamp(2, 8));
        (a.view_set_insert_spaces_instead_of_tabs)(view, i32::from(cfg.insert_spaces));
        (a.buffer_set_highlight_syntax)(buffer, i32::from(cfg.syntax_highlighting));
    }
}

/// Applies a GtkSourceView style scheme aligned with the active BesOS light/dark theme.
pub unsafe fn apply_theme_scheme(buffer: *mut c_void, is_sourceview: bool, is_dark: bool) {
    if !is_sourceview {
        return;
    }
    let Some(a) = api() else {
        return;
    };
    let mgr = (a.style_scheme_manager_get_default)();
    if mgr.is_null() {
        return;
    }
    let candidates: &[&str] = if is_dark {
        &["oblivion", "cobalt", "solarized-dark"]
    } else {
        &["tango", "classic", "kate"]
    };
    for name in candidates {
        if let Ok(c_name) = CString::new(*name) {
            let scheme = (a.style_scheme_manager_get_scheme)(mgr, c_name.as_ptr());
            if !scheme.is_null() {
                (a.buffer_set_style_scheme)(buffer, scheme);
                return;
            }
        }
    }
}

/// Guesses and applies the GtkSourceLanguage for a file path, returning its display name
/// (or `"Plain Text"` when plain/unrecognized).
pub unsafe fn detect_and_apply_language(
    buffer: *mut c_void,
    is_sourceview: bool,
    path: Option<&Path>,
    syntax_enabled: bool,
) -> String {
    if !is_sourceview {
        return "Plain Text".to_string();
    }
    let Some(a) = api() else {
        return "Plain Text".to_string();
    };
    (a.buffer_set_highlight_syntax)(buffer, i32::from(syntax_enabled));

    let Some(p) = path else {
        (a.buffer_set_language)(buffer, std::ptr::null_mut());
        return "Plain Text".to_string();
    };
    // Keep `.txt` and `.log` crisp plain text.
    if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
        if ext.eq_ignore_ascii_case("txt") || ext.eq_ignore_ascii_case("log") {
            (a.buffer_set_language)(buffer, std::ptr::null_mut());
            return "Plain Text".to_string();
        }
    }

    let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let Ok(c_fname) = CString::new(fname) else {
        return "Plain Text".to_string();
    };
    let lm = (a.language_manager_get_default)();
    if lm.is_null() {
        return "Plain Text".to_string();
    }
    let lang = (a.language_manager_guess_language)(lm, c_fname.as_ptr(), std::ptr::null());
    (a.buffer_set_language)(buffer, lang);
    if lang.is_null() {
        return "Plain Text".to_string();
    }
    let name_ptr = (a.language_get_name)(lang);
    if name_ptr.is_null() {
        "Plain Text".to_string()
    } else {
        CStr::from_ptr(name_ptr).to_string_lossy().into_owned()
    }
}

/// Replaces buffer contents without pushing an undo entry (used when loading a file from disk).
pub unsafe fn set_buffer_text_non_undoable(buffer: *mut c_void, is_sourceview: bool, text: &str) {
    let Ok(c_text) = CString::new(text) else {
        return;
    };
    if is_sourceview {
        if let Some(a) = api() {
            (a.buffer_begin_not_undoable_action)(buffer);
            gtk_text_buffer_set_text(buffer, c_text.as_ptr(), text.len() as i32);
            (a.buffer_end_not_undoable_action)(buffer);
            return;
        }
    }
    gtk_text_buffer_set_text(buffer, c_text.as_ptr(), text.len() as i32);
}

/// Reads the entire UTF-8 text from a `GtkTextBuffer` / `GtkSourceBuffer`.
pub unsafe fn read_buffer_text(buffer: *mut c_void) -> String {
    let mut start = GtkTextIter::default();
    let mut end = GtkTextIter::default();
    gtk_text_buffer_get_bounds(buffer, &mut start, &mut end);
    let ptr = gtk_text_buffer_get_text(buffer, &start, &end, 1);
    if ptr.is_null() {
        return String::new();
    }
    let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    g_free(ptr as *mut c_void);
    s
}

/// Performs undo on a GtkSourceBuffer when available.
pub unsafe fn undo(buffer: *mut c_void, is_sourceview: bool) -> bool {
    is_sourceview
        && api().is_some_and(|a| {
            if (a.buffer_can_undo)(buffer) != 0 {
                (a.buffer_undo)(buffer);
                true
            } else {
                false
            }
        })
}

/// Performs redo on a GtkSourceBuffer when available.
pub unsafe fn redo(buffer: *mut c_void, is_sourceview: bool) -> bool {
    is_sourceview
        && api().is_some_and(|a| {
            if (a.buffer_can_redo)(buffer) != 0 {
                (a.buffer_redo)(buffer);
                true
            } else {
                false
            }
        })
}

/// Returns `(can_undo, can_redo)` for toolbar sensitivity updates.
pub unsafe fn undo_redo_state(buffer: *mut c_void, is_sourceview: bool) -> (bool, bool) {
    if !is_sourceview {
        return (false, false);
    }
    api()
        .map(|a| {
            (
                (a.buffer_can_undo)(buffer) != 0,
                (a.buffer_can_redo)(buffer) != 0,
            )
        })
        .unwrap_or((false, false))
}
