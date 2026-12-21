//! C-ABI typedefs, enum constants, and minimal struct mirrors for GLib, GDK,
//! GTK 3, Pango, and Cairo.

use std::ffi::c_void;

pub type gboolean = i32;
pub type gpointer = *mut c_void;
pub type gulong = u64;

/// Minimal C-ABI representation of GLib's doubly-linked list node (`GList`).
#[repr(C)]
pub struct GList {
    pub data: *mut c_void,
    pub next: *mut GList,
    pub prev: *mut GList,
}

/// Opaque C-ABI buffer holding a GTK3 `GtkTextIter` (80 bytes on x86_64; padded to 128 bytes).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GtkTextIter {
    _opaque: [u64; 16],
}

/// Minimal C-ABI mirror of GDK keyboard event leading fields (`GdkEventKey`).
#[repr(C)]
pub struct GdkEventKey {
    pub event_type: i32,
    pub window: *mut c_void,
    pub send_event: i8,
    pub time: u32,
    pub state: u32,
    pub keyval: u32,
}

/// Minimal C-ABI mirror of GDK pointer button event leading fields (`GdkEventButton`).
#[repr(C)]
pub struct GdkEventButton {
    pub event_type: i32,
    pub window: *mut c_void,
    pub send_event: i8,
    pub time: u32,
    pub x: f64,
    pub y: f64,
    pub axes: *mut f64,
    pub state: u32,
    pub button: u32,
}

/// Minimal C-ABI mirror of GDK motion event leading fields (`GdkEventMotion`).
#[repr(C)]
pub struct GdkEventMotion {
    pub event_type: i32,
    pub window: *mut c_void,
    pub send_event: i8,
    pub time: u32,
    pub x: f64,
    pub y: f64,
}

/// Minimal C-ABI mirror of GDK crossing event leading fields (`GdkEventCrossing`).
#[repr(C)]
pub struct GdkEventCrossing {
    pub event_type: i32,
    pub window: *mut c_void,
    pub send_event: i8,
    pub subwindow: *mut c_void,
    pub time: u32,
    pub x: f64,
    pub y: f64,
}

/// Minimal C-ABI mirror of `cairo_text_extents_t`.
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct CairoTextExtents {
    pub x_bearing: f64,
    pub y_bearing: f64,
    pub width: f64,
    pub height: f64,
    pub x_advance: f64,
    pub y_advance: f64,
}

pub const GTK_WINDOW_TOPLEVEL: i32 = 0;
pub const GTK_ORIENTATION_HORIZONTAL: i32 = 0;
pub const GTK_ORIENTATION_VERTICAL: i32 = 1;
pub const GTK_WIN_POS_CENTER: i32 = 1;
pub const GTK_WIN_POS_CENTER_ON_PARENT: i32 = 4;

pub const GTK_STYLE_PROVIDER_PRIORITY_APPLICATION: u32 = 600;
pub const GTK_STYLE_PROVIDER_PRIORITY_USER: u32 = 800;

pub const GTK_ALIGN_FILL: i32 = 0;
pub const GTK_ALIGN_START: i32 = 1;
pub const GTK_ALIGN_END: i32 = 2;
pub const GTK_ALIGN_CENTER: i32 = 3;

pub const GTK_POLICY_AUTOMATIC: i32 = 1;
pub const GTK_POLICY_NEVER: i32 = 2;
pub const GTK_JUSTIFY_CENTER: i32 = 2;

pub const PANGO_ELLIPSIZE_START: i32 = 1;
pub const PANGO_ELLIPSIZE_END: i32 = 3;

pub const GTK_WRAP_NONE: i32 = 0;
pub const GTK_WRAP_CHAR: i32 = 1;
pub const GTK_WRAP_WORD: i32 = 2;
pub const GTK_WRAP_WORD_CHAR: i32 = 3;

pub const GTK_FILE_CHOOSER_ACTION_OPEN: i32 = 0;
pub const GTK_FILE_CHOOSER_ACTION_SAVE: i32 = 1;
pub const GTK_RESPONSE_ACCEPT: i32 = -3;
pub const GTK_RESPONSE_OK: i32 = -5;
pub const GTK_RESPONSE_CANCEL: i32 = -6;

pub const GDK_SHIFT_MASK: u32 = 1 << 0;
pub const GDK_CONTROL_MASK: u32 = 1 << 2;
pub const GDK_MOD1_MASK: u32 = 1 << 3;
pub const GDK_POINTER_MOTION_MASK: i32 = 1 << 2;
pub const GDK_BUTTON_PRESS_MASK: i32 = 1 << 8;
pub const GDK_ENTER_NOTIFY_MASK: i32 = 1 << 12;
pub const GDK_LEAVE_NOTIFY_MASK: i32 = 1 << 13;
pub const GDK_KEY_SPACE: u32 = 0x0020;
pub const GDK_KEY_ESCAPE: u32 = 0xff1b;

pub const CAIRO_LINE_CAP_ROUND: i32 = 1;
pub const CAIRO_LINE_JOIN_ROUND: i32 = 1;
