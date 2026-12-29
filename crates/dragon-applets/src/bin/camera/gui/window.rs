//! Top-level GTK3 window assembly, theme CSS, initial gallery path resolution, and event loop.

use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use dragon_ui::gtk_sys::*;

use crate::gallery::{
    default_photo_dir, home_dir, is_image_path, is_video_path, scan_media_directory,
};
use crate::v4l2::Resolution;

use super::cam_callbacks::{
    on_camera_window_destroy, on_controls_toggle_clicked, on_refresh_clicked,
    on_tab_browse_clicked, on_tab_cam_clicked, on_window_key_press,
};
use super::camera_ctrl::refresh_cameras_ui;
use super::canvas::on_frame_timer;
use super::gallery_view::refresh_gallery_list;
use super::pages::{build_camera_page, build_gallery_page};
use super::state::{
    connect_draw_signal, connect_signal, gui_mut, set_gui_state, switch_tab, CameraGuiState,
    CaptureMode,
};

unsafe fn install_camera_css() {
    let extra_css = c".record-active-btn, button.record-active-btn, button.record-active-btn:hover, button.record-active-btn:focus, button.record-active-btn:active { background: #DC2626; background-color: #DC2626; background-image: none; color: #FFFFFF; border-color: #991B1B; font-weight: 800; }\n.section-title { font-size: 13px; font-weight: 800; }\nbutton.cam-compact-btn { padding: 4px 12px; min-height: 26px; font-size: 12px; }\n";
    let prov = gtk_css_provider_new();
    gtk_css_provider_load_from_data(prov, extra_css.as_ptr(), -1, std::ptr::null_mut());
    let dpy = gdk_display_get_default();
    if !dpy.is_null() {
        let scr = gdk_display_get_default_screen(dpy);
        if !scr.is_null() {
            gtk_style_context_add_provider_for_screen(
                scr,
                prov,
                GTK_STYLE_PROVIDER_PRIORITY_USER + 10,
            );
        }
    }
}

unsafe fn load_window_icon(win: *mut c_void) -> Option<String> {
    let ip = dragon_common::paths::resolve_icon_svg("icon-camera");
    if Path::new(&ip).exists() {
        gtk_window_set_icon_from_file(win, cstr(&ip).as_ptr(), std::ptr::null_mut());
        return Some(ip);
    }
    None
}

struct TopBarWidgets {
    bar: *mut c_void,
    lbl_top_status: *mut c_void,
    btn_tab_cam: *mut c_void,
    btn_tab_browse: *mut c_void,
}

unsafe fn build_top_bar(loaded_icon: Option<&str>) -> TopBarWidgets {
    let null = std::ptr::null_mut();
    let top_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    if let Some(ip) = loaded_icon {
        let pb = gdk_pixbuf_new_from_file_at_scale(
            cstr(ip).as_ptr(),
            40,
            40,
            1,
            std::ptr::null_mut(),
        );
        if !pb.is_null() {
            let img = gtk_image_new_from_pixbuf(pb);
            gtk_box_pack_start(top_bar, img, 0, 0, 0);
            g_object_unref(pb);
        }
    }

    let title_col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 1);
    let lbl_title = gtk_label_new(c"Camera".as_ptr());
    set_css_class(lbl_title, "header-title", true);
    gtk_label_set_xalign(lbl_title, 0.0);
    gtk_box_pack_start(title_col, lbl_title, 0, 0, 0);

    let lbl_top_status = gtk_label_new(c"Initializing camera...".as_ptr());
    set_css_class(lbl_top_status, "header-sub", true);
    gtk_label_set_xalign(lbl_top_status, 0.0);
    gtk_box_pack_start(title_col, lbl_top_status, 0, 0, 0);
    gtk_box_pack_start(top_bar, title_col, 1, 1, 0);

    let mode_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    let btn_tab_cam = gtk_button_new_with_label(c"Camera".as_ptr());
    let btn_tab_browse = gtk_button_new_with_label(c"Gallery".as_ptr());
    connect_signal(btn_tab_cam, c"clicked", on_tab_cam_clicked, null);
    connect_signal(btn_tab_browse, c"clicked", on_tab_browse_clicked, null);
    gtk_box_pack_start(mode_box, btn_tab_cam, 0, 0, 0);
    gtk_box_pack_start(mode_box, btn_tab_browse, 0, 0, 0);
    gtk_box_pack_start(top_bar, mode_box, 0, 0, 0);

    let btn_controls = gtk_button_new_with_label(c"Controls".as_ptr());
    connect_signal(btn_controls, c"clicked", on_controls_toggle_clicked, null);
    gtk_box_pack_end(top_bar, btn_controls, 0, 0, 0);

    let btn_refresh = gtk_button_new_with_label(c"Refresh".as_ptr());
    connect_signal(btn_refresh, c"clicked", on_refresh_clicked, null);
    gtk_box_pack_end(top_bar, btn_refresh, 0, 0, 0);

    TopBarWidgets {
        bar: top_bar,
        lbl_top_status,
        btn_tab_cam,
        btn_tab_browse,
    }
}

fn resolve_initial_browse_location(initial_path: Option<PathBuf>) -> (PathBuf, Option<PathBuf>) {
    if let Some(p) = initial_path {
        if p.is_dir() {
            return (p, None);
        }
        if p.is_file() && (is_image_path(&p) || is_video_path(&p)) {
            let dir = p
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(default_photo_dir);
            return (dir, Some(p));
        }
        return (default_photo_dir(), None);
    }

    let cam_dir = default_photo_dir();
    let _ = fs::create_dir_all(&cam_dir);
    if scan_media_directory(&cam_dir, "", true).is_empty() {
        let pics = home_dir().join("Pictures");
        if pics.is_dir() && !scan_media_directory(&pics, "", true).is_empty() {
            (pics, None)
        } else if Path::new("/usr/share/backgrounds/besos").is_dir() {
            (PathBuf::from("/usr/share/backgrounds/besos"), None)
        } else {
            (cam_dir, None)
        }
    } else {
        (cam_dir, None)
    }
}

pub fn launch_gui(start_browse: bool, initial_path: Option<PathBuf>) {
    unsafe {
        let null = std::ptr::null_mut();
        apply_besos_theme();
        install_camera_css();

        let win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(win);
        gtk_window_set_title(win, c"Camera".as_ptr());
        gtk_window_set_default_size(win, 1040, 645);
        gtk_window_set_position(win, GTK_WIN_POS_CENTER);
        gtk_container_set_border_width(win, 12);

        let loaded_icon = load_window_icon(win);
        connect_signal(win, c"destroy", on_camera_window_destroy, null);
        connect_draw_signal(win, c"key-press-event", on_window_key_press, null);

        let root_scroll = gtk_scrolled_window_new(null, null);
        gtk_scrolled_window_set_policy(root_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_container_add(win, root_scroll);

        let root = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        gtk_container_add(root_scroll, root);

        let top = build_top_bar(loaded_icon.as_deref());
        gtk_box_pack_start(root, top.bar, 0, 0, 0);

        let notebook = gtk_notebook_new();
        gtk_notebook_set_show_tabs(notebook, 0);
        gtk_notebook_set_show_border(notebook, 0);
        gtk_widget_set_vexpand(notebook, 1);
        gtk_box_pack_start(root, notebook, 1, 1, 0);

        let (cam_page, cam_w) = build_camera_page();
        gtk_notebook_append_page(notebook, cam_page, gtk_label_new(c"Camera".as_ptr()));

        let (browse_page, gal_w) = build_gallery_page();
        gtk_notebook_append_page(notebook, browse_page, gtk_label_new(c"Gallery".as_ptr()));

        let has_initial_path = initial_path.is_some();
        let (init_browse_dir, init_select_file) = resolve_initial_browse_location(initial_path);
        let init_tab = if start_browse || has_initial_path { 1 } else { 0 };

        set_gui_state(Some(Box::new(CameraGuiState {
            window_open: true,
            updating_ui: false,
            active_tab: init_tab,
            notebook,
            btn_tab_cam: top.btn_tab_cam,
            btn_tab_browse: top.btn_tab_browse,
            lbl_top_status: top.lbl_top_status,
            cameras: Vec::new(),
            selected_cam_idx: 0,
            selected_res: Resolution { width: 0, height: 0 },
            selected_pixfmt: None,
            format_options: Vec::new(),
            last_shown_format: None,
            stream: None,
            capture_mode: CaptureMode::Photo,
            mirror_enabled: true,
            grid_enabled: false,
            controls_visible: false,
            last_frame_seq: 0,
            display_w: 0,
            display_h: 0,
            display_rgb: Vec::new(),
            display_pixbuf: null,
            shutter_flash_until: None,
            recorder: None,
            last_saved_path: None,
            last_hotplug_check: Instant::now(),
            last_device_sig: String::new(),
            no_camera_hint: String::new(),
            combo_cam: cam_w.combo_cam,
            combo_res: cam_w.combo_res,
            combo_fmt: cam_w.combo_fmt,
            viewfinder_area: cam_w.viewfinder_area,
            controls_panel: cam_w.controls_panel,
            controls_inner: cam_w.controls_inner,
            ctrl_refs: Vec::new(),
            btn_mode_photo: cam_w.btn_mode_photo,
            btn_mode_video: cam_w.btn_mode_video,
            btn_capture: cam_w.btn_capture,
            btn_open_last: cam_w.btn_open_last,
            lbl_cam_feedback: cam_w.lbl_cam_feedback,
            lbl_driver_info: cam_w.lbl_driver_info,
            browse_dir: init_browse_dir,
            browse_filter: String::new(),
            browse_entries: Vec::new(),
            selected_entry_idx: None,
            preview_base_pixbuf: null,
            preview_zoom: 1.0,
            preview_rotation_deg: 0,
            preview_dims: None,
            video_reader: None,
            video_playing: false,
            video_loop: false,
            video_frame_idx: 0,
            video_play_started_at: None,
            video_play_start_frame: 0,
            video_error: None,
            lbl_browse_path: gal_w.lbl_browse_path,
            entry_search: gal_w.entry_search,
            list_wrap: gal_w.list_wrap,
            list_box: gal_w.list_box,
            preview_area: gal_w.preview_area,
            video_bar: gal_w.video_bar,
            btn_vid_play: gal_w.btn_vid_play,
            scale_vid_seek: gal_w.scale_vid_seek,
            lbl_vid_time: gal_w.lbl_vid_time,
            lbl_preview_meta: gal_w.lbl_preview_meta,
            btn_prev: gal_w.btn_prev,
            btn_next: gal_w.btn_next,
            btn_set_wp: gal_w.btn_set_wp,
            btn_delete: gal_w.btn_delete,
        })));

        gtk_widget_show_all(win);
        if let Some(ui) = gui_mut() {
            gtk_widget_set_visible(ui.controls_panel, 0);
            gtk_widget_set_visible(ui.video_bar, 0);
            refresh_cameras_ui(ui);
            switch_tab(ui, init_tab);
            if let Some(sel) = init_select_file {
                let auto_play = is_video_path(&sel);
                refresh_gallery_list(ui, Some(&sel), auto_play);
            }
        }

        // Pump live camera frames (~30 fps) into the Cairo viewfinder & AVI recorder.
        g_timeout_add(33, Some(on_frame_timer), null);

        gtk_main();
        set_gui_state(None);
    }
}
