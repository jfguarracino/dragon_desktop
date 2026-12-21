//! `GtkSourceSearchSettings` and `GtkSourceSearchContext` wrappers.

use std::ffi::{c_void, CString};

use dragon_ui::gtk_sys::{
    g_error_free, gboolean, gtk_text_buffer_place_cursor, gtk_text_buffer_select_range, GtkTextIter,
};

use super::ffi::api;

/// Updates GtkSourceSearchSettings parameters on the active tab's search context.
pub unsafe fn update_search_settings(
    settings: *mut c_void,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
) {
    if settings.is_null() {
        return;
    }
    let Some(a) = api() else {
        return;
    };
    if query.is_empty() {
        (a.search_settings_set_search_text)(settings, std::ptr::null());
    } else if let Ok(c_q) = CString::new(query) {
        (a.search_settings_set_search_text)(settings, c_q.as_ptr());
    }
    (a.search_settings_set_case_sensitive)(settings, i32::from(case_sensitive));
    (a.search_settings_set_at_word_boundaries)(settings, i32::from(whole_word));
    (a.search_settings_set_regex_enabled)(settings, i32::from(regex));
    (a.search_settings_set_wrap_around)(settings, 1);
}

/// Returns occurrence count reported by GtkSourceSearchContext (`-1` if scanning async).
pub unsafe fn search_occurrences_count(ctx: *mut c_void) -> i32 {
    if ctx.is_null() {
        return 0;
    }
    api()
        .map(|a| (a.search_context_get_occurrences_count)(ctx))
        .unwrap_or(0)
}

unsafe fn search_step(
    ctx: *mut c_void,
    buffer: *mut c_void,
    from_iter: &GtkTextIter,
    forward: bool,
) -> Option<(GtkTextIter, GtkTextIter)> {
    if ctx.is_null() {
        return None;
    }
    let a = api()?;
    let mut m_start = GtkTextIter::default();
    let mut m_end = GtkTextIter::default();
    let mut wrapped: gboolean = 0;
    let step_fn = if forward {
        a.search_context_forward
    } else {
        a.search_context_backward
    };
    if step_fn(ctx, from_iter, &mut m_start, &mut m_end, &mut wrapped) != 0 {
        gtk_text_buffer_select_range(buffer, &m_start, &m_end);
        Some((m_start, m_end))
    } else {
        None
    }
}

/// Searches forward from `from_iter`, selecting the match and returning `(match_start, match_end)`.
pub unsafe fn search_forward(
    ctx: *mut c_void,
    buffer: *mut c_void,
    from_iter: &GtkTextIter,
) -> Option<(GtkTextIter, GtkTextIter)> {
    search_step(ctx, buffer, from_iter, true)
}

/// Searches backward from `from_iter`, selecting the match and returning `(match_start, match_end)`.
pub unsafe fn search_backward(
    ctx: *mut c_void,
    buffer: *mut c_void,
    from_iter: &GtkTextIter,
) -> Option<(GtkTextIter, GtkTextIter)> {
    search_step(ctx, buffer, from_iter, false)
}

/// Replaces the specified match range via GtkSourceSearchContext.
pub unsafe fn replace_match(
    ctx: *mut c_void,
    buffer: *mut c_void,
    mut m_start: GtkTextIter,
    mut m_end: GtkTextIter,
    replacement: &str,
) -> bool {
    if ctx.is_null() {
        return false;
    }
    let (Some(a), Ok(c_rep)) = (api(), CString::new(replacement)) else {
        return false;
    };
    let mut err: *mut c_void = std::ptr::null_mut();
    let ok = (a.search_context_replace)(
        ctx,
        &mut m_start,
        &mut m_end,
        c_rep.as_ptr(),
        replacement.len() as i32,
        &mut err,
    );
    if !err.is_null() {
        g_error_free(err);
    }
    if ok != 0 {
        gtk_text_buffer_place_cursor(buffer, &m_end);
        true
    } else {
        false
    }
}

/// Replaces all occurrences via GtkSourceSearchContext, returning the count replaced.
pub unsafe fn replace_all(ctx: *mut c_void, replacement: &str) -> u32 {
    if ctx.is_null() {
        return 0;
    }
    let (Some(a), Ok(c_rep)) = (api(), CString::new(replacement)) else {
        return 0;
    };
    let mut err: *mut c_void = std::ptr::null_mut();
    let count = (a.search_context_replace_all)(
        ctx,
        c_rep.as_ptr(),
        replacement.len() as i32,
        &mut err,
    );
    if !err.is_null() {
        g_error_free(err);
    }
    count
}
