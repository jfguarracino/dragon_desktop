//! Appearance UI state, segmented pill sync, background preview rendering, and file browser list.

use std::ffi::c_void;
use std::path::PathBuf;

use dragon_common::icon_color::AronnaxIconColor;
use dragon_ui::gtk_sys::*;

use super::callbacks::on_browser_item_clicked;
use super::css::apply_appearance_css;
use super::model::{
    format_image_meta, list_directory_images, theme_for_appearance_toggles, AppearanceActionState,
    BrowserItem, BrowserItemKind,
};

pub(super) struct AppearanceUiState {
    pub(super) session: AppearanceActionState,
    pub(super) icon_color: AronnaxIconColor,
    pub(super) is_syncing: bool,
    pub(super) current_dir: PathBuf,
    pub(super) search_query: String,
    pub(super) items: Vec<BrowserItem>,

    pub(super) window: *mut c_void,
    pub(super) btn_light: *mut c_void,
    pub(super) btn_dark: *mut c_void,
    pub(super) btn_solid: *mut c_void,
    pub(super) btn_glass: *mut c_void,
    pub(super) btn_border_off: *mut c_void,
    pub(super) btn_border_on: *mut c_void,
    pub(super) lbl_active_theme_badge: *mut c_void,
    pub(super) lbl_current_dir: *mut c_void,
    pub(super) lbl_item_count: *mut c_void,
    pub(super) entry_search: *mut c_void,
    pub(super) file_list_box: *mut c_void,
    pub(super) row_widgets: Vec<*mut c_void>,
    pub(super) img_preview: *mut c_void,
    pub(super) lbl_preview_badge: *mut c_void,
    pub(super) lbl_preview_name: *mut c_void,
    pub(super) lbl_preview_meta: *mut c_void,
    pub(super) btn_cancel: *mut c_void,
    pub(super) btn_apply: *mut c_void,
    pub(super) btn_save: *mut c_void,
    pub(super) lbl_status: *mut c_void,
    pub(super) css_provider: *mut c_void,
}

pub(super) static mut APPEARANCE_UI: Option<AppearanceUiState> = None;

pub(super) unsafe fn sync_action_buttons(s: &AppearanceUiState) {
    gtk_widget_set_sensitive(s.btn_cancel, 1);
    gtk_widget_set_sensitive(s.btn_apply, i32::from(s.session.can_apply()));
    gtk_widget_set_sensitive(s.btn_save, i32::from(s.session.can_save()));
}

unsafe fn set_segmented_pair_state(off_btn: *mut c_void, on_btn: *mut c_void, on_active: bool) {
    set_css_class(off_btn, "dragon-seg-btn-active", !on_active);
    set_css_class(on_btn, "dragon-seg-btn-active", on_active);
}

pub(super) unsafe fn sync_theme_labels(s: &AppearanceUiState) {
    set_segmented_pair_state(s.btn_light, s.btn_dark, s.session.pending_dark);
    set_segmented_pair_state(s.btn_solid, s.btn_glass, s.session.pending_glass);
    set_segmented_pair_state(
        s.btn_border_off,
        s.btn_border_on,
        s.session.pending_active_border,
    );

    let badge_text = match (s.session.pending_dark, s.session.pending_glass) {
        (false, false) => "Solid Light",
        (true, false) => "Solid Dark",
        (false, true) => "Glass Light",
        (true, true) => "Glass Dark",
    };
    gtk_label_set_text(s.lbl_active_theme_badge, cstr(badge_text).as_ptr());
}

unsafe fn set_preview_badge(badge: *mut c_void, text: &str, active: bool) {
    gtk_label_set_text(badge, cstr(text).as_ptr());
    set_css_class(badge, "appearance-badge-active", active);
    set_css_class(badge, "appearance-badge", !active);
}

pub(super) unsafe fn update_background_preview(s: &mut AppearanceUiState) -> bool {
    let Some(img_path) = s.session.selected_image.clone() else {
        s.session.selected_image_valid = true;
        gtk_image_clear(s.img_preview);
        gtk_label_set_text(s.lbl_preview_name, c"No image selected".as_ptr());
        gtk_label_set_text(
            s.lbl_preview_meta,
            c"Select an image file on the left to preview it before clicking Apply or Save."
                .as_ptr(),
        );
        set_preview_badge(s.lbl_preview_badge, "No Preview", false);
        sync_action_buttons(s);
        return false;
    };

    let path_str = img_path.to_string_lossy();
    let c_path = cstr(&path_str);

    let mut orig_w: i32 = 0;
    let mut orig_h: i32 = 0;
    let info = gdk_pixbuf_get_file_info(c_path.as_ptr(), &mut orig_w, &mut orig_h);
    let dims = (!info.is_null() && orig_w > 0 && orig_h > 0).then_some((orig_w, orig_h));

    let pb =
        gdk_pixbuf_new_from_file_at_scale(c_path.as_ptr(), 380, 185, 1, std::ptr::null_mut());

    let (fname, detail) = format_image_meta(&img_path, dims);
    let markup = format!("<b>{}</b>", escape_markup(&fname));
    gtk_label_set_markup(s.lbl_preview_name, cstr(&markup).as_ptr());

    if !pb.is_null() {
        s.session.selected_image_valid = true;
        gtk_image_set_from_pixbuf(s.img_preview, pb);
        g_object_unref(pb);
        gtk_label_set_text(s.lbl_preview_meta, cstr(&detail).as_ptr());

        if s.session.is_applied_wallpaper(&img_path) {
            set_preview_badge(s.lbl_preview_badge, "✓ Active Background", true);
        } else {
            set_preview_badge(s.lbl_preview_badge, "Preview", false);
        }
        sync_action_buttons(s);
        true
    } else {
        s.session.selected_image_valid = false;
        gtk_image_clear(s.img_preview);
        gtk_label_set_text(
            s.lbl_preview_meta,
            c"Unable to decode this image file for preview.".as_ptr(),
        );
        set_preview_badge(s.lbl_preview_badge, "Unreadable", false);
        sync_action_buttons(s);
        false
    }
}

pub(super) unsafe fn rebuild_file_browser_list() {
    let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) else {
        return;
    };

    for w in s.row_widgets.drain(..) {
        gtk_widget_destroy(w);
    }

    let c_dir = cstr(&s.current_dir.display().to_string());
    gtk_label_set_text(s.lbl_current_dir, c_dir.as_ptr());
    gtk_widget_set_tooltip_text(s.lbl_current_dir, c_dir.as_ptr());

    s.items = list_directory_images(&s.current_dir, &s.search_query);
    let img_count = s
        .items
        .iter()
        .filter(|it| it.kind == BrowserItemKind::Image)
        .count();
    let dir_count = s.items.len() - img_count;
    let count_label = match (img_count, dir_count) {
        (1, 0) => "1 image".to_string(),
        (n, 0) => format!("{n} images"),
        (0, 1) => "1 folder".to_string(),
        (0, d) => format!("{d} folders"),
        (n, d) => format!("{n} images, {d} folders"),
    };
    gtk_label_set_text(s.lbl_item_count, cstr(&count_label).as_ptr());

    if s.items.is_empty() {
        let empty_text = if s.search_query.trim().is_empty() {
            "No folders or image files here."
        } else {
            "No matching folders or images."
        };
        let lbl = gtk_label_new(cstr(empty_text).as_ptr());
        gtk_label_set_xalign(lbl, 0.0);
        set_css_class(lbl, "appearance-path", true);
        gtk_box_pack_start(s.file_list_box, lbl, 0, 0, 8);
        s.row_widgets.push(lbl);
        gtk_widget_show_all(s.file_list_box);
        return;
    }

    for (idx, item) in s.items.iter().enumerate() {
        let btn = gtk_button_new();
        gtk_button_set_relief(btn, 2); // GTK_RELIEF_NONE
        set_css_class(btn, "appearance-row", true);

        let is_selected = item.kind == BrowserItemKind::Image
            && s.session.selected_image.as_ref() == Some(&item.path);
        if is_selected {
            set_css_class(btn, "appearance-row-selected", true);
        }

        let row_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        gtk_container_add(btn, row_box);

        let (icons, fallback_glyph): (&[&str], &str) = match item.kind {
            BrowserItemKind::Directory => (&["icon-folder.svg", "icon-folder.png"], "📁"),
            BrowserItemKind::Image => (&["icon-image-file.svg", "icon-image-file.png"], "▣"),
        };
        let icon_w = load_scaled_icon_widget(icons, 18)
            .unwrap_or_else(|| gtk_label_new(cstr(fallback_glyph).as_ptr()));
        gtk_box_pack_start(row_box, icon_w, 0, 0, 0);

        let display_name = match item.kind {
            BrowserItemKind::Directory => format!("{}/", item.name),
            BrowserItemKind::Image => item.name.clone(),
        };
        let lbl = gtk_label_new(cstr(&display_name).as_ptr());
        gtk_label_set_xalign(lbl, 0.0);
        gtk_label_set_ellipsize(lbl, PANGO_ELLIPSIZE_END);
        gtk_label_set_max_width_chars(lbl, 28);
        gtk_box_pack_start(row_box, lbl, 1, 1, 0);

        gtk_widget_set_tooltip_text(btn, cstr(&item.path.to_string_lossy()).as_ptr());
        g_signal_connect_data(
            btn,
            c"clicked".as_ptr(),
            Some(to_g_callback(on_browser_item_clicked)),
            (idx + 1) as *mut c_void,
            None,
            0,
        );

        gtk_box_pack_start(s.file_list_box, btn, 0, 0, 0);
        s.row_widgets.push(btn);
    }

    gtk_widget_show_all(s.file_list_box);
}

pub(super) unsafe fn navigate_to_directory(dir: PathBuf) {
    let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) else {
        return;
    };
    if !dir.is_dir() {
        return;
    }
    s.current_dir = dir;
    s.search_query.clear();
    s.is_syncing = true;
    gtk_entry_set_text(s.entry_search, c"".as_ptr());
    s.is_syncing = false;
    rebuild_file_browser_list();
}

pub(super) unsafe fn apply_live_appearance_toggles(
    s: &mut AppearanceUiState,
    dark_enabled: bool,
    glass_enabled: bool,
    active_border: bool,
) {
    match s
        .session
        .apply_live_theme_toggles(dark_enabled, glass_enabled, active_border)
    {
        Ok(_) => {
            apply_besos_theme();
            apply_appearance_css(
                s.css_provider,
                s.session.applied.is_dark(),
                s.session.applied.is_glass(),
            );
            sync_theme_labels(s);
            sync_action_buttons(s);
            let target_theme = theme_for_appearance_toggles(dark_enabled, glass_enabled);
            let border_note = if active_border {
                " · Active Focus Border On"
            } else {
                ""
            };
            let msg = if s.session.has_uncommitted_theme_change() {
                format!(
                    "Live preview: {}{border_note} — click Save to keep or Cancel to revert.",
                    target_theme.name
                )
            } else {
                format!("{}{border_note} is currently saved.", target_theme.name)
            };
            gtk_label_set_text(s.lbl_status, cstr(&msg).as_ptr());
        }
        Err(e) => {
            sync_theme_labels(s);
            sync_action_buttons(s);
            gtk_label_set_text(
                s.lbl_status,
                cstr(&format!("⚠ Failed to update live theme: {e}")).as_ptr(),
            );
        }
    }
}
