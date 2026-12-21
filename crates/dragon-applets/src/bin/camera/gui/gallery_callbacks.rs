//! GTK3 signal handlers for gallery navigation, media viewing, and built-in AVI playback controls.

use std::ffi::{c_void, CStr};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Instant;

use dragon_ui::gtk_sys::*;

use crate::gallery::{default_photo_dir, default_video_dir, home_dir, move_to_trash, MediaKind};

use super::gallery_view::{
    refresh_gallery_list, render_video_frame_at, stop_video_playback, toggle_video_play_pause,
};
use super::state::{gui_mut, set_lbl, CameraGuiState};

pub(super) unsafe extern "C" fn on_quick_folder_clicked(_w: *mut c_void, data: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    let target = match data as usize {
        0 => {
            let d = default_photo_dir();
            let _ = fs::create_dir_all(&d);
            d
        }
        1 => {
            let d = default_video_dir();
            let _ = fs::create_dir_all(&d);
            d
        }
        2 => home_dir().join("Pictures"),
        3 => home_dir().join("Downloads"),
        4 => home_dir(),
        _ => PathBuf::from("/usr/share/backgrounds/besos"),
    };
    if target.is_dir() {
        ui.browse_dir = target;
        ui.selected_entry_idx = None;
        refresh_gallery_list(ui, None, false);
    }
}

pub(super) unsafe extern "C" fn on_folder_up_clicked(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if let Some(parent) = ui.browse_dir.parent() {
        ui.browse_dir = parent.to_path_buf();
        ui.selected_entry_idx = None;
        refresh_gallery_list(ui, None, false);
    }
}

pub(super) unsafe extern "C" fn on_search_changed(entry: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    let ptr = gtk_entry_get_text(entry);
    if !ptr.is_null() {
        ui.browse_filter = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        refresh_gallery_list(ui, None, false);
    }
}

pub(super) unsafe extern "C" fn on_gallery_row_clicked(_w: *mut c_void, data: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    let idx = data as usize;
    let Some(ent) = ui.browse_entries.get(idx).cloned() else {
        return;
    };
    if ent.kind == MediaKind::Directory {
        ui.browse_dir = ent.path;
        ui.selected_entry_idx = None;
        refresh_gallery_list(ui, None, false);
    } else {
        ui.selected_entry_idx = Some(idx);
        refresh_gallery_list(ui, Some(&ent.path), false);
    }
}

unsafe fn step_gallery_media(ui: &mut CameraGuiState, delta: isize) {
    let media: Vec<usize> = ui
        .browse_entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind != MediaKind::Directory)
        .map(|(i, _)| i)
        .collect();
    if media.is_empty() {
        return;
    }
    let cur_pos = ui
        .selected_entry_idx
        .and_then(|s| media.iter().position(|&m| m == s))
        .unwrap_or(0) as isize;
    let len = media.len() as isize;
    let next_pos = ((cur_pos + delta) % len + len) % len;
    let target_idx = media[next_pos as usize];
    if let Some(path) = ui.browse_entries.get(target_idx).map(|e| e.path.clone()) {
        ui.selected_entry_idx = Some(target_idx);
        refresh_gallery_list(ui, Some(&path), false);
    }
}

pub(super) unsafe extern "C" fn on_vid_play_clicked(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        toggle_video_play_pause(ui);
    }
}

pub(super) unsafe extern "C" fn on_vid_restart_clicked(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        if ui.video_reader.is_some() {
            ui.video_playing = false;
            ui.video_play_started_at = None;
            ui.video_play_start_frame = 0;
            render_video_frame_at(ui, 0);
        }
    }
}

pub(super) unsafe extern "C" fn on_vid_seek_changed(scale: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if ui.updating_ui || ui.video_reader.is_none() {
        return;
    }
    let idx = gtk_range_get_value(scale).round().max(0.0) as usize;
    render_video_frame_at(ui, idx);
    if ui.video_playing {
        ui.video_play_started_at = Some(Instant::now());
        ui.video_play_start_frame = ui.video_frame_idx;
    }
}

pub(super) unsafe extern "C" fn on_vid_loop_toggled(chk: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        ui.video_loop = gtk_toggle_button_get_active(chk) != 0;
    }
}

pub(super) unsafe extern "C" fn on_prev_clicked(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        step_gallery_media(ui, -1);
    }
}

pub(super) unsafe extern "C" fn on_next_clicked(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        step_gallery_media(ui, 1);
    }
}

pub(super) unsafe extern "C" fn on_zoom_out(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        ui.preview_zoom = (ui.preview_zoom / 1.25).clamp(0.2, 6.0);
        gtk_widget_queue_draw(ui.preview_area);
    }
}

pub(super) unsafe extern "C" fn on_zoom_fit(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        ui.preview_zoom = 1.0;
        gtk_widget_queue_draw(ui.preview_area);
    }
}

pub(super) unsafe extern "C" fn on_zoom_in(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        ui.preview_zoom = (ui.preview_zoom * 1.25).clamp(0.2, 6.0);
        gtk_widget_queue_draw(ui.preview_area);
    }
}

pub(super) unsafe extern "C" fn on_rotate_90(_w: *mut c_void, _d: *mut c_void) {
    if let Some(ui) = gui_mut() {
        // GdkPixbuf rotation angles are counter-clockwise; +270 deg = 90 deg clockwise.
        ui.preview_rotation_deg = (ui.preview_rotation_deg + 270) % 360;
        gtk_widget_queue_draw(ui.preview_area);
    }
}

pub(super) unsafe extern "C" fn on_set_wallpaper_clicked(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if let Some(ent) = ui.selected_entry_idx.and_then(|i| ui.browse_entries.get(i)) {
        if ent.kind == MediaKind::Image {
            let path_s = ent.path.to_string_lossy().into_owned();
            let _ = Command::new("/usr/local/bin/bes-theme-manager")
                .args(["--wallpaper", &path_s])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            set_lbl(
                ui.lbl_preview_meta,
                &format!("Applied desktop wallpaper: {}", ent.name),
            );
        }
    }
}

pub(super) unsafe extern "C" fn on_open_folder_clicked(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    let dir_s = ui.browse_dir.to_string_lossy().into_owned();
    let _ = Command::new("/usr/local/bin/aronnax")
        .arg(&dir_s)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub(super) unsafe extern "C" fn on_delete_clicked(_w: *mut c_void, _d: *mut c_void) {
    let Some(ui) = gui_mut() else { return };
    if let Some(ent) = ui
        .selected_entry_idx
        .and_then(|i| ui.browse_entries.get(i))
        .cloned()
    {
        if ent.kind != MediaKind::Directory {
            stop_video_playback(ui);
            let _ = move_to_trash(&ent.path);
            ui.selected_entry_idx = None;
            refresh_gallery_list(ui, None, false);
        }
    }
}
