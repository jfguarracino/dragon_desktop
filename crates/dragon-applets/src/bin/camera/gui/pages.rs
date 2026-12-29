//! Notebook page builders for the Camera tab (Page 0) and Gallery tab (Page 1).

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;

use super::cam_callbacks::*;
use super::canvas::{on_preview_draw, on_viewfinder_draw};
use super::gallery_callbacks::*;
use super::state::{connect_draw_signal, connect_signal};

pub(super) struct CameraPageWidgets {
    pub(super) combo_cam: *mut c_void,
    pub(super) combo_res: *mut c_void,
    pub(super) combo_fmt: *mut c_void,
    pub(super) viewfinder_area: *mut c_void,
    pub(super) controls_panel: *mut c_void,
    pub(super) controls_inner: *mut c_void,
    pub(super) btn_mode_photo: *mut c_void,
    pub(super) btn_mode_video: *mut c_void,
    pub(super) btn_capture: *mut c_void,
    pub(super) btn_open_last: *mut c_void,
    pub(super) lbl_cam_feedback: *mut c_void,
    pub(super) lbl_driver_info: *mut c_void,
}

pub(super) struct GalleryPageWidgets {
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

pub(super) unsafe fn build_camera_page() -> (*mut c_void, CameraPageWidgets) {
    let null = std::ptr::null_mut();
    let cam_page = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
    gtk_container_set_border_width(cam_page, 6);

    let cam_toolbar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    let combo_cam = gtk_combo_box_text_new();
    gtk_widget_set_hexpand(combo_cam, 1);
    connect_signal(combo_cam, c"changed", on_cam_changed, null);
    gtk_box_pack_start(cam_toolbar, combo_cam, 1, 1, 0);

    let combo_res = gtk_combo_box_text_new();
    gtk_widget_set_size_request(combo_res, 104, -1);
    connect_signal(combo_res, c"changed", on_res_changed, null);
    gtk_box_pack_start(cam_toolbar, combo_res, 0, 0, 0);

    let combo_fmt = gtk_combo_box_text_new();
    gtk_widget_set_size_request(combo_fmt, 78, -1);
    gtk_widget_set_tooltip_text(
        combo_fmt,
        c"Camera pixel format (Auto selects cleanest native format)".as_ptr(),
    );
    connect_signal(combo_fmt, c"changed", on_fmt_changed, null);
    gtk_box_pack_start(cam_toolbar, combo_fmt, 0, 0, 0);

    let chk_mirror = gtk_check_button_new_with_label(c"Mirror".as_ptr());
    gtk_toggle_button_set_active(chk_mirror, 1);
    connect_signal(chk_mirror, c"toggled", on_mirror_toggled, null);
    gtk_box_pack_start(cam_toolbar, chk_mirror, 0, 0, 0);

    let chk_grid = gtk_check_button_new_with_label(c"Grid".as_ptr());
    connect_signal(chk_grid, c"toggled", on_grid_toggled, null);
    gtk_box_pack_start(cam_toolbar, chk_grid, 0, 0, 0);
    gtk_box_pack_start(cam_page, cam_toolbar, 0, 0, 0);

    let cam_mid = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    gtk_widget_set_vexpand(cam_mid, 1);

    let viewfinder_area = gtk_drawing_area_new();
    gtk_widget_set_hexpand(viewfinder_area, 1);
    gtk_widget_set_vexpand(viewfinder_area, 1);
    gtk_widget_set_size_request(viewfinder_area, 280, 200);
    connect_draw_signal(viewfinder_area, c"draw", on_viewfinder_draw, null);
    gtk_box_pack_start(cam_mid, viewfinder_area, 1, 1, 0);

    let controls_panel = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
    set_css_class(controls_panel, "card", true);
    gtk_widget_set_size_request(controls_panel, 240, -1);
    let lbl_c_hdr = gtk_label_new(c"Camera Hardware Controls".as_ptr());
    set_css_class(lbl_c_hdr, "section-title", true);
    gtk_label_set_xalign(lbl_c_hdr, 0.0);
    gtk_box_pack_start(controls_panel, lbl_c_hdr, 0, 0, 0);
    let controls_scroll = gtk_scrolled_window_new(null, null);
    gtk_scrolled_window_set_policy(controls_scroll, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    gtk_widget_set_vexpand(controls_scroll, 1);
    let controls_wrap = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
    let controls_inner = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
    gtk_box_pack_start(controls_wrap, controls_inner, 0, 0, 0);
    gtk_container_add(controls_scroll, controls_wrap);
    gtk_box_pack_start(controls_panel, controls_scroll, 1, 1, 0);
    gtk_box_pack_end(cam_mid, controls_panel, 0, 0, 0);
    gtk_box_pack_start(cam_page, cam_mid, 1, 1, 0);

    let deck = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    let btn_mode_photo = gtk_button_new_with_label(c"Photo".as_ptr());
    let btn_mode_video = gtk_button_new_with_label(c"Video".as_ptr());
    connect_signal(btn_mode_photo, c"clicked", on_mode_photo_clicked, null);
    connect_signal(btn_mode_video, c"clicked", on_mode_video_clicked, null);
    gtk_box_pack_start(deck, btn_mode_photo, 0, 0, 0);
    gtk_box_pack_start(deck, btn_mode_video, 0, 0, 0);

    let btn_capture = gtk_button_new_with_label(c"Take Photo".as_ptr());
    gtk_widget_set_size_request(btn_capture, 180, 38);
    connect_signal(btn_capture, c"clicked", on_capture_clicked, null);
    gtk_box_pack_start(deck, btn_capture, 1, 0, 0);

    let btn_open_last = gtk_button_new_with_label(c"Open Last Capture".as_ptr());
    gtk_widget_set_sensitive(btn_open_last, 0);
    connect_signal(btn_open_last, c"clicked", on_open_last_clicked, null);
    gtk_box_pack_end(deck, btn_open_last, 0, 0, 0);
    gtk_box_pack_start(cam_page, deck, 0, 0, 0);

    let lbl_cam_feedback = gtk_label_new(c"".as_ptr());
    set_css_class(lbl_cam_feedback, "header-sub", true);
    gtk_label_set_xalign(lbl_cam_feedback, 0.0);
    gtk_label_set_ellipsize(lbl_cam_feedback, PANGO_ELLIPSIZE_END);
    gtk_box_pack_start(cam_page, lbl_cam_feedback, 0, 0, 0);

    let lbl_driver_info = gtk_label_new(c"".as_ptr());
    set_css_class(lbl_driver_info, "header-sub", true);
    gtk_label_set_xalign(lbl_driver_info, 0.0);
    gtk_label_set_ellipsize(lbl_driver_info, PANGO_ELLIPSIZE_END);
    gtk_box_pack_start(cam_page, lbl_driver_info, 0, 0, 0);

    (
        cam_page,
        CameraPageWidgets {
            combo_cam,
            combo_res,
            combo_fmt,
            viewfinder_area,
            controls_panel,
            controls_inner,
            btn_mode_photo,
            btn_mode_video,
            btn_capture,
            btn_open_last,
            lbl_cam_feedback,
            lbl_driver_info,
        },
    )
}

pub(super) unsafe fn build_gallery_page() -> (*mut c_void, GalleryPageWidgets) {
    let null = std::ptr::null_mut();
    let browse_page = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
    gtk_container_set_border_width(browse_page, 6);

    let quick_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    for (idx, lbl_s) in [
        "Camera Roll",
        "Videos",
        "Pictures",
        "Downloads",
        "Home",
        "Wallpapers",
    ]
    .iter()
    .enumerate()
    {
        let b = gtk_button_new_with_label(cstr(lbl_s).as_ptr());
        connect_signal(b, c"clicked", on_quick_folder_clicked, idx as *mut c_void);
        gtk_box_pack_start(quick_row, b, 0, 0, 0);
    }
    let btn_up = gtk_button_new_with_label(c"↑ Up".as_ptr());
    connect_signal(btn_up, c"clicked", on_folder_up_clicked, null);
    gtk_box_pack_start(quick_row, btn_up, 0, 0, 0);

    let entry_search = gtk_search_entry_new();
    gtk_entry_set_placeholder_text(entry_search, c"Filter photos & videos...".as_ptr());
    gtk_widget_set_size_request(entry_search, 120, -1);
    connect_signal(entry_search, c"changed", on_search_changed, null);
    gtk_box_pack_end(quick_row, entry_search, 0, 0, 0);

    let quick_hscroll = gtk_scrolled_window_new(null, null);
    gtk_scrolled_window_set_policy(quick_hscroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_NEVER);
    gtk_container_add(quick_hscroll, quick_row);
    gtk_box_pack_start(browse_page, quick_hscroll, 0, 0, 0);

    let lbl_browse_path = gtk_label_new(c"".as_ptr());
    set_css_class(lbl_browse_path, "header-sub", true);
    gtk_label_set_xalign(lbl_browse_path, 0.0);
    gtk_label_set_ellipsize(lbl_browse_path, PANGO_ELLIPSIZE_START);
    gtk_box_pack_start(browse_page, lbl_browse_path, 0, 0, 0);

    let split = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    gtk_widget_set_vexpand(split, 1);

    let list_scroll = gtk_scrolled_window_new(null, null);
    gtk_scrolled_window_set_policy(list_scroll, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    gtk_widget_set_size_request(list_scroll, 185, -1);
    let list_wrap = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    let list_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
    gtk_box_pack_start(list_wrap, list_box, 1, 1, 0);
    gtk_container_add(list_scroll, list_wrap);
    gtk_box_pack_start(split, list_scroll, 0, 0, 0);

    let right_col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
    gtk_widget_set_hexpand(right_col, 1);
    gtk_widget_set_vexpand(right_col, 1);

    let preview_area = gtk_drawing_area_new();
    gtk_widget_set_hexpand(preview_area, 1);
    gtk_widget_set_vexpand(preview_area, 1);
    gtk_widget_add_events(preview_area, GDK_BUTTON_PRESS_MASK);
    connect_draw_signal(preview_area, c"draw", on_preview_draw, null);
    connect_draw_signal(preview_area, c"button-press-event", on_preview_button_press, null);
    gtk_box_pack_start(right_col, preview_area, 1, 1, 0);

    let video_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    let btn_vid_play = gtk_button_new_with_label(c"▶ Play".as_ptr());
    gtk_widget_set_size_request(btn_vid_play, 96, -1);
    set_css_class(btn_vid_play, "accent-btn", true);
    connect_signal(btn_vid_play, c"clicked", on_vid_play_clicked, null);
    gtk_box_pack_start(video_bar, btn_vid_play, 0, 0, 0);

    let btn_vid_restart = gtk_button_new_with_label(c"↺ Restart".as_ptr());
    connect_signal(btn_vid_restart, c"clicked", on_vid_restart_clicked, null);
    gtk_box_pack_start(video_bar, btn_vid_restart, 0, 0, 0);

    let scale_vid_seek = gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, 0.0, 1.0, 1.0);
    gtk_scale_set_draw_value(scale_vid_seek, 0);
    gtk_widget_set_hexpand(scale_vid_seek, 1);
    connect_signal(scale_vid_seek, c"value-changed", on_vid_seek_changed, null);
    gtk_box_pack_start(video_bar, scale_vid_seek, 1, 1, 0);

    let lbl_vid_time = gtk_label_new(c"00:00 / 00:00".as_ptr());
    set_css_class(lbl_vid_time, "header-sub", true);
    gtk_widget_set_size_request(lbl_vid_time, 86, -1);
    gtk_box_pack_start(video_bar, lbl_vid_time, 0, 0, 0);

    let chk_vid_loop = gtk_check_button_new_with_label(c"Loop".as_ptr());
    connect_signal(chk_vid_loop, c"toggled", on_vid_loop_toggled, null);
    gtk_box_pack_end(video_bar, chk_vid_loop, 0, 0, 0);
    gtk_box_pack_start(right_col, video_bar, 0, 0, 0);

    let viewer_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 4);
    let btn_prev = gtk_button_new_with_label(c"◀ Prev".as_ptr());
    let btn_next = gtk_button_new_with_label(c"Next ▶".as_ptr());
    let btn_zout = gtk_button_new_with_label(c"−".as_ptr());
    let btn_zfit = gtk_button_new_with_label(c"Fit".as_ptr());
    let btn_zin = gtk_button_new_with_label(c"+".as_ptr());
    let btn_rot = gtk_button_new_with_label(c"Rotate 90°".as_ptr());
    let btn_set_wp = gtk_button_new_with_label(c"Set Wallpaper".as_ptr());
    let btn_open_dir = gtk_button_new_with_label(c"Open Folder".as_ptr());
    let btn_delete = gtk_button_new_with_label(c"Trash".as_ptr());

    for (btn, cb) in [
        (btn_prev, on_prev_clicked as unsafe extern "C" fn(*mut c_void, *mut c_void)),
        (btn_next, on_next_clicked),
        (btn_zout, on_zoom_out),
        (btn_zfit, on_zoom_fit),
        (btn_zin, on_zoom_in),
        (btn_rot, on_rotate_90),
        (btn_set_wp, on_set_wallpaper_clicked),
        (btn_open_dir, on_open_folder_clicked),
        (btn_delete, on_delete_clicked),
    ] {
        set_css_class(btn, "cam-compact-btn", true);
        connect_signal(btn, c"clicked", cb, null);
    }

    for b in [btn_prev, btn_next, btn_zout, btn_zfit, btn_zin, btn_rot] {
        gtk_box_pack_start(viewer_bar, b, 0, 0, 0);
    }
    gtk_box_pack_end(viewer_bar, btn_delete, 0, 0, 0);
    gtk_box_pack_end(viewer_bar, btn_open_dir, 0, 0, 0);
    gtk_box_pack_end(viewer_bar, btn_set_wp, 0, 0, 0);
    gtk_box_pack_start(right_col, viewer_bar, 0, 0, 0);

    let lbl_preview_meta = gtk_label_new(c"".as_ptr());
    set_css_class(lbl_preview_meta, "header-sub", true);
    gtk_label_set_xalign(lbl_preview_meta, 0.0);
    gtk_box_pack_start(right_col, lbl_preview_meta, 0, 0, 0);

    gtk_box_pack_start(split, right_col, 1, 1, 0);
    gtk_box_pack_start(browse_page, split, 1, 1, 0);

    (
        browse_page,
        GalleryPageWidgets {
            lbl_browse_path,
            entry_search,
            list_wrap,
            list_box,
            preview_area,
            video_bar,
            btn_vid_play,
            scale_vid_seek,
            lbl_vid_time,
            lbl_preview_meta,
            btn_prev,
            btn_next,
            btn_set_wp,
            btn_delete,
        },
    )
}
