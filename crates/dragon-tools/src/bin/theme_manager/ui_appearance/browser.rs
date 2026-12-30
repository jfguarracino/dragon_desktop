//! Appearance UI state, segmented pill sync, background preview rendering, and file browser list.

use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;

use dragon_common::accent::{is_system_accent_svg, recolor_system_svg_bytes, AccentColor};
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
    pub(super) switch_dark_mode: *mut c_void,
    pub(super) switch_glass_mode: *mut c_void,
    pub(super) switch_active_border: *mut c_void,
    pub(super) img_accent_swatch: *mut c_void,
    pub(super) lbl_accent_btn: *mut c_void,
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

unsafe fn sync_switch_if_needed(sw: *mut c_void, expected: bool) {
    if !sw.is_null() && (gtk_switch_get_active(sw) != 0) != expected {
        gtk_switch_set_active(sw, i32::from(expected));
    }
}

pub(super) unsafe fn sync_theme_labels(s: &mut AppearanceUiState) {
    s.is_syncing = true;
    sync_switch_if_needed(s.switch_dark_mode, s.session.pending_dark);
    sync_switch_if_needed(s.switch_glass_mode, s.session.pending_glass);
    sync_switch_if_needed(s.switch_active_border, s.session.pending_active_border);
    s.is_syncing = false;

    let badge_text = match (s.session.pending_dark, s.session.pending_glass) {
        (false, false) => "Solid Light",
        (true, false) => "Solid Dark",
        (false, true) => "Glass Light",
        (true, true) => "Glass Dark",
    };
    gtk_label_set_text(s.lbl_active_theme_badge, cstr(badge_text).as_ptr());
    refresh_accent_swatch_image(
        s.img_accent_swatch,
        s.session.pending_accent,
        s.session.pending_dark,
        18,
        false,
    );
    if !s.lbl_accent_btn.is_null() {
        let lbl = format!("Color · {}", s.session.pending_accent.short_label());
        gtk_label_set_text(s.lbl_accent_btn, cstr(&lbl).as_ptr());
    }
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

    let is_svg = img_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    let pb = if is_svg
        && s.session.pending_accent != AccentColor::Teal
        && is_system_accent_svg(&path_str)
    {
        if let Ok(raw) = fs::read(&img_path) {
            let recolored =
                recolor_system_svg_bytes(&raw, s.session.pending_accent, s.session.pending_dark);
            let (tw, th) = match dims {
                Some((ow, oh)) => {
                    let sc = (360.0 / ow as f64).min(168.0 / oh as f64);
                    (((ow as f64) * sc).round().max(1.0) as i32, ((oh as f64) * sc).round().max(1.0) as i32)
                }
                None => (299, 168),
            };
            load_svg_bytes_as_pixbuf_size(&recolored, tw, th)
        } else {
            gdk_pixbuf_new_from_file_at_scale(c_path.as_ptr(), 360, 168, 1, std::ptr::null_mut())
        }
    } else {
        gdk_pixbuf_new_from_file_at_scale(c_path.as_ptr(), 360, 168, 1, std::ptr::null_mut())
    };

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
    rebuild_file_browser_list_for(s);
}

pub(super) unsafe fn rebuild_file_browser_list_for(s: &mut AppearanceUiState) {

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
            BrowserItemKind::Directory => (&["icon-folder.svg"], "📁"),
            BrowserItemKind::Image => (&["icon-image-file.svg"], "▣"),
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
    accent: AccentColor,
) {
    match s
        .session
        .apply_live_theme_toggles(dark_enabled, glass_enabled, active_border, accent)
    {
        Ok(_) => {
            apply_besos_theme();
            apply_appearance_css(
                s.css_provider,
                s.session.applied.is_dark(),
                s.session.applied.is_glass(),
                s.session.applied.accent_color(),
            );
            sync_theme_labels(s);
            let _ = update_background_preview(s);
            rebuild_file_browser_list_for(s);
            sync_action_buttons(s);
            let target_theme = theme_for_appearance_toggles(dark_enabled, glass_enabled);
            let border_note = if active_border {
                " · Active Focus Border On"
            } else {
                ""
            };
            let msg = if s.session.has_uncommitted_theme_change() {
                format!(
                    "Live preview: {} · {}{border_note} — click Save to keep or Cancel to revert.",
                    target_theme.name,
                    accent.short_label()
                )
            } else {
                format!(
                    "{} · {}{border_note} is currently saved.",
                    target_theme.name,
                    accent.short_label()
                )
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
