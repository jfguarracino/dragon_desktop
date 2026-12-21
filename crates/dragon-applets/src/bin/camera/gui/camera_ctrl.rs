//! Camera streaming lifecycle, hotplug signature, device/format selectors, and V4L2 control deck.

use std::ffi::c_void;
use std::fs;
use std::time::Instant;

use dragon_ui::gtk_sys::*;

use crate::v4l2::{
    audit_camera_drivers, diagnose_no_camera_hint, enumerate_cameras, fourcc_to_string,
    is_directly_supported_pixfmt, CameraStream,
};

use super::cam_callbacks::{on_ctrl_bool_toggled, on_ctrl_reset_clicked, on_ctrl_scale_changed};
use super::state::{
    clear_display_pixbuf, connect_signal, set_btn_txt, set_lbl, update_top_status, CameraGuiState,
    CaptureMode, CtrlWidgetRef,
};

pub(super) unsafe fn stop_recording_if_active(ui: &mut CameraGuiState) {
    if let Some(writer) = ui.recorder.take() {
        match writer.finalize() {
            Ok((path, frames, secs)) => {
                let msg = format!(
                    "Saved video: {} ({} frames, {:.1}s)",
                    path.file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("video.avi"),
                    frames,
                    secs
                );
                set_lbl(ui.lbl_cam_feedback, &msg);
                ui.last_saved_path = Some(path);
                gtk_widget_set_sensitive(ui.btn_open_last, 1);
            }
            Err(e) => {
                set_lbl(ui.lbl_cam_feedback, &format!("Video save error: {}", e));
            }
        }
    }
    update_capture_buttons(ui);
}

pub(super) unsafe fn stop_camera_stream(ui: &mut CameraGuiState) {
    stop_recording_if_active(ui);
    if let Some(mut st) = ui.stream.take() {
        st.stop_and_join();
    }
    clear_display_pixbuf(ui);
    ui.last_frame_seq = 0;
}

/// Snapshot signature of attached V4L2, Media Controller, and VirtIO webcam nodes for hotplug detection.
pub(super) fn current_camera_device_signature() -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/video4linux") {
        for e in entries.flatten() {
            parts.push(format!("v:{}", e.file_name().to_string_lossy()));
        }
    }
    if let Ok(entries) = fs::read_dir("/dev") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("media") {
                parts.push(format!("m:{}", name));
            }
        }
    }
    if let Ok(entries) = fs::read_dir("/sys/class/virtio-ports") {
        for e in entries.flatten() {
            let vport = e.file_name().to_string_lossy().into_owned();
            let pname = fs::read_to_string(e.path().join("name"))
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if pname == crate::vm_bridge::VIRTIO_PORT_NAME {
                parts.push(format!("vp:{}:{}", vport, pname));
            }
        }
    }
    parts.sort();
    parts.join("|")
}

pub(super) unsafe fn start_selected_camera_stream(ui: &mut CameraGuiState) {
    stop_camera_stream(ui);
    ui.last_shown_format = None;
    if ui.active_tab != 0 {
        return;
    }
    if let Some(cam) = ui.cameras.get(ui.selected_cam_idx) {
        let path = cam.path.clone();
        let res = ui.selected_res;
        ui.stream = Some(CameraStream::start(
            path,
            res,
            ui.selected_pixfmt,
            ui.mirror_enabled,
        ));
        set_lbl(
            ui.lbl_cam_feedback,
            &format!("Streaming {} at {}", cam.display_label(), res.label()),
        );
    } else {
        set_lbl(ui.lbl_cam_feedback, &ui.no_camera_hint);
    }
    gtk_widget_queue_draw(ui.viewfinder_area);
}

pub(super) unsafe fn update_capture_buttons(ui: &mut CameraGuiState) {
    let has_cam = !ui.cameras.is_empty();
    let rec = ui.recorder.is_some();

    set_css_class(ui.btn_mode_photo, "accent-btn", ui.capture_mode == CaptureMode::Photo);
    set_css_class(ui.btn_mode_video, "accent-btn", ui.capture_mode == CaptureMode::Video);
    gtk_widget_set_sensitive(ui.btn_mode_photo, i32::from(!rec));
    gtk_widget_set_sensitive(ui.btn_mode_video, i32::from(!rec));
    gtk_widget_set_sensitive(ui.btn_capture, i32::from(has_cam));

    if rec {
        let secs = ui.recorder.as_ref().map(|r| r.elapsed_secs()).unwrap_or(0);
        set_btn_txt(
            ui.btn_capture,
            &format!("■ Stop Recording ({:02}:{:02})", secs / 60, secs % 60),
        );
        set_css_class(ui.btn_capture, "record-active-btn", true);
        set_css_class(ui.btn_capture, "accent-btn", false);
    } else if ui.capture_mode == CaptureMode::Photo {
        set_btn_txt(ui.btn_capture, "Take Photo");
        set_css_class(ui.btn_capture, "record-active-btn", false);
        set_css_class(ui.btn_capture, "accent-btn", true);
    } else {
        set_btn_txt(ui.btn_capture, "● Start Recording");
        set_css_class(ui.btn_capture, "record-active-btn", true);
        set_css_class(ui.btn_capture, "accent-btn", false);
    }
}

pub(super) unsafe fn rebuild_hardware_controls(ui: &mut CameraGuiState) {
    let parent = gtk_widget_get_parent(ui.controls_inner);
    if !parent.is_null() {
        gtk_widget_destroy(ui.controls_inner);
        ui.controls_inner = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        gtk_box_pack_start(parent, ui.controls_inner, 0, 0, 0);
    }
    ui.ctrl_refs.clear();

    let Some(cam) = ui.cameras.get(ui.selected_cam_idx).cloned() else {
        let lbl =
            gtk_label_new(c"Connect a webcam to adjust hardware V4L2 image controls.".as_ptr());
        set_css_class(lbl, "header-sub", true);
        gtk_label_set_xalign(lbl, 0.0);
        gtk_box_pack_start(ui.controls_inner, lbl, 0, 0, 0);
        gtk_widget_show_all(ui.controls_inner);
        return;
    };

    if cam.controls.is_empty() {
        let lbl =
            gtk_label_new(c"This camera does not expose manual V4L2 image controls.".as_ptr());
        set_css_class(lbl, "header-sub", true);
        gtk_label_set_xalign(lbl, 0.0);
        gtk_box_pack_start(ui.controls_inner, lbl, 0, 0, 0);
        gtk_widget_show_all(ui.controls_inner);
        return;
    }

    for (idx, ctrl) in cam.controls.iter().take(8).enumerate() {
        let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        let lbl = gtk_label_new(cstr(&ctrl.name).as_ptr());
        gtk_widget_set_size_request(lbl, 96, -1);
        gtk_label_set_xalign(lbl, 0.0);
        gtk_label_set_ellipsize(lbl, PANGO_ELLIPSIZE_END);
        gtk_box_pack_start(row, lbl, 0, 0, 0);

        if ctrl.is_bool {
            let sw = gtk_check_button_new_with_label(c"Enabled".as_ptr());
            gtk_toggle_button_set_active(sw, i32::from(ctrl.value != 0));
            connect_signal(sw, c"toggled", on_ctrl_bool_toggled, idx as *mut c_void);
            gtk_box_pack_start(row, sw, 0, 0, 0);
            ui.ctrl_refs.push(CtrlWidgetRef {
                ctrl: ctrl.clone(),
                widget: sw,
                lbl_val: std::ptr::null_mut(),
            });
        } else {
            let step = ctrl.step.max(1) as f64;
            let sc = gtk_scale_new_with_range(
                GTK_ORIENTATION_HORIZONTAL,
                ctrl.min as f64,
                ctrl.max.max(ctrl.min + 1) as f64,
                step,
            );
            gtk_scale_set_draw_value(sc, 0);
            gtk_range_set_value(sc, ctrl.value as f64);
            gtk_widget_set_hexpand(sc, 1);
            connect_signal(sc, c"value-changed", on_ctrl_scale_changed, idx as *mut c_void);
            gtk_box_pack_start(row, sc, 1, 1, 0);

            let vlbl = gtk_label_new(cstr(&ctrl.value.to_string()).as_ptr());
            gtk_widget_set_size_request(vlbl, 46, -1);
            gtk_label_set_xalign(vlbl, 1.0);
            gtk_box_pack_end(row, vlbl, 0, 0, 0);

            ui.ctrl_refs.push(CtrlWidgetRef {
                ctrl: ctrl.clone(),
                widget: sc,
                lbl_val: vlbl,
            });
        }
        gtk_box_pack_start(ui.controls_inner, row, 0, 0, 0);
    }

    let btn_reset = gtk_button_new_with_label(c"Reset Camera Controls to Defaults".as_ptr());
    connect_signal(
        btn_reset,
        c"clicked",
        on_ctrl_reset_clicked,
        std::ptr::null_mut(),
    );
    gtk_box_pack_start(ui.controls_inner, btn_reset, 0, 0, 2);
    gtk_widget_show_all(ui.controls_inner);
}

pub(super) unsafe fn populate_resolution_combo(ui: &mut CameraGuiState) {
    gtk_combo_box_text_remove_all(ui.combo_res);
    if let Some(cam) = ui.cameras.get(ui.selected_cam_idx) {
        if !cam.resolutions.contains(&ui.selected_res) {
            ui.selected_res = cam.preferred_resolution();
        }
        let mut active_r = 0i32;
        for (i, r) in cam.resolutions.iter().enumerate() {
            gtk_combo_box_text_append_text(ui.combo_res, cstr(&r.label()).as_ptr());
            if *r == ui.selected_res {
                active_r = i as i32;
            }
        }
        gtk_combo_box_set_active(ui.combo_res, active_r);
        gtk_widget_set_sensitive(ui.combo_res, 1);
    } else {
        gtk_combo_box_text_append_text(ui.combo_res, c"640×480".as_ptr());
        gtk_combo_box_set_active(ui.combo_res, 0);
        gtk_widget_set_sensitive(ui.combo_res, 0);
    }
}

pub(super) unsafe fn populate_format_combo(ui: &mut CameraGuiState) {
    gtk_combo_box_text_remove_all(ui.combo_fmt);
    ui.format_options.clear();
    ui.format_options.push(None);
    gtk_combo_box_text_append_text(ui.combo_fmt, c"Auto".as_ptr());

    let mut active_idx = 0i32;
    if let Some(cam) = ui.cameras.get(ui.selected_cam_idx) {
        for &pf in &cam.native_formats {
            let supported =
                is_directly_supported_pixfmt(pf) || crate::mipi::pixfmt_to_bayer_spec(pf).is_some();
            if supported && !ui.format_options.contains(&Some(pf)) {
                ui.format_options.push(Some(pf));
                gtk_combo_box_text_append_text(
                    ui.combo_fmt,
                    cstr(&fourcc_to_string(pf)).as_ptr(),
                );
                if ui.selected_pixfmt == Some(pf) {
                    active_idx = (ui.format_options.len() - 1) as i32;
                }
            }
        }
        if active_idx == 0 {
            ui.selected_pixfmt = None;
        }
        gtk_combo_box_set_active(ui.combo_fmt, active_idx);
        gtk_widget_set_sensitive(ui.combo_fmt, i32::from(ui.format_options.len() > 1));
    } else {
        ui.selected_pixfmt = None;
        gtk_combo_box_set_active(ui.combo_fmt, 0);
        gtk_widget_set_sensitive(ui.combo_fmt, 0);
    }
}

fn summarize_loaded_modules(loaded: &[String], active_driver: &str) -> String {
    if loaded.is_empty() {
        return "uvcvideo/v4l2".to_string();
    }
    let priority = [
        active_driver,
        "intel_ipu6",
        "ivsc_csi",
        "ov01a10",
        "uvcvideo",
        "vimc",
        "ipu3_cio2",
    ];
    let mut shown: Vec<&str> = Vec::new();
    for p in &priority {
        if !p.is_empty()
            && loaded.iter().any(|m| m == p)
            && !shown.contains(p)
            && shown.len() < 4
        {
            shown.push(p);
        }
    }
    for m in loaded {
        if shown.len() >= 4 {
            break;
        }
        if !shown.contains(&m.as_str()) {
            shown.push(m.as_str());
        }
    }
    let extra = loaded.len().saturating_sub(shown.len());
    if extra > 0 {
        format!("{} (+{})", shown.join(", "), extra)
    } else {
        shown.join(", ")
    }
}

pub(super) unsafe fn refresh_cameras_ui(ui: &mut CameraGuiState) {
    ui.updating_ui = true;
    ui.last_device_sig = current_camera_device_signature();
    ui.last_hotplug_check = Instant::now();
    ui.cameras = enumerate_cameras();
    ui.no_camera_hint = diagnose_no_camera_hint();
    if ui.selected_cam_idx >= ui.cameras.len() {
        ui.selected_cam_idx = 0;
    }

    gtk_combo_box_text_remove_all(ui.combo_cam);
    if ui.cameras.is_empty() {
        gtk_combo_box_text_append_text(ui.combo_cam, c"No webcam detected".as_ptr());
        gtk_combo_box_set_active(ui.combo_cam, 0);
        gtk_widget_set_sensitive(ui.combo_cam, 0);
    } else {
        for c in &ui.cameras {
            gtk_combo_box_text_append_text(ui.combo_cam, cstr(&c.display_label()).as_ptr());
        }
        gtk_combo_box_set_active(ui.combo_cam, ui.selected_cam_idx as i32);
        gtk_widget_set_sensitive(ui.combo_cam, 1);
    }

    populate_resolution_combo(ui);
    populate_format_combo(ui);

    let audit = audit_camera_drivers();
    let full_mods_s = if audit.loaded_modules.is_empty() {
        "uvcvideo/v4l2".to_string()
    } else {
        audit.loaded_modules.join(", ")
    };
    let active_drv = ui
        .cameras
        .get(ui.selected_cam_idx)
        .map(|c| c.driver.replace('-', "_"))
        .unwrap_or_default();
    let mods_s = summarize_loaded_modules(&audit.loaded_modules, &active_drv);
    let fw_s = if audit.firmware_present.is_empty() {
        "UVC standard".to_string()
    } else {
        audit.firmware_present.join(", ")
    };
    let vm_s = if audit.vm_bridge_port.is_some() {
        "  ·  VM Bridge: Active"
    } else {
        ""
    };
    set_lbl(
        ui.lbl_driver_info,
        &format!(
            "Drivers: {}  ·  Firmware: {}  ·  MIPI SoftISP: {}  ·  libv4l2: {}{}",
            mods_s,
            fw_s,
            if audit.mipi_pipelines.is_empty() {
                "Standby".to_string()
            } else {
                format!("Active ({})", audit.mipi_pipelines.len())
            },
            if audit.has_libv4l2 { "Ready" } else { "Fallback" },
            vm_s
        ),
    );
    gtk_widget_set_tooltip_text(
        ui.lbl_driver_info,
        cstr(&format!("Loaded camera modules: {}", full_mods_s)).as_ptr(),
    );

    rebuild_hardware_controls(ui);
    update_top_status(ui);
    update_capture_buttons(ui);
    ui.updating_ui = false;

    if ui.active_tab == 0 {
        start_selected_camera_stream(ui);
    }
}
