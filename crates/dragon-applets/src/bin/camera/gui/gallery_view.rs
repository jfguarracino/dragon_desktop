//! Image & video gallery listing, media preview loading, and built-in MJPEG AVI playback helpers.

use std::ffi::{c_void, CString};
use std::path::{Path, PathBuf};
use std::time::Instant;

use dragon_ui::gtk_sys::*;

use crate::avi::MjpegAviReader;
use crate::gallery::{
    default_photo_dir, default_video_dir, format_file_size, scan_media_directory, MediaKind,
};

use super::gallery_callbacks::on_gallery_row_clicked;
use super::state::{
    clear_preview_pixbuf, connect_signal, format_media_time, set_btn_txt, set_lbl,
    update_top_status, CameraGuiState,
};

pub(super) unsafe fn stop_video_playback(ui: &mut CameraGuiState) {
    ui.video_playing = false;
    ui.video_play_started_at = None;
    ui.video_play_start_frame = 0;
    ui.video_frame_idx = 0;
    ui.video_reader = None;
    ui.video_error = None;
    if !ui.video_bar.is_null() {
        gtk_widget_set_visible(ui.video_bar, 0);
    }
}

pub(super) unsafe fn update_video_controls_ui(ui: &mut CameraGuiState) {
    let Some(ref reader) = ui.video_reader else {
        if !ui.video_bar.is_null() {
            gtk_widget_set_visible(ui.video_bar, 0);
        }
        return;
    };
    let frames = reader.frame_count();
    let max_idx = frames.saturating_sub(1).max(1) as f64;
    let cur_idx = ui.video_frame_idx.min(frames.saturating_sub(1));
    let cur_sec = if reader.fps > 0.0 {
        cur_idx as f64 / reader.fps
    } else {
        0.0
    };
    let tot_sec = reader.duration_secs();

    ui.updating_ui = true;
    gtk_widget_set_visible(ui.video_bar, 1);
    set_btn_txt(
        ui.btn_vid_play,
        if ui.video_playing { "|| Pause" } else { "▶ Play" },
    );
    set_css_class(ui.btn_vid_play, "accent-btn", true);
    gtk_range_set_range(ui.scale_vid_seek, 0.0, max_idx);
    gtk_range_set_value(ui.scale_vid_seek, cur_idx as f64);
    gtk_widget_set_sensitive(ui.scale_vid_seek, i32::from(frames > 1));
    set_lbl(
        ui.lbl_vid_time,
        &format!(
            "{} / {}",
            format_media_time(cur_sec),
            format_media_time(tot_sec)
        ),
    );
    ui.updating_ui = false;
}

pub(super) unsafe fn render_video_frame_at(ui: &mut CameraGuiState, frame_idx: usize) {
    let pb = if let Some(ref mut reader) = ui.video_reader {
        let clamped = frame_idx.min(reader.frame_count().saturating_sub(1));
        ui.video_frame_idx = clamped;
        reader.decode_frame_pixbuf(clamped)
    } else {
        std::ptr::null_mut()
    };
    if !pb.is_null() {
        clear_preview_pixbuf(ui);
        let w = gdk_pixbuf_get_width(pb);
        let h = gdk_pixbuf_get_height(pb);
        ui.preview_base_pixbuf = pb;
        ui.preview_dims = Some((w, h));
    }
    update_video_controls_ui(ui);
    gtk_widget_queue_draw(ui.preview_area);
}

pub(super) unsafe fn toggle_video_play_pause(ui: &mut CameraGuiState) {
    let Some(ref reader) = ui.video_reader else {
        return;
    };
    let total = reader.frame_count();
    if total == 0 {
        return;
    }
    if ui.video_playing {
        ui.video_playing = false;
        ui.video_play_started_at = None;
        update_video_controls_ui(ui);
        gtk_widget_queue_draw(ui.preview_area);
    } else {
        if ui.video_frame_idx + 1 >= total {
            render_video_frame_at(ui, 0);
        }
        ui.video_playing = true;
        ui.video_play_started_at = Some(Instant::now());
        ui.video_play_start_frame = ui.video_frame_idx;
        update_video_controls_ui(ui);
        gtk_widget_queue_draw(ui.preview_area);
    }
}

pub(super) unsafe fn load_selected_media_preview(ui: &mut CameraGuiState, auto_play_video: bool) {
    stop_video_playback(ui);
    clear_preview_pixbuf(ui);
    ui.preview_zoom = 1.0;
    ui.preview_rotation_deg = 0;

    let Some(idx) = ui.selected_entry_idx else {
        set_lbl(
            ui.lbl_preview_meta,
            "Select a photo or video from the list to view.",
        );
        gtk_widget_set_sensitive(ui.btn_set_wp, 0);
        gtk_widget_set_sensitive(ui.btn_delete, 0);
        gtk_widget_queue_draw(ui.preview_area);
        return;
    };
    let Some(ent) = ui.browse_entries.get(idx).cloned() else {
        return;
    };

    let media_indices: Vec<usize> = ui
        .browse_entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind != MediaKind::Directory)
        .map(|(i, _)| i)
        .collect();
    let pos = media_indices
        .iter()
        .position(|&i| i == idx)
        .map(|p| p + 1)
        .unwrap_or(1);
    let total = media_indices.len().max(1);
    gtk_widget_set_sensitive(ui.btn_prev, i32::from(media_indices.len() > 1));
    gtk_widget_set_sensitive(ui.btn_next, i32::from(media_indices.len() > 1));
    gtk_widget_set_sensitive(ui.btn_delete, 1);

    if ent.kind == MediaKind::Image {
        if let Ok(c_path) = CString::new(ent.path.to_string_lossy().as_ref()) {
            let mut w: i32 = 0;
            let mut h: i32 = 0;
            let _ = gdk_pixbuf_get_file_info(c_path.as_ptr(), &mut w, &mut h);
            let pb = gdk_pixbuf_new_from_file(c_path.as_ptr(), std::ptr::null_mut());
            if !pb.is_null() {
                if w <= 0 || h <= 0 {
                    w = gdk_pixbuf_get_width(pb);
                    h = gdk_pixbuf_get_height(pb);
                }
                ui.preview_base_pixbuf = pb;
                ui.preview_dims = Some((w, h));
            }
        }
        let dim_s = ui
            .preview_dims
            .map(|(w, h)| format!("{}×{} · ", w, h))
            .unwrap_or_default();
        set_lbl(
            ui.lbl_preview_meta,
            &format!(
                "{}  ·  {}{}  ·  {} / {}",
                ent.name,
                dim_s,
                format_file_size(ent.size_bytes),
                pos,
                total
            ),
        );
        gtk_widget_set_sensitive(ui.btn_set_wp, 1);
        gtk_widget_queue_draw(ui.preview_area);
    } else {
        gtk_widget_set_sensitive(ui.btn_set_wp, 0);
        match MjpegAviReader::open(&ent.path) {
            Ok(reader) => {
                let w = reader.width;
                let h = reader.height;
                let fps = reader.fps;
                let dur = format_media_time(reader.duration_secs());
                let frames = reader.frame_count();
                ui.video_reader = Some(reader);
                render_video_frame_at(ui, 0);
                let dim_s = if w > 0 && h > 0 {
                    format!("{}×{} · ", w, h)
                } else {
                    String::new()
                };
                set_lbl(
                    ui.lbl_preview_meta,
                    &format!(
                        "Video: {}  ·  {}{:.1} fps · {} ({} frames) · {}  ·  {} / {}",
                        ent.name,
                        dim_s,
                        fps,
                        dur,
                        frames,
                        format_file_size(ent.size_bytes),
                        pos,
                        total
                    ),
                );
                if auto_play_video && frames > 1 {
                    toggle_video_play_pause(ui);
                }
            }
            Err(e) => {
                ui.video_error = Some(format!(
                    "Built-in player supports recorded MJPEG .avi videos ({})",
                    e
                ));
                set_lbl(
                    ui.lbl_preview_meta,
                    &format!(
                        "Video: {}  ·  {}  ·  {} / {}",
                        ent.name,
                        format_file_size(ent.size_bytes),
                        pos,
                        total
                    ),
                );
                gtk_widget_queue_draw(ui.preview_area);
            }
        }
    }
}

pub(super) unsafe fn refresh_gallery_list(
    ui: &mut CameraGuiState,
    select_path: Option<&Path>,
    auto_play_video: bool,
) {
    let newest = ui.browse_dir == default_photo_dir() || ui.browse_dir == default_video_dir();
    ui.browse_entries = scan_media_directory(&ui.browse_dir, &ui.browse_filter, newest);

    set_lbl(ui.lbl_browse_path, &ui.browse_dir.display().to_string());

    if !ui.list_box.is_null() {
        gtk_widget_destroy(ui.list_box);
    }
    ui.list_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
    gtk_container_set_border_width(ui.list_box, 4);
    gtk_box_pack_start(ui.list_wrap, ui.list_box, 1, 1, 0);

    let desired = select_path.map(PathBuf::from).or_else(|| {
        ui.selected_entry_idx
            .and_then(|i| ui.browse_entries.get(i).map(|e| e.path.clone()))
    });
    ui.selected_entry_idx = desired
        .as_ref()
        .and_then(|p| {
            ui.browse_entries
                .iter()
                .position(|e| &e.path == p && e.kind != MediaKind::Directory)
        })
        .or_else(|| {
            ui.browse_entries
                .iter()
                .position(|e| e.kind != MediaKind::Directory)
        });

    if ui.browse_entries.is_empty() {
        let lbl = gtk_label_new(c"No photos, videos, or folders here.".as_ptr());
        set_css_class(lbl, "header-sub", true);
        gtk_label_set_xalign(lbl, 0.0);
        gtk_box_pack_start(ui.list_box, lbl, 0, 0, 6);
    } else {
        for (idx, ent) in ui.browse_entries.iter().enumerate() {
            let prefix = match ent.kind {
                MediaKind::Directory => "[Dir] ",
                MediaKind::Image => "Img · ",
                MediaKind::Video => "▶ Vid · ",
            };
            let title = format!("{}{}", prefix, ent.name);
            let btn = gtk_button_new_with_label(cstr(&title).as_ptr());
            gtk_widget_set_halign(btn, GTK_ALIGN_FILL);
            gtk_button_set_relief(btn, 2); // GTK_RELIEF_NONE
            if ui.selected_entry_idx == Some(idx) {
                set_css_class(btn, "accent-btn", true);
            }
            connect_signal(btn, c"clicked", on_gallery_row_clicked, idx as *mut c_void);
            gtk_box_pack_start(ui.list_box, btn, 0, 0, 0);
        }
    }

    gtk_widget_show_all(ui.list_box);
    load_selected_media_preview(ui, auto_play_video);
    update_top_status(ui);
}
