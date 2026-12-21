//! Shared GTK3 application state, singleton accessor, and common widget helpers.

use std::ffi::{c_void, CStr};
use std::path::PathBuf;
use std::ptr::addr_of_mut;
use std::time::Instant;

use dragon_ui::gtk_sys::{
    cstr, g_object_unref, g_signal_connect_data, gboolean, gtk_button_set_label,
    gtk_label_set_text, gtk_notebook_set_current_page, set_css_class, to_g_callback,
    to_g_callback_draw,
};

use crate::avi::{MjpegAviReader, MjpegAviWriter};
use crate::gallery::{MediaEntry, MediaKind};
use crate::v4l2::{CameraControl, CameraDevice, CameraStream, Resolution};

use super::camera_ctrl::{start_selected_camera_stream, stop_camera_stream};
use super::gallery_view::{refresh_gallery_list, stop_video_playback};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CaptureMode {
    Photo,
    Video,
}

pub(super) struct CtrlWidgetRef {
    pub(super) ctrl: CameraControl,
    pub(super) widget: *mut c_void,
    pub(super) lbl_val: *mut c_void,
}

pub(super) struct CameraGuiState {
    pub(super) window_open: bool,
    pub(super) updating_ui: bool,
    pub(super) active_tab: i32, // 0 = Camera, 1 = Gallery

    pub(super) notebook: *mut c_void,
    pub(super) btn_tab_cam: *mut c_void,
    pub(super) btn_tab_browse: *mut c_void,
    pub(super) lbl_top_status: *mut c_void,

    pub(super) cameras: Vec<CameraDevice>,
    pub(super) selected_cam_idx: usize,
    pub(super) selected_res: Resolution,
    pub(super) selected_pixfmt: Option<u32>,
    pub(super) format_options: Vec<Option<u32>>,
    pub(super) last_shown_format: Option<String>,
    pub(super) stream: Option<CameraStream>,
    pub(super) capture_mode: CaptureMode,
    pub(super) mirror_enabled: bool,
    pub(super) grid_enabled: bool,
    pub(super) controls_visible: bool,
    pub(super) last_frame_seq: u64,
    pub(super) display_w: u32,
    pub(super) display_h: u32,
    pub(super) display_rgb: Vec<u8>,
    pub(super) display_pixbuf: *mut c_void,
    pub(super) shutter_flash_until: Option<Instant>,
    pub(super) recorder: Option<MjpegAviWriter>,
    pub(super) last_saved_path: Option<PathBuf>,
    pub(super) last_hotplug_check: Instant,
    pub(super) last_device_sig: String,
    pub(super) no_camera_hint: String,

    pub(super) combo_cam: *mut c_void,
    pub(super) combo_res: *mut c_void,
    pub(super) combo_fmt: *mut c_void,
    pub(super) viewfinder_area: *mut c_void,
    pub(super) controls_panel: *mut c_void,
    pub(super) controls_inner: *mut c_void,
    pub(super) ctrl_refs: Vec<CtrlWidgetRef>,
    pub(super) btn_mode_photo: *mut c_void,
    pub(super) btn_mode_video: *mut c_void,
    pub(super) btn_capture: *mut c_void,
    pub(super) btn_open_last: *mut c_void,
    pub(super) lbl_cam_feedback: *mut c_void,
    pub(super) lbl_driver_info: *mut c_void,

    pub(super) browse_dir: PathBuf,
    pub(super) browse_filter: String,
    pub(super) browse_entries: Vec<MediaEntry>,
    pub(super) selected_entry_idx: Option<usize>,
    pub(super) preview_base_pixbuf: *mut c_void,
    pub(super) preview_zoom: f64,
    pub(super) preview_rotation_deg: i32,
    pub(super) preview_dims: Option<(i32, i32)>,

    pub(super) video_reader: Option<MjpegAviReader>,
    pub(super) video_playing: bool,
    pub(super) video_loop: bool,
    pub(super) video_frame_idx: usize,
    pub(super) video_play_started_at: Option<Instant>,
    pub(super) video_play_start_frame: usize,
    pub(super) video_error: Option<String>,

    pub(super) lbl_browse_path: *mut c_void,
    pub(super) entry_search: *mut c_void,
    pub(super) list_wrap: *mut c_void,
    pub(super) list_box: *mut c_void,
    pub(super) preview_area: *mut c_void,
    pub(super) video_bar: *mut c_void,
    pub(super) btn_vid_play: *mut c_void,
    pub(super) scale_vid_seek: *mut c_void,
    pub(super) lbl_vid_time: *mut c_void,
    pub(super) lbl_preview_meta: *mut c_void,
    pub(super) btn_prev: *mut c_void,
    pub(super) btn_next: *mut c_void,
    pub(super) btn_set_wp: *mut c_void,
    pub(super) btn_delete: *mut c_void,
}

static mut CAM_GUI: Option<Box<CameraGuiState>> = None;

pub(super) unsafe fn set_gui_state(state: Option<Box<CameraGuiState>>) {
    *addr_of_mut!(CAM_GUI) = state;
}

pub(super) unsafe fn gui_mut() -> Option<&'static mut CameraGuiState> {
    (*addr_of_mut!(CAM_GUI)).as_deref_mut()
}

pub(super) unsafe fn set_lbl(w: *mut c_void, txt: &str) {
    if !w.is_null() {
        gtk_label_set_text(w, cstr(txt).as_ptr());
    }
}

pub(super) unsafe fn set_btn_txt(w: *mut c_void, txt: &str) {
    if !w.is_null() {
        gtk_button_set_label(w, cstr(txt).as_ptr());
    }
}

pub(super) unsafe fn connect_signal(
    widget: *mut c_void,
    signal: &CStr,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
    data: *mut c_void,
) {
    g_signal_connect_data(
        widget,
        signal.as_ptr(),
        Some(to_g_callback(cb)),
        data,
        None,
        0,
    );
}

pub(super) unsafe fn connect_draw_signal(
    widget: *mut c_void,
    signal: &CStr,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> gboolean,
    data: *mut c_void,
) {
    g_signal_connect_data(
        widget,
        signal.as_ptr(),
        Some(to_g_callback_draw(cb)),
        data,
        None,
        0,
    );
}

pub(super) unsafe fn clear_display_pixbuf(ui: &mut CameraGuiState) {
    if !ui.display_pixbuf.is_null() {
        g_object_unref(ui.display_pixbuf);
        ui.display_pixbuf = std::ptr::null_mut();
    }
    ui.display_rgb.clear();
    ui.display_w = 0;
    ui.display_h = 0;
}

pub(super) unsafe fn clear_preview_pixbuf(ui: &mut CameraGuiState) {
    if !ui.preview_base_pixbuf.is_null() {
        g_object_unref(ui.preview_base_pixbuf);
        ui.preview_base_pixbuf = std::ptr::null_mut();
    }
    ui.preview_dims = None;
}

pub(super) fn format_media_time(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    format!("{:02}:{:02}", total / 60, total % 60)
}

pub(super) unsafe fn update_top_status(ui: &CameraGuiState) {
    if let Some(ref rec) = ui.recorder {
        let s = rec.elapsed_secs();
        set_lbl(
            ui.lbl_top_status,
            &format!(
                "● Recording {:02}:{:02} ({} frames)",
                s / 60,
                s % 60,
                rec.frame_count()
            ),
        );
    } else if ui.active_tab == 0 {
        let n = ui.cameras.len();
        if n == 0 {
            set_lbl(ui.lbl_top_status, "No webcam connected · Gallery ready");
        } else {
            set_lbl(
                ui.lbl_top_status,
                &format!(
                    "{} camera{} ready · {}",
                    n,
                    if n == 1 { "" } else { "s" },
                    ui.selected_res.label()
                ),
            );
        }
    } else {
        let media_n = ui
            .browse_entries
            .iter()
            .filter(|e| e.kind != MediaKind::Directory)
            .count();
        set_lbl(
            ui.lbl_top_status,
            &format!(
                "Gallery · {} item{} in {}",
                media_n,
                if media_n == 1 { "" } else { "s" },
                ui.browse_dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("/")
            ),
        );
    }
}

pub(super) unsafe fn switch_tab(ui: &mut CameraGuiState, tab: i32) {
    ui.active_tab = tab;
    gtk_notebook_set_current_page(ui.notebook, tab);
    set_css_class(ui.btn_tab_cam, "accent-btn", tab == 0);
    set_css_class(ui.btn_tab_browse, "accent-btn", tab == 1);

    if tab == 0 {
        stop_video_playback(ui);
        start_selected_camera_stream(ui);
    } else {
        // Stop camera capture so the hardware privacy LED turns off while browsing media.
        stop_camera_stream(ui);
        refresh_gallery_list(ui, None, false);
    }
    update_top_status(ui);
}
