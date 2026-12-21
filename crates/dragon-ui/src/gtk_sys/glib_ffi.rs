//! Direct C-ABI bindings for `libglib-2.0.so.0` and `libgobject-2.0.so.0`.

use std::ffi::{c_char, c_void};

use super::types::{gboolean, gulong, GList};

#[link(name = ":libglib-2.0.so.0")]
extern "C" {
    /// Sets the GLib program name (propagated as Wayland `xdg_toplevel.app_id` by GTK3).
    pub fn g_set_prgname(prgname: *const c_char);

    /// Frees a `GError*` returned by GLib/GTK APIs.
    pub fn g_error_free(error: *mut c_void);

    /// Frees a `GList` container allocated by GLib/GTK without unreffing element data.
    pub fn g_list_free(list: *mut GList);

    /// Deallocates memory returned by GLib C APIs (e.g. text buffer or combo box strings).
    pub fn g_free(mem: *mut c_void);

    /// Registers a periodic timer callback on the GLib main loop.
    pub fn g_timeout_add(
        interval_ms: u32,
        function: Option<unsafe extern "C" fn(*mut c_void) -> gboolean>,
        data: *mut c_void,
    ) -> u32;

    /// Removes a previously registered GLib event source (such as a `g_timeout_add` timer).
    pub fn g_source_remove(tag: u32) -> gboolean;

    /// Schedules a one-shot idle callback onto the GLib main loop (thread-safe across workers).
    pub fn g_idle_add(
        function: Option<unsafe extern "C" fn(*mut c_void) -> gboolean>,
        data: *mut c_void,
    ) -> u32;
}

#[link(name = ":libgobject-2.0.so.0")]
extern "C" {
    /// Increments a GObject reference count (required before reparenting via `gtk_container_remove`).
    pub fn g_object_ref(object: *mut c_void) -> *mut c_void;

    pub fn g_object_unref(object: *mut c_void);

    /// Sets one or more GObject properties (NULL-terminated variadic list).
    pub fn g_object_set(object: *mut c_void, first_property_name: *const c_char, ...);

    pub fn g_signal_connect_data(
        instance: *mut c_void,
        detailed_signal: *const c_char,
        c_handler: Option<unsafe extern "C" fn()>,
        data: *mut c_void,
        destroy_data: Option<unsafe extern "C" fn()>,
        connect_flags: i32,
    ) -> gulong;
}
