//! Dynamic symbol loading for Debian's `libgtksourceview-4.so.0`.

use std::ffi::{c_char, c_void, CString};
use std::sync::OnceLock;

use dragon_ui::gtk_sys::{gboolean, GtkTextIter};
use dragon_common::sys::{dlopen, dlsym, RTLD_LAZY};

const RTLD_GLOBAL: i32 = 0x0100;

/// `GtkSourceSmartHomeEndType::GTK_SOURCE_SMART_HOME_END_BEFORE`
pub const SMART_HOME_END_BEFORE: i32 = 1;

pub(super) type FnInit = unsafe extern "C" fn();
pub(super) type FnBufferNew = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
pub(super) type FnViewNewWithBuf = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
pub(super) type FnViewSetBool = unsafe extern "C" fn(*mut c_void, gboolean);
pub(super) type FnViewSetU32 = unsafe extern "C" fn(*mut c_void, u32);
pub(super) type FnViewSetI32 = unsafe extern "C" fn(*mut c_void, i32);
pub(super) type FnBufAction = unsafe extern "C" fn(*mut c_void);
pub(super) type FnBufBool = unsafe extern "C" fn(*mut c_void) -> gboolean;
pub(super) type FnBufSetBool = unsafe extern "C" fn(*mut c_void, gboolean);
pub(super) type FnBufSetPtr = unsafe extern "C" fn(*mut c_void, *mut c_void);
pub(super) type FnMgrDefault = unsafe extern "C" fn() -> *mut c_void;
pub(super) type FnGuessLang =
    unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> *mut c_void;
pub(super) type FnLangGetName = unsafe extern "C" fn(*mut c_void) -> *const c_char;
pub(super) type FnGetScheme = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
pub(super) type FnSearchSettingsNew = unsafe extern "C" fn() -> *mut c_void;
pub(super) type FnSearchSetText = unsafe extern "C" fn(*mut c_void, *const c_char);
pub(super) type FnSearchSetBool = unsafe extern "C" fn(*mut c_void, gboolean);
pub(super) type FnSearchCtxNew = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
pub(super) type FnSearchCount = unsafe extern "C" fn(*mut c_void) -> i32;
pub(super) type FnSearchStep = unsafe extern "C" fn(
    *mut c_void,
    *const GtkTextIter,
    *mut GtkTextIter,
    *mut GtkTextIter,
    *mut gboolean,
) -> gboolean;
pub(super) type FnSearchReplace = unsafe extern "C" fn(
    *mut c_void,
    *mut GtkTextIter,
    *mut GtkTextIter,
    *const c_char,
    i32,
    *mut *mut c_void,
) -> gboolean;
pub(super) type FnSearchReplaceAll =
    unsafe extern "C" fn(*mut c_void, *const c_char, i32, *mut *mut c_void) -> u32;

/// Resolved function table for `libgtksourceview-4.so.0`.
pub struct GtkSourceViewApi {
    pub(super) init: Option<FnInit>,
    pub(super) buffer_new: FnBufferNew,
    pub(super) view_new_with_buffer: FnViewNewWithBuf,
    pub(super) view_set_show_line_numbers: FnViewSetBool,
    pub(super) view_set_highlight_current_line: FnViewSetBool,
    pub(super) view_set_auto_indent: FnViewSetBool,
    pub(super) view_set_tab_width: FnViewSetU32,
    pub(super) view_set_insert_spaces_instead_of_tabs: FnViewSetBool,
    pub(super) view_set_smart_backspace: Option<FnViewSetBool>,
    pub(super) view_set_smart_home_end: Option<FnViewSetI32>,
    pub(super) buffer_undo: FnBufAction,
    pub(super) buffer_redo: FnBufAction,
    pub(super) buffer_can_undo: FnBufBool,
    pub(super) buffer_can_redo: FnBufBool,
    pub(super) buffer_begin_not_undoable_action: FnBufAction,
    pub(super) buffer_end_not_undoable_action: FnBufAction,
    pub(super) buffer_set_highlight_matching_brackets: FnBufSetBool,
    pub(super) buffer_set_highlight_syntax: FnBufSetBool,
    pub(super) buffer_set_language: FnBufSetPtr,
    pub(super) buffer_set_style_scheme: FnBufSetPtr,
    pub(super) language_manager_get_default: FnMgrDefault,
    pub(super) language_manager_guess_language: FnGuessLang,
    pub(super) language_get_name: FnLangGetName,
    pub(super) style_scheme_manager_get_default: FnMgrDefault,
    pub(super) style_scheme_manager_get_scheme: FnGetScheme,
    pub(super) search_settings_new: FnSearchSettingsNew,
    pub(super) search_settings_set_search_text: FnSearchSetText,
    pub(super) search_settings_set_case_sensitive: FnSearchSetBool,
    pub(super) search_settings_set_at_word_boundaries: FnSearchSetBool,
    pub(super) search_settings_set_regex_enabled: FnSearchSetBool,
    pub(super) search_settings_set_wrap_around: FnSearchSetBool,
    pub(super) search_context_new: FnSearchCtxNew,
    pub(super) search_context_set_highlight: FnBufSetBool,
    pub(super) search_context_get_occurrences_count: FnSearchCount,
    pub(super) search_context_forward: FnSearchStep,
    pub(super) search_context_backward: FnSearchStep,
    pub(super) search_context_replace: FnSearchReplace,
    pub(super) search_context_replace_all: FnSearchReplaceAll,
}

unsafe impl Send for GtkSourceViewApi {}
unsafe impl Sync for GtkSourceViewApi {}

unsafe fn load_sym<T>(handle: *mut c_void, name: &str) -> Option<T> {
    let c_name = CString::new(name).ok()?;
    let ptr = dlsym(handle, c_name.as_ptr());
    if ptr.is_null() {
        None
    } else {
        Some(std::mem::transmute_copy(&ptr))
    }
}

fn load_gtksourceview_api() -> Option<GtkSourceViewApi> {
    let candidates = [
        "libgtksourceview-4.so.0",
        "/usr/lib/x86_64-linux-gnu/libgtksourceview-4.so.0",
        "/lib/x86_64-linux-gnu/libgtksourceview-4.so.0",
        "libgtksourceview-4.so",
    ];
    let handle = candidates.iter().find_map(|cand| {
        let c_lib = CString::new(*cand).ok()?;
        let h = unsafe { dlopen(c_lib.as_ptr(), RTLD_LAZY | RTLD_GLOBAL) };
        (!h.is_null()).then_some(h)
    })?;

    unsafe {
        Some(GtkSourceViewApi {
            init: load_sym(handle, "gtk_source_init"),
            buffer_new: load_sym(handle, "gtk_source_buffer_new")?,
            view_new_with_buffer: load_sym(handle, "gtk_source_view_new_with_buffer")?,
            view_set_show_line_numbers: load_sym(handle, "gtk_source_view_set_show_line_numbers")?,
            view_set_highlight_current_line: load_sym(
                handle,
                "gtk_source_view_set_highlight_current_line",
            )?,
            view_set_auto_indent: load_sym(handle, "gtk_source_view_set_auto_indent")?,
            view_set_tab_width: load_sym(handle, "gtk_source_view_set_tab_width")?,
            view_set_insert_spaces_instead_of_tabs: load_sym(
                handle,
                "gtk_source_view_set_insert_spaces_instead_of_tabs",
            )?,
            view_set_smart_backspace: load_sym(handle, "gtk_source_view_set_smart_backspace"),
            view_set_smart_home_end: load_sym(handle, "gtk_source_view_set_smart_home_end"),
            buffer_undo: load_sym(handle, "gtk_source_buffer_undo")?,
            buffer_redo: load_sym(handle, "gtk_source_buffer_redo")?,
            buffer_can_undo: load_sym(handle, "gtk_source_buffer_can_undo")?,
            buffer_can_redo: load_sym(handle, "gtk_source_buffer_can_redo")?,
            buffer_begin_not_undoable_action: load_sym(
                handle,
                "gtk_source_buffer_begin_not_undoable_action",
            )?,
            buffer_end_not_undoable_action: load_sym(
                handle,
                "gtk_source_buffer_end_not_undoable_action",
            )?,
            buffer_set_highlight_matching_brackets: load_sym(
                handle,
                "gtk_source_buffer_set_highlight_matching_brackets",
            )?,
            buffer_set_highlight_syntax: load_sym(handle, "gtk_source_buffer_set_highlight_syntax")?,
            buffer_set_language: load_sym(handle, "gtk_source_buffer_set_language")?,
            buffer_set_style_scheme: load_sym(handle, "gtk_source_buffer_set_style_scheme")?,
            language_manager_get_default: load_sym(
                handle,
                "gtk_source_language_manager_get_default",
            )?,
            language_manager_guess_language: load_sym(
                handle,
                "gtk_source_language_manager_guess_language",
            )?,
            language_get_name: load_sym(handle, "gtk_source_language_get_name")?,
            style_scheme_manager_get_default: load_sym(
                handle,
                "gtk_source_style_scheme_manager_get_default",
            )?,
            style_scheme_manager_get_scheme: load_sym(
                handle,
                "gtk_source_style_scheme_manager_get_scheme",
            )?,
            search_settings_new: load_sym(handle, "gtk_source_search_settings_new")?,
            search_settings_set_search_text: load_sym(
                handle,
                "gtk_source_search_settings_set_search_text",
            )?,
            search_settings_set_case_sensitive: load_sym(
                handle,
                "gtk_source_search_settings_set_case_sensitive",
            )?,
            search_settings_set_at_word_boundaries: load_sym(
                handle,
                "gtk_source_search_settings_set_at_word_boundaries",
            )?,
            search_settings_set_regex_enabled: load_sym(
                handle,
                "gtk_source_search_settings_set_regex_enabled",
            )?,
            search_settings_set_wrap_around: load_sym(
                handle,
                "gtk_source_search_settings_set_wrap_around",
            )?,
            search_context_new: load_sym(handle, "gtk_source_search_context_new")?,
            search_context_set_highlight: load_sym(
                handle,
                "gtk_source_search_context_set_highlight",
            )?,
            search_context_get_occurrences_count: load_sym(
                handle,
                "gtk_source_search_context_get_occurrences_count",
            )?,
            search_context_forward: load_sym(handle, "gtk_source_search_context_forward")?,
            search_context_backward: load_sym(handle, "gtk_source_search_context_backward")?,
            search_context_replace: load_sym(handle, "gtk_source_search_context_replace")?,
            search_context_replace_all: load_sym(handle, "gtk_source_search_context_replace_all")?,
        })
    }
}

static GSV_API: OnceLock<Option<GtkSourceViewApi>> = OnceLock::new();

/// Returns the cached `libgtksourceview-4.so.0` FFI table if loaded.
pub fn api() -> Option<&'static GtkSourceViewApi> {
    GSV_API.get_or_init(load_gtksourceview_api).as_ref()
}

/// Returns true when Debian's `libgtksourceview-4.so.0` backend is available.
pub fn is_gtksourceview_available() -> bool {
    api().is_some()
}

/// Calls `gtk_source_init()` once after `gtk_init_check()` when GtkSourceView 4 is loaded.
pub unsafe fn init_sourceview_if_available() {
    if let Some(a) = api() {
        if let Some(init_fn) = a.init {
            init_fn();
        }
    }
}
