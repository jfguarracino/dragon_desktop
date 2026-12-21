//! GTK3 signal handlers for window lifecycle, top bar, camera selection, capture, and V4L2 controls.

use std::ffi::c_void;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use dragon_ui::gtk_sys::*;

use crate::avi::MjpegAviWriter;
use crate::gallery::{default_photo_dir, default_video_dir, is_video_path};
use crate::v4l2::set_device_control;

use super::camera_ctrl::{
    populate_format_combo, populate_resolution_combo, rebuild_hardware_controls,
    refresh_cameras_ui, start_selected_camera_stream, stop_camera_stream, stop_recording_if_active,
    update_capture_buttons,
};
use super::encode::{encode_rgb24_to_jpeg, save_rgb24_image_file};
use super::gallery_view::{refresh_gallery_list, stop_video_playback, toggle_video_play_pause};
use super::state::{
    clear_preview_pixbuf, gui_mut, set_lbl, switch_tab, update_top_status, CaptureMode,
};

/// Custom destroy handler that stops camera capture & releases pixbufs before exiting GTK.
pub(super) unsafe extern "C" fn on_camera_window_destroy(w: *mut c_void, d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        ui.window_open = false;
        stop_camera_stream(ui);
        stop_video_playback(ui);
        clear_preview_pixbuf(ui);
    }
    on_window_destroy(w, d);
}

pub(super) unsafe extern "C" fn on_window_key_press(
    _w: *mut c_void,
    event: *mut c_void,
    _d: *mut c_void,
) -> gboolean {
    if event.is_null() {
        return 0;
    }
    let Some(ui) = gui_mut() else { return 0 };
    if ui.active_tab == 1 && ui.video_reader.is_some() {
        let ev = &*(event as *const GdkEventKey);
        if ev.keyval == GDK_KEY_SPACE && gtk_widget_has_focus(ui.entry_search) == 0 {
            toggle_video_play_pause(ui);
            return 1;
        }
    }
    0
}

pub(super) unsafe extern "C" fn on_preview_button_press(
    _w: *mut c_void,
    _event: *mut c_void,
    _d: *mut c_void,
) -> gboolean {
    if let Some(ui) = gui_mut() {
        if ui.active_tab == 1 && ui.video_reader.is_some() {
            toggle_video_play_pause(ui);
            return 1;
        }
    }
    0
}

pub(super) unsafe extern "C" fn on_tab_cam_clicked(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        switch_tab(ui, 0);
    }
}

pub(super) unsafe extern "C" fn on_tab_browse_clicked(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        switch_tab(ui, 1);
    }
}

pub(super) unsafe extern "C" fn on_refresh_clicked(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        if ui.active_tab == 0 {
            refresh_cameras_ui(ui);
        } else {
            refresh_gallery_list(ui, None, false);
        }
    }
}

pub(super) unsafe extern "C" fn on_controls_toggle_clicked(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        ui.controls_visible = !ui.controls_visible;
        gtk_widget_set_visible(ui.controls_panel, i32::from(ui.controls_visible));
    }
}

pub(super) unsafe extern "C" fn on_cam_changed(combo: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let idx = gtk_combo_box_get_active(combo);
    if idx >= 0 && (idx as usize) < ui.cameras.len() {
        ui.selected_cam_idx = idx as usize;
        ui.selected_res = ui.cameras[ui.selected_cam_idx].preferred_resolution();
        ui.selected_pixfmt = None;
        ui.updating_ui = true;
        populate_resolution_combo(ui);
        populate_format_combo(ui);
        rebuild_hardware_controls(ui);
        ui.updating_ui = false;
        start_selected_camera_stream(ui);
        update_top_status(ui);
    }
}

pub(super) unsafe extern "C" fn on_res_changed(combo: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let idx = gtk_combo_box_get_active(combo);
    if let Some(cam) = ui.cameras.get(ui.selected_cam_idx) {
        if idx >= 0 {
            if let Some(&res) = cam.resolutions.get(idx as usize) {
                ui.selected_res = res;
                start_selected_camera_stream(ui);
                update_top_status(ui);
            }
        }
    }
}

pub(super) unsafe extern "C" fn on_fmt_changed(combo: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let idx = gtk_combo_box_get_active(combo);
    if idx >= 0 {
        if let Some(&fmt_opt) = ui.format_options.get(idx as usize) {
            ui.selected_pixfmt = fmt_opt;
            start_selected_camera_stream(ui);
        }
    }
}

pub(super) unsafe extern "C" fn on_mirror_toggled(chk: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        ui.mirror_enabled = gtk_toggle_button_get_active(chk) != 0;
        if let Some(ref st) = ui.stream {
            st.mirror.store(ui.mirror_enabled, Ordering::Relaxed);
        }
    }
}

pub(super) unsafe extern "C" fn on_grid_toggled(chk: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        ui.grid_enabled = gtk_toggle_button_get_active(chk) != 0;
        gtk_widget_queue_draw(ui.viewfinder_area);
    }
}

pub(super) unsafe extern "C" fn on_mode_photo_clicked(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        if ui.recorder.is_none() {
            ui.capture_mode = CaptureMode::Photo;
            update_capture_buttons(ui);
        }
    }
}

pub(super) unsafe extern "C" fn on_mode_video_clicked(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        if ui.recorder.is_none() {
            ui.capture_mode = CaptureMode::Video;
            update_capture_buttons(ui);
        }
    }
}

pub(super) unsafe extern "C" fn on_capture_clicked(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.display_rgb.is_empty() || ui.display_w == 0 || ui.display_h == 0 {
        set_lbl(ui.lbl_cam_feedback, "Waiting for live camera frame...");
        return;
    }

    if ui.capture_mode == CaptureMode::Photo {
        let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
        let dest = default_photo_dir().join(format!("IMG_{}.png", stamp));
        match save_rgb24_image_file(&ui.display_rgb, ui.display_w, ui.display_h, &dest) {
            Ok(()) => {
                ui.shutter_flash_until = Some(Instant::now() + Duration::from_millis(160));
                gtk_widget_queue_draw(ui.viewfinder_area);
                set_lbl(ui.lbl_cam_feedback, &format!("Saved photo: {}", dest.display()));
                ui.last_saved_path = Some(dest);
                gtk_widget_set_sensitive(ui.btn_open_last, 1);
            }
            Err(e) => {
                set_lbl(ui.lbl_cam_feedback, &format!("Photo error: {}", e));
            }
        }
    } else if ui.recorder.is_some() {
        stop_recording_if_active(ui);
        update_top_status(ui);
    } else {
        let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
        let dest = default_video_dir().join(format!("VID_{}.avi", stamp));
        match MjpegAviWriter::create(&dest, ui.display_w, ui.display_h) {
            Ok(mut writer) => {
                if let Some(jpg) =
                    encode_rgb24_to_jpeg(&ui.display_rgb, ui.display_w, ui.display_h, "84")
                {
                    let _ = writer.write_jpeg_frame(&jpg);
                }
                ui.recorder = Some(writer);
                set_lbl(ui.lbl_cam_feedback, &format!("Recording to {}", dest.display()));
                update_capture_buttons(ui);
                update_top_status(ui);
            }
            Err(e) => {
                set_lbl(
                    ui.lbl_cam_feedback,
                    &format!("Could not start video recording: {}", e),
                );
            }
        }
    }
}

pub(super) unsafe extern "C" fn on_open_last_clicked(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if let Some(path) = ui.last_saved_path.clone() {
        if let Some(parent) = path.parent() {
            ui.browse_dir = parent.to_path_buf();
        }
        let auto_play = is_video_path(&path);
        switch_tab(ui, 1);
        refresh_gallery_list(ui, Some(&path), auto_play);
    }
}

pub(super) unsafe extern "C" fn on_ctrl_scale_changed(scale: *mut c_void, data: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let idx = data as usize;
    let val = gtk_range_get_value(scale).round() as i32;
    if let (Some(cam), Some(cref)) = (ui.cameras.get(ui.selected_cam_idx), ui.ctrl_refs.get_mut(idx))
    {
        cref.ctrl.value = val;
        set_device_control(&cam.path, cref.ctrl.id, val);
        set_lbl(cref.lbl_val, &val.to_string());
    }
}

pub(super) unsafe extern "C" fn on_ctrl_bool_toggled(chk: *mut c_void, data: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui {
        return;
    }
    let idx = data as usize;
    let val = i32::from(gtk_toggle_button_get_active(chk) != 0);
    if let (Some(cam), Some(cref)) = (ui.cameras.get(ui.selected_cam_idx), ui.ctrl_refs.get_mut(idx))
    {
        cref.ctrl.value = val;
        set_device_control(&cam.path, cref.ctrl.id, val);
    }
}

pub(super) unsafe extern "C" fn on_ctrl_reset_clicked(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    let Some(cam_path) = ui.cameras.get(ui.selected_cam_idx).map(|c| c.path.clone()) else {
        return;
    };
    ui.updating_ui = true;
    for cref in &mut ui.ctrl_refs {
        let def = cref.ctrl.default_value;
        cref.ctrl.value = def;
        set_device_control(&cam_path, cref.ctrl.id, def);
        if cref.ctrl.is_bool {
            gtk_toggle_button_set_active(cref.widget, i32::from(def != 0));
        } else {
            gtk_range_set_value(cref.widget, def as f64);
            set_lbl(cref.lbl_val, &def.to_string());
        }
    }
    ui.updating_ui = false;
    set_lbl(ui.lbl_cam_feedback, "Reset camera controls to hardware defaults.");
}
