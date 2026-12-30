//! Cairo drawing callbacks for live viewfinder & gallery preview, plus the ~30 fps frame timer.

use std::ffi::c_void;
use std::path::Path;
use std::time::{Duration, Instant};

use dragon_ui::gtk_sys::*;

use crate::gallery::format_file_size;

use super::camera_ctrl::{
    current_camera_device_signature, refresh_cameras_ui, update_capture_buttons,
};
use super::encode::{encode_rgb24_to_jpeg, GDK_COLORSPACE_RGB, GDK_INTERP_BILINEAR};
use super::gallery_view::{render_video_frame_at, update_video_controls_ui};
use super::state::{gui_mut, set_lbl, update_top_status};

pub(super) unsafe extern "C" fn on_viewfinder_draw(
    widget: *mut c_void,
    cr: *mut c_void,
    _data: *mut c_void,
) -> gboolean {
    let w = gtk_widget_get_allocated_width(widget).max(1) as f64;
    let h = gtk_widget_get_allocated_height(widget).max(1) as f64;

    cairo_set_source_rgba(cr, 0.08, 0.09, 0.11, 1.0);
    cairo_rectangle(cr, 0.0, 0.0, w, h);
    cairo_fill(cr);

    let Some(ui) = gui_mut() else {
        return 0;
    };

    if !ui.display_pixbuf.is_null() && ui.display_w > 0 && ui.display_h > 0 {
        let fw = ui.display_w as f64;
        let fh = ui.display_h as f64;
        let scale = (w / fw).min(h / fh);
        let dw = (fw * scale).round().max(1.0) as i32;
        let dh = (fh * scale).round().max(1.0) as i32;
        let ox = ((w - dw as f64) * 0.5).floor();
        let oy = ((h - dh as f64) * 0.5).floor();

        let scaled = gdk_pixbuf_scale_simple(ui.display_pixbuf, dw, dh, GDK_INTERP_BILINEAR);
        if !scaled.is_null() {
            gdk_cairo_set_source_pixbuf(cr, scaled, ox, oy);
            cairo_paint(cr);
            g_object_unref(scaled);
        }

        if ui.grid_enabled {
            cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 0.35);
            cairo_set_line_width(cr, 1.0);
            for k in [1.0 / 3.0, 2.0 / 3.0] {
                let gx = ox + dw as f64 * k;
                cairo_move_to(cr, gx, oy);
                cairo_line_to(cr, gx, oy + dh as f64);
                let gy = oy + dh as f64 * k;
                cairo_move_to(cr, ox, gy);
                cairo_line_to(cr, ox + dw as f64, gy);
            }
            cairo_stroke(cr);
        }

        if let Some(ref rec) = ui.recorder {
            let secs = rec.elapsed_secs();
            let txt = format!("REC {:02}:{:02}", secs / 60, secs % 60);
            cairo_set_source_rgba(cr, 0.78, 0.10, 0.14, 0.88);
            cairo_rectangle(cr, ox + 14.0, oy + 14.0, 114.0, 28.0);
            cairo_fill(cr);
            cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 1.0);
            cairo_arc(
                cr,
                ox + 28.0,
                oy + 28.0,
                5.0,
                0.0,
                2.0 * std::f64::consts::PI,
            );
            cairo_fill(cr);
            cairo_select_font_face(cr, c"Bes Sans Serif".as_ptr(), 0, 1);
            cairo_set_font_size(cr, 13.0);
            cairo_move_to(cr, ox + 40.0, oy + 33.0);
            cairo_show_text(cr, cstr(&txt).as_ptr());
        }

        if let Some(until) = ui.shutter_flash_until {
            if Instant::now() < until {
                cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 0.65);
                cairo_rectangle(cr, ox, oy, dw as f64, dh as f64);
                cairo_fill(cr);
            } else {
                ui.shutter_flash_until = None;
            }
        }
    } else {
        let cx = w * 0.5;
        let cy = h * 0.45;
        cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 0.25);
        cairo_set_line_width(cr, 3.0);
        cairo_arc(cr, cx, cy, 42.0, 0.0, 2.0 * std::f64::consts::PI);
        cairo_stroke(cr);
        cairo_arc(cr, cx, cy, 20.0, 0.0, 2.0 * std::f64::consts::PI);
        cairo_stroke(cr);

        let title_msg = if ui.cameras.is_empty() {
            "No camera detected"
        } else {
            "Starting camera viewfinder..."
        };
        cairo_set_source_rgba(cr, 0.90, 0.93, 0.96, 0.94);
        cairo_select_font_face(cr, c"Bes Sans Serif".as_ptr(), 0, 1);
        cairo_set_font_size(cr, 15.0);
        let c_title = cstr(title_msg);
        let mut ext = CairoTextExtents::default();
        cairo_text_extents(cr, c_title.as_ptr(), &mut ext);
        cairo_move_to(cr, cx - ext.width * 0.5, cy + 70.0);
        cairo_show_text(cr, c_title.as_ptr());

        if ui.cameras.is_empty() && !ui.no_camera_hint.is_empty() {
            cairo_set_source_rgba(cr, 0.72, 0.78, 0.84, 0.88);
            cairo_select_font_face(cr, c"Bes Sans Serif".as_ptr(), 0, 0);
            cairo_set_font_size(cr, 12.5);
            let mut lines: Vec<String> = Vec::new();
            let mut cur = String::new();
            for word in ui.no_camera_hint.split_whitespace() {
                if !cur.is_empty() && cur.len() + word.len() + 1 > 68 {
                    lines.push(std::mem::take(&mut cur));
                    if lines.len() >= 2 {
                        break;
                    }
                }
                if !cur.is_empty() {
                    cur.push(' ');
                }
                cur.push_str(word);
            }
            if !cur.is_empty() && lines.len() < 2 {
                lines.push(cur);
            }
            for (li, line) in lines.iter().enumerate() {
                let c_line = cstr(line);
                let mut ext = CairoTextExtents::default();
                cairo_text_extents(cr, c_line.as_ptr(), &mut ext);
                cairo_move_to(cr, cx - ext.width * 0.5, cy + 94.0 + (li as f64) * 18.0);
                cairo_show_text(cr, c_line.as_ptr());
            }
        }
    }
    0
}

pub(super) unsafe extern "C" fn on_preview_draw(
    widget: *mut c_void,
    cr: *mut c_void,
    _data: *mut c_void,
) -> gboolean {
    let w = gtk_widget_get_allocated_width(widget).max(1) as f64;
    let h = gtk_widget_get_allocated_height(widget).max(1) as f64;

    cairo_set_source_rgba(cr, 0.10, 0.11, 0.14, 1.0);
    cairo_rectangle(cr, 0.0, 0.0, w, h);
    cairo_fill(cr);

    let Some(ui) = gui_mut() else {
        return 0;
    };

    if !ui.preview_base_pixbuf.is_null() {
        let rotated = if ui.preview_rotation_deg != 0 {
            gdk_pixbuf_rotate_simple(ui.preview_base_pixbuf, ui.preview_rotation_deg)
        } else {
            g_object_ref(ui.preview_base_pixbuf)
        };
        if !rotated.is_null() {
            let bw = gdk_pixbuf_get_width(rotated).max(1) as f64;
            let bh = gdk_pixbuf_get_height(rotated).max(1) as f64;
            let fit_scale = ((w - 20.0).max(10.0) / bw).min((h - 20.0).max(10.0) / bh);
            let eff_scale = (fit_scale * ui.preview_zoom).clamp(0.05, 8.0);
            let dw = (bw * eff_scale).round().max(1.0) as i32;
            let dh = (bh * eff_scale).round().max(1.0) as i32;
            let ox = ((w - dw as f64) * 0.5).floor();
            let oy = ((h - dh as f64) * 0.5).floor();

            let scaled = gdk_pixbuf_scale_simple(rotated, dw, dh, GDK_INTERP_BILINEAR);
            g_object_unref(rotated);
            if !scaled.is_null() {
                gdk_cairo_set_source_pixbuf(cr, scaled, ox, oy);
                cairo_paint(cr);
                g_object_unref(scaled);
            }
        }

        if ui.video_reader.is_some() && !ui.video_playing {
            let cx = w * 0.5;
            let cy = h * 0.5;
            let (acc, is_dark) = dragon_common::accent::load_active_system_accent();
            let rgb = acc.rgb_for_theme(is_dark);
            let fg = rgb.contrasting_fg();
            cairo_set_source_rgba(cr, rgb.r, rgb.g, rgb.b, 0.88);
            cairo_arc(cr, cx, cy, 34.0, 0.0, 2.0 * std::f64::consts::PI);
            cairo_fill(cr);
            cairo_set_source_rgba(cr, fg.r, fg.g, fg.b, 0.96);
            cairo_move_to(cr, cx - 10.0, cy - 15.0);
            cairo_line_to(cr, cx + 17.0, cy);
            cairo_line_to(cr, cx - 10.0, cy + 15.0);
            cairo_close_path(cr);
            cairo_fill(cr);
        }
    } else if let Some(ent) = ui.selected_entry_idx.and_then(|i| ui.browse_entries.get(i)) {
        let cx = w * 0.5;
        let cy = h * 0.48;
        let (acc, is_dark) = dragon_common::accent::load_active_system_accent();
        let rgb = acc.rgb_for_theme(is_dark);
        let fg = rgb.contrasting_fg();
        cairo_set_source_rgba(cr, rgb.r, rgb.g, rgb.b, 0.95);
        cairo_arc(cr, cx, cy - 26.0, 32.0, 0.0, 2.0 * std::f64::consts::PI);
        cairo_fill(cr);
        cairo_set_source_rgba(cr, fg.r, fg.g, fg.b, 1.0);
        cairo_move_to(cr, cx - 10.0, cy - 40.0);
        cairo_line_to(cr, cx + 16.0, cy - 26.0);
        cairo_line_to(cr, cx - 10.0, cy - 12.0);
        cairo_close_path(cr);
        cairo_fill(cr);

        cairo_select_font_face(cr, c"Bes Sans Serif".as_ptr(), 0, 1);
        cairo_set_font_size(cr, 15.0);
        let c_name = cstr(&ent.name);
        let mut ext = CairoTextExtents::default();
        cairo_text_extents(cr, c_name.as_ptr(), &mut ext);
        cairo_move_to(cr, cx - ext.width * 0.5, cy + 32.0);
        cairo_show_text(cr, c_name.as_ptr());

        let info = ui.video_error.clone().unwrap_or_else(|| {
            format!(
                "Recorded Video · {} · {}",
                format_file_size(ent.size_bytes),
                ent.path.display()
            )
        });
        cairo_set_source_rgba(cr, 0.78, 0.82, 0.88, 0.9);
        cairo_set_font_size(cr, 12.0);
        let c_info = cstr(&info);
        let mut ext = CairoTextExtents::default();
        cairo_text_extents(cr, c_info.as_ptr(), &mut ext);
        cairo_move_to(cr, cx - ext.width * 0.5, cy + 56.0);
        cairo_show_text(cr, c_info.as_ptr());
    }
    0
}

pub(super) unsafe extern "C" fn on_frame_timer(_data: *mut c_void) -> gboolean {
    let Some(ui) = gui_mut() else {
        return 0;
    };
    if !ui.window_open {
        return 0;
    }

    if ui.active_tab == 1 {
        if ui.video_playing {
            let (total, fps) = match ui.video_reader {
                Some(ref r) => (r.frame_count(), r.fps),
                None => (0, 0.0),
            };
            if total == 0 || fps <= 0.0 {
                ui.video_playing = false;
                update_video_controls_ui(ui);
            } else if let Some(started) = ui.video_play_started_at {
                let elapsed = started.elapsed().as_secs_f64();
                let target = ui.video_play_start_frame + (elapsed * fps).floor() as usize;
                if target >= total {
                    if ui.video_loop {
                        ui.video_play_started_at = Some(Instant::now());
                        ui.video_play_start_frame = 0;
                        render_video_frame_at(ui, 0);
                    } else {
                        ui.video_playing = false;
                        ui.video_play_started_at = None;
                        render_video_frame_at(ui, total - 1);
                    }
                } else if target != ui.video_frame_idx {
                    render_video_frame_at(ui, target);
                }
            }
        }
        return 1;
    }

    // Hotplug detection for USB webcams, async MIPI sensors, and VirtIO VM camera ports.
    if ui.recorder.is_none() {
        let interval_ms = if ui.cameras.is_empty() { 1500 } else { 3000 };
        if ui.last_hotplug_check.elapsed() >= Duration::from_millis(interval_ms) {
            ui.last_hotplug_check = Instant::now();
            let sig = current_camera_device_signature();
            if sig != ui.last_device_sig {
                ui.last_device_sig = sig;
                let active_missing = ui
                    .cameras
                    .get(ui.selected_cam_idx)
                    .map(|c| {
                        let p = c.path.as_str();
                        if let Some(port) = p.strip_prefix(crate::vm_bridge::VM_CAM_PATH_PREFIX) {
                            !Path::new(port).exists()
                        } else if p.starts_with("/dev/") {
                            !Path::new(p).exists()
                        } else {
                            false
                        }
                    })
                    .unwrap_or(true);
                if ui.cameras.is_empty() || active_missing {
                    refresh_cameras_ui(ui);
                    return 1;
                }
            }
        }
    }

    let mut new_frame = None;
    let mut err_msg = None;
    let mut active_fmt_now = None;
    if let Some(ref stream) = ui.stream {
        if let Ok(guard) = stream.error_msg.lock() {
            if let Some(ref e) = *guard {
                err_msg = Some(e.clone());
            }
        }
        if let Ok(guard) = stream.active_format.lock() {
            if let Some(ref ftag) = *guard {
                active_fmt_now = Some(ftag.clone());
            }
        }
        if let Ok(guard) = stream.latest_frame.lock() {
            if let Some(ref f) = *guard {
                if f.seq != ui.last_frame_seq {
                    new_frame = Some(f.clone());
                }
            }
        }
    }

    if let Some(err) = err_msg {
        set_lbl(ui.lbl_cam_feedback, &err);
    } else if active_fmt_now.is_some()
        && active_fmt_now != ui.last_shown_format
        && ui.recorder.is_none()
    {
        if let (Some(cam), Some(ref fmt_tag)) =
            (ui.cameras.get(ui.selected_cam_idx), &active_fmt_now)
        {
            set_lbl(
                ui.lbl_cam_feedback,
                &format!(
                    "Streaming {} at {} ({})",
                    cam.display_label(),
                    ui.selected_res.label(),
                    fmt_tag
                ),
            );
            ui.last_shown_format = active_fmt_now;
        }
    }

    if let Some(frame) = new_frame {
        ui.last_frame_seq = frame.seq;
        // Release old pixbuf BEFORE replacing backing RGB24 Vec so GTK never reads freed memory.
        if !ui.display_pixbuf.is_null() {
            g_object_unref(ui.display_pixbuf);
            ui.display_pixbuf = std::ptr::null_mut();
        }
        ui.display_w = frame.width;
        ui.display_h = frame.height;
        ui.display_rgb = frame.rgb24;

        ui.display_pixbuf = gdk_pixbuf_new_from_data(
            ui.display_rgb.as_ptr(),
            GDK_COLORSPACE_RGB,
            0,
            8,
            ui.display_w as i32,
            ui.display_h as i32,
            (ui.display_w * 3) as i32,
            None,
            std::ptr::null_mut(),
        );

        if ui.recorder.is_some() {
            if let Some(jpg) =
                encode_rgb24_to_jpeg(&ui.display_rgb, ui.display_w, ui.display_h, "84")
            {
                if let Some(ref mut rec) = ui.recorder {
                    let _ = rec.write_jpeg_frame(&jpg);
                }
            }
            update_capture_buttons(ui);
            update_top_status(ui);
        }

        gtk_widget_queue_draw(ui.viewfinder_area);
    }
    1
}
