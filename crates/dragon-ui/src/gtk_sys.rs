//! Direct C-ABI foreign function bindings to GTK 3, GDK 3, GdkPixbuf, Cairo,
//! GObject, and GLib, plus BesOS theme synchronization, icon loading, and
//! widget helpers.
//!
//! Direct FFI avoids the transitive crate graph of `gtk-rs` so native BesOS
//! applets compile quickly and stay small while linking against standard system
//! shared libraries (`libgtk-3.so.0`, `libgdk-3.so.0`, `libgdk_pixbuf-2.0.so.0`,
//! `libgobject-2.0.so.0`, `libglib-2.0.so.0`, `libcairo.so.2`).
//!
//! Ownership & Lifetime Conventions:
//! - GTK manages widget hierarchies via reference counting; destroying a
//!   top-level window unparents and frees its child subtree.
//! - Input strings are marshaled as NUL-terminated `CString` buffers; GTK
//!   copies string arguments internally where needed.

#![allow(dead_code, non_camel_case_types)]

pub mod gdk_ffi;
pub mod glib_ffi;
pub mod gtk_ffi;
pub mod helpers;
pub mod icons;
pub mod theme_sync;
pub mod types;

pub use gdk_ffi::*;
pub use glib_ffi::*;
pub use gtk_ffi::*;
pub use helpers::*;
pub use icons::*;
pub use theme_sync::*;
pub use types::*;
