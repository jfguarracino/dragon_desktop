//! Scaled icon and recolored SVG pixbuf loading helpers for GTK3 widgets.

use std::ffi::{c_void, CString};
use std::path::Path;

use dragon_common::accent::{
    color_swatch_svg, is_system_accent_svg, load_active_system_accent, recolor_system_svg_bytes,
    AccentColor,
};
use dragon_common::icon_color::{
    is_recolorable_icon_stem, load_aronnax_icon_color, load_recolored_svg_bytes_for_stem,
    AronnaxIconColor,
};

use super::gdk_ffi::{
    gdk_pixbuf_loader_close, gdk_pixbuf_loader_get_pixbuf, gdk_pixbuf_loader_new_with_type,
    gdk_pixbuf_loader_set_size, gdk_pixbuf_loader_write, gdk_pixbuf_new_from_file_at_scale,
};
use super::glib_ffi::{g_object_ref, g_object_unref};
use super::gtk_ffi::{gtk_image_new_from_pixbuf, gtk_image_set_from_pixbuf};

/// Rasterizes raw in-memory SVG bytes into a retained `GdkPixbuf*` scaled to `width_px × height_px`.
pub fn load_svg_bytes_as_pixbuf_size(
    svg_bytes: &[u8],
    width_px: i32,
    height_px: i32,
) -> *mut c_void {
    let mut result_pb = std::ptr::null_mut();
    unsafe {
        let loader = gdk_pixbuf_loader_new_with_type(c"svg".as_ptr(), std::ptr::null_mut());
        if !loader.is_null() {
            gdk_pixbuf_loader_set_size(loader, width_px.max(1), height_px.max(1));
            let wrote = gdk_pixbuf_loader_write(
                loader,
                svg_bytes.as_ptr(),
                svg_bytes.len(),
                std::ptr::null_mut(),
            );
            let closed = gdk_pixbuf_loader_close(loader, std::ptr::null_mut());
            if wrote != 0 && closed != 0 {
                let pb = gdk_pixbuf_loader_get_pixbuf(loader);
                if !pb.is_null() {
                    g_object_ref(pb);
                    result_pb = pb;
                }
            }
            g_object_unref(loader);
        }
    }
    result_pb
}

/// Rasterizes raw in-memory SVG bytes into a retained `GdkPixbuf*` scaled to `size_px × size_px`.
pub fn load_svg_bytes_as_pixbuf(svg_bytes: &[u8], size_px: i32) -> *mut c_void {
    load_svg_bytes_as_pixbuf_size(svg_bytes, size_px, size_px)
}

/// Creates a crisp circular gradient `GtkImage*` swatch for `accent` in the requested theme mode.
pub fn create_accent_swatch_image(
    accent: AccentColor,
    is_dark: bool,
    size_px: i32,
    selected: bool,
) -> *mut c_void {
    let svg = color_swatch_svg(accent, is_dark, selected);
    let pb = load_svg_bytes_as_pixbuf(svg.as_bytes(), size_px);
    unsafe {
        if !pb.is_null() {
            let img = gtk_image_new_from_pixbuf(pb);
            g_object_unref(pb);
            img
        } else {
            super::gtk_ffi::gtk_image_new()
        }
    }
}

/// Updates an existing `GtkImage*` swatch widget for `accent` in the requested theme mode.
///
/// # Safety
/// If non-null, `image` must be a valid `GtkImage*` pointer on the active GTK main thread.
pub unsafe fn refresh_accent_swatch_image(
    image: *mut c_void,
    accent: AccentColor,
    is_dark: bool,
    size_px: i32,
    selected: bool,
) {
    if image.is_null() {
        return;
    }
    let svg = color_swatch_svg(accent, is_dark, selected);
    let pb = load_svg_bytes_as_pixbuf(svg.as_bytes(), size_px);
    if !pb.is_null() {
        gtk_image_set_from_pixbuf(image, pb);
        g_object_unref(pb);
    }
}

/// Rasterizes an SVG icon (resolved & recolored via `dragon_common::icon_color`)
/// into a retained `GdkPixbuf*` scaled to `size_px × size_px`.
pub fn load_scaled_pixbuf_for_icon_color(
    stem: &str,
    size_px: i32,
    color: AronnaxIconColor,
) -> *mut c_void {
    let Some(svg_bytes) = load_recolored_svg_bytes_for_stem(stem, color) else {
        return std::ptr::null_mut();
    };
    let final_bytes = if color == AronnaxIconColor::Default {
        let (sys_accent, is_dark) = load_active_system_accent();
        recolor_system_svg_bytes(&svg_bytes, sys_accent, is_dark).into_owned()
    } else {
        svg_bytes
    };
    load_svg_bytes_as_pixbuf(&final_bytes, size_px)
}

/// Creates a `GtkImage` scaled to `size_px` using an explicit Aronnax/BesOS icon color palette.
pub fn load_recolored_icon_widget_for_color(
    stem: &str,
    size_px: i32,
    color: AronnaxIconColor,
) -> Option<*mut c_void> {
    let pb = load_scaled_pixbuf_for_icon_color(stem, size_px, color);
    if pb.is_null() {
        return None;
    }
    unsafe {
        let img = gtk_image_new_from_pixbuf(pb);
        g_object_unref(pb);
        Some(img)
    }
}

/// Updates an existing `GtkImage` widget with a recolored icon for `color`.
///
/// # Safety
/// If non-null, `image` must be a valid `GtkImage*` pointer on the active GTK main thread.
pub unsafe fn refresh_icon_widget_for_color(
    image: *mut c_void,
    stem: &str,
    size_px: i32,
    color: AronnaxIconColor,
) {
    if image.is_null() {
        return;
    }
    let pb = load_scaled_pixbuf_for_icon_color(stem, size_px, color);
    if !pb.is_null() {
        gtk_image_set_from_pixbuf(image, pb);
        g_object_unref(pb);
    }
}

/// Loads a `GtkImage` scaled from the first existing SVG/PNG candidate across standard
/// BesOS icon paths, applying the user's configured folder & Aronnax icon color when applicable.
pub fn load_scaled_icon_widget(candidates: &[&str], size_px: i32) -> Option<*mut c_void> {
    let icon_color = load_aronnax_icon_color();
    let mut search_dirs: Vec<String> = dragon_common::paths::icon_search_dirs()
        .into_iter()
        .map(|d| d.to_string_lossy().into_owned())
        .collect();
    search_dirs.extend(
        [
            "/usr/share/icons/BesOS/scalable/places",
            "/usr/share/icons/BesOS/scalable/apps",
            "/usr/share/icons/hicolor/scalable/apps",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons"),
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../themes/BesOS-icons/scalable/places"
            ),
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/backgrounds"),
        ]
        .into_iter()
        .map(String::from),
    );

    for name in candidates {
        if is_recolorable_icon_stem(name) {
            if let Some(img) = load_recolored_icon_widget_for_color(name, size_px, icon_color) {
                return Some(img);
            }
        }
        let candidate_paths: Vec<String> = if name.starts_with('/') {
            vec![(*name).to_string()]
        } else {
            search_dirs
                .iter()
                .map(|dir| format!("{dir}/{name}"))
                .collect()
        };
        for full_path in candidate_paths {
            if !Path::new(&full_path).exists() {
                continue;
            }
            let (sys_accent, is_dark) = load_active_system_accent();
            if sys_accent != AccentColor::Teal
                && full_path.to_ascii_lowercase().ends_with(".svg")
                && is_system_accent_svg(&full_path)
            {
                if let Ok(raw) = std::fs::read(&full_path) {
                    let recolored = recolor_system_svg_bytes(&raw, sys_accent, is_dark);
                    let pb = load_svg_bytes_as_pixbuf(&recolored, size_px);
                    if !pb.is_null() {
                        unsafe {
                            let img = gtk_image_new_from_pixbuf(pb);
                            g_object_unref(pb);
                            return Some(img);
                        }
                    }
                }
            }
            if let Ok(c_path) = CString::new(full_path) {
                unsafe {
                    let pb = gdk_pixbuf_new_from_file_at_scale(
                        c_path.as_ptr(),
                        size_px,
                        size_px,
                        1,
                        std::ptr::null_mut(),
                    );
                    if !pb.is_null() {
                        let img = gtk_image_new_from_pixbuf(pb);
                        g_object_unref(pb);
                        return Some(img);
                    }
                }
            }
        }
    }
    None
}
