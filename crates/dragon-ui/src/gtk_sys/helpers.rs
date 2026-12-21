//! Shared GTK/GLib convenience helpers, display detection, and signal callback shims.

use std::ffi::{c_void, CString};

use super::gdk_ffi::{
    gdk_display_get_default, gdk_display_get_default_screen, gdk_screen_get_rgba_visual,
};
use super::gtk_ffi::{
    gtk_init_check, gtk_main_quit, gtk_style_context_add_class, gtk_style_context_remove_class,
    gtk_widget_get_style_context, gtk_widget_set_visual,
};
use super::types::{gboolean, gpointer};

/// Converts a Rust string slice into a NUL-terminated [`CString`].
/// Any embedded NUL bytes are replaced with spaces so this helper never panics.
pub fn cstr(s: &str) -> CString {
    CString::new(s).unwrap_or_else(|_| CString::new(s.replace('\0', " ")).unwrap_or_default())
}

/// Escapes Pango/XML markup metacharacters (`&`, `<`, `>`, `"`, `'`).
pub fn escape_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Adds or removes a CSS class on `widget`'s GTK style context.
///
/// # Safety
/// `widget` must be either null (no-op) or a valid `GtkWidget*` pointer on the GTK main thread.
pub unsafe fn set_css_class(widget: *mut c_void, class_name: &str, active: bool) {
    if widget.is_null() {
        return;
    }
    let ctx = gtk_widget_get_style_context(widget);
    if ctx.is_null() {
        return;
    }
    if let Ok(c_cls) = CString::new(class_name) {
        if active {
            gtk_style_context_add_class(ctx, c_cls.as_ptr());
        } else {
            gtk_style_context_remove_class(ctx, c_cls.as_ptr());
        }
    }
}

/// Checks whether a graphical display server (Wayland or X11) is reachable before
/// invoking `gtk_init_check`, avoiding headless GTK warnings or aborts.
pub fn is_gui_available() -> bool {
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return false;
    }
    unsafe { gtk_init_check(std::ptr::null_mut(), std::ptr::null_mut()) != 0 }
}

/// Enables an RGBA visual on a top-level GTK3 window so rounded 12px CSD corners
/// composite smoothly without opaque corner artifacts.
///
/// # Safety
/// `window` must be either null or a valid, non-dangling `GtkWidget*` top-level window pointer
/// obtained from GTK3 on the active GTK main thread.
pub unsafe fn set_window_rgba_visual(window: *mut c_void) {
    if window.is_null() {
        return;
    }
    let display = gdk_display_get_default();
    if display.is_null() {
        return;
    }
    let screen = gdk_display_get_default_screen(display);
    if screen.is_null() {
        return;
    }
    let visual = gdk_screen_get_rgba_visual(screen);
    if !visual.is_null() {
        gtk_widget_set_visual(window, visual);
    }
}

/// Transmutes a 2-argument C callback pointer into a generic GCallback pointer.
///
/// # Safety
/// The caller must guarantee the callback signature matches the GTK signal's C ABI.
pub unsafe fn to_g_callback(
    f: unsafe extern "C" fn(*mut c_void, *mut c_void),
) -> unsafe extern "C" fn() {
    std::mem::transmute(f)
}

/// Transmutes a 3-argument C callback pointer into a generic GCallback pointer.
///
/// # Safety
/// Used for GObject property notification signals such as `notify::active`.
pub unsafe fn to_g_callback_3(
    f: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void),
) -> unsafe extern "C" fn() {
    std::mem::transmute(f)
}

/// Transmutes a GtkSwitch `state-set` C callback pointer into a generic GCallback.
///
/// # Safety
/// Matches the `(GtkSwitch*, gboolean, gpointer) -> gboolean` C ABI signature.
pub unsafe fn to_g_callback_switch(
    f: unsafe extern "C" fn(*mut c_void, gboolean, gpointer) -> gboolean,
) -> unsafe extern "C" fn() {
    std::mem::transmute(f)
}

/// Transmutes a 3-argument GTK `draw` or event callback returning `gboolean`.
///
/// # Safety
/// Matches `(GtkWidget*, cairo_t* | GdkEvent*, gpointer) -> gboolean` C ABI signature.
pub unsafe fn to_g_callback_draw(
    f: unsafe extern "C" fn(*mut c_void, *mut c_void, gpointer) -> gboolean,
) -> unsafe extern "C" fn() {
    std::mem::transmute(f)
}

/// Standard C signal callback terminating the GTK main event loop when a window closes.
///
/// # Safety
/// Invoked by GTK upon receipt of a top-level window `"destroy"` signal.
pub unsafe extern "C" fn on_window_destroy(_w: *mut c_void, _data: *mut c_void) {
    gtk_main_quit();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cstr_normal_and_embedded_nul() {
        assert_eq!(cstr("BesOS").to_str().unwrap(), "BesOS");
        assert_eq!(cstr("").to_str().unwrap(), "");
        assert_eq!(cstr("hello\0world").to_str().unwrap(), "hello world");
    }

    #[test]
    fn test_escape_markup_all_entities() {
        assert_eq!(
            escape_markup("<b>A & B</b> \"hi\" 'ok'"),
            "&lt;b&gt;A &amp; B&lt;/b&gt; &quot;hi&quot; &apos;ok&apos;"
        );
        assert_eq!(escape_markup("plain text 123"), "plain text 123");
    }

    #[test]
    fn test_set_css_class_null_widget_is_noop() {
        unsafe {
            set_css_class(std::ptr::null_mut(), "active", true);
            set_css_class(std::ptr::null_mut(), "active", false);
        }
    }
}
