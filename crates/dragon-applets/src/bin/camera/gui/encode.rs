//! RGB24 frame encoding (JPEG in-memory for MJPEG AVI recording, PNG/JPEG to disk) via GdkPixbuf.

use std::ffi::{c_char, c_void, CString};
use std::fs;
use std::path::Path;

use dragon_ui::gtk_sys::{
    cstr, g_free, g_object_unref, gdk_pixbuf_new_from_data, gdk_pixbuf_save_to_bufferv,
    gdk_pixbuf_savev,
};

pub(super) const GDK_COLORSPACE_RGB: i32 = 0;
pub(super) const GDK_INTERP_BILINEAR: i32 = 2;

/// Wraps an RGB24 byte slice in a non-owning `GdkPixbuf`.
///
/// # Safety
/// The returned `GdkPixbuf` borrows `rgb`'s backing memory; callers must `g_object_unref`
/// it before `rgb` is dropped or mutated.
unsafe fn new_rgb24_pixbuf(rgb: &[u8], width: u32, height: u32) -> *mut c_void {
    if width == 0 || height == 0 || rgb.len() < (width * height * 3) as usize {
        return std::ptr::null_mut();
    }
    gdk_pixbuf_new_from_data(
        rgb.as_ptr(),
        GDK_COLORSPACE_RGB,
        0,
        8,
        width as i32,
        height as i32,
        (width * 3) as i32,
        None,
        std::ptr::null_mut(),
    )
}

/// Encodes an RGB24 frame into JPEG bytes via `gdk_pixbuf_save_to_bufferv` (for MJPEG AVI recording).
pub fn encode_rgb24_to_jpeg(rgb: &[u8], width: u32, height: u32, quality: &str) -> Option<Vec<u8>> {
    unsafe {
        let pb = new_rgb24_pixbuf(rgb, width, height);
        if pb.is_null() {
            return None;
        }
        let c_qval = cstr(quality);
        let mut keys = [c"quality".as_ptr() as *mut c_char, std::ptr::null_mut()];
        let mut vals = [c_qval.as_ptr() as *mut c_char, std::ptr::null_mut()];
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let ok = gdk_pixbuf_save_to_bufferv(
            pb,
            &mut out_ptr,
            &mut out_len,
            c"jpeg".as_ptr(),
            keys.as_mut_ptr(),
            vals.as_mut_ptr(),
            std::ptr::null_mut(),
        );
        g_object_unref(pb);
        if ok == 0 || out_ptr.is_null() || out_len == 0 {
            if !out_ptr.is_null() {
                g_free(out_ptr as *mut c_void);
            }
            return None;
        }
        let bytes = std::slice::from_raw_parts(out_ptr, out_len).to_vec();
        g_free(out_ptr as *mut c_void);
        Some(bytes)
    }
}

/// Saves an RGB24 frame to disk as PNG (or JPEG if `.jpg`/`.jpeg` extension).
pub fn save_rgb24_image_file(
    rgb: &[u8],
    width: u32,
    height: u32,
    dest: &Path,
) -> Result<(), String> {
    if width == 0 || height == 0 || rgb.len() < (width * height * 3) as usize {
        return Err("Empty camera frame".to_string());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create directory: {}", e))?;
    }
    let is_jpg = dest
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    let c_path = CString::new(dest.to_string_lossy().as_ref())
        .map_err(|_| "Invalid output filename".to_string())?;

    unsafe {
        let pb = new_rgb24_pixbuf(rgb, width, height);
        if pb.is_null() {
            return Err("Could not allocate image buffer".to_string());
        }
        let ok = if is_jpg {
            let mut keys = [c"quality".as_ptr() as *mut c_char, std::ptr::null_mut()];
            let mut vals = [c"92".as_ptr() as *mut c_char, std::ptr::null_mut()];
            gdk_pixbuf_savev(
                pb,
                c_path.as_ptr(),
                c"jpeg".as_ptr(),
                keys.as_mut_ptr(),
                vals.as_mut_ptr(),
                std::ptr::null_mut(),
            )
        } else {
            gdk_pixbuf_savev(
                pb,
                c_path.as_ptr(),
                c"png".as_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        g_object_unref(pb);
        if ok != 0 {
            Ok(())
        } else {
            Err(format!("Failed to write image to {}", dest.display()))
        }
    }
}
