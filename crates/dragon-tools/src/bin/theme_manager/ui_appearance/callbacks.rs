//! GTK signal callbacks and live-theme sync hook for the Appearance window.

use std::ffi::{c_void, CStr};
use std::path::Path;

use dragon_ui::gtk_sys::*;
use dragon_ui::system_status::{load_active_background, normalize_wallpaper_path};
use dragon_ui::theme_model::BesTheme;
use dragon_common::icon_color::load_aronnax_icon_color;

use super::browser::{
    apply_live_appearance_toggles, navigate_to_directory, rebuild_file_browser_list,
    rebuild_file_browser_list_for, sync_action_buttons, sync_theme_labels,
    update_background_preview, APPEARANCE_UI,
};
use super::color_dialog::open_accent_color_dialog;
use super::css::apply_appearance_css;
use super::model::{
    home_shortcut_dir, pictures_shortcut_dir, wallpapers_shortcut_dir, BrowserItemKind,
};

pub(super) unsafe extern "C" fn on_dark_mode_state_set(
    _widget: *mut c_void,
    state: gboolean,
    _data: *mut c_void,
) -> gboolean {
    let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) else {
        return 0;
    };
    if s.is_syncing {
        return 0;
    }
    let glass = s.session.pending_glass;
    let border = s.session.pending_active_border;
    let accent = s.session.pending_accent;
    apply_live_appearance_toggles(s, state != 0, glass, border, accent);
    0
}

pub(super) unsafe extern "C" fn on_glass_mode_state_set(
    _widget: *mut c_void,
    state: gboolean,
    _data: *mut c_void,
) -> gboolean {
    let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) else {
        return 0;
    };
    if s.is_syncing {
        return 0;
    }
    let dark = s.session.pending_dark;
    let border = s.session.pending_active_border;
    let accent = s.session.pending_accent;
    apply_live_appearance_toggles(s, dark, state != 0, border, accent);
    0
}

pub(super) unsafe extern "C" fn on_active_border_state_set(
    _widget: *mut c_void,
    state: gboolean,
    _data: *mut c_void,
) -> gboolean {
    let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) else {
        return 0;
    };
    if s.is_syncing {
        return 0;
    }
    let dark = s.session.pending_dark;
    let glass = s.session.pending_glass;
    let accent = s.session.pending_accent;
    apply_live_appearance_toggles(s, dark, glass, state != 0, accent);
    0
}

pub(super) unsafe extern "C" fn on_accent_color_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let (parent, accent, is_dark) = {
        let Some(ref s) = *std::ptr::addr_of!(APPEARANCE_UI) else {
            return;
        };
        (s.window, s.session.pending_accent, s.session.pending_dark)
    };
    open_accent_color_dialog(parent, accent, is_dark);
}

pub(super) unsafe extern "C" fn on_search_changed(_entry: *mut c_void, _data: *mut c_void) {
    let query = {
        let Some(ref s) = *std::ptr::addr_of!(APPEARANCE_UI) else {
            return;
        };
        if s.is_syncing {
            return;
        }
        let ptr = gtk_entry_get_text(s.entry_search);
        if ptr.is_null() {
            String::new()
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    };

    if let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) {
        s.search_query = query;
    }
    rebuild_file_browser_list();
}

pub(super) unsafe extern "C" fn on_nav_wallpapers(_btn: *mut c_void, _data: *mut c_void) {
    navigate_to_directory(wallpapers_shortcut_dir());
}

pub(super) unsafe extern "C" fn on_nav_pictures(_btn: *mut c_void, _data: *mut c_void) {
    navigate_to_directory(pictures_shortcut_dir());
}

pub(super) unsafe extern "C" fn on_nav_home(_btn: *mut c_void, _data: *mut c_void) {
    navigate_to_directory(home_shortcut_dir());
}

pub(super) unsafe extern "C" fn on_nav_up(_btn: *mut c_void, _data: *mut c_void) {
    let parent = {
        let Some(ref s) = *std::ptr::addr_of!(APPEARANCE_UI) else {
            return;
        };
        s.current_dir.parent().map(Path::to_path_buf)
    };
    if let Some(p) = parent {
        navigate_to_directory(p);
    }
}

pub(super) unsafe extern "C" fn on_browser_item_clicked(
    _btn: *mut c_void,
    user_data: *mut c_void,
) {
    let raw_idx = user_data as usize;
    if raw_idx == 0 {
        return;
    }
    let idx = raw_idx - 1;

    let clicked = {
        let Some(ref s) = *std::ptr::addr_of!(APPEARANCE_UI) else {
            return;
        };
        s.items.get(idx).cloned()
    };

    let Some(item) = clicked else {
        return;
    };

    match item.kind {
        BrowserItemKind::Directory => {
            navigate_to_directory(item.path);
        }
        BrowserItemKind::Image => {
            if let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) {
                s.session.selected_image = Some(item.path.clone());
                let decoded_ok = update_background_preview(s);
                let msg = if !decoded_ok {
                    format!(
                        "⚠ Could not decode '{}' — choose another image or click Cancel.",
                        item.name
                    )
                } else if s.session.is_applied_wallpaper(&item.path) {
                    format!("'{}' is already your active desktop background.", item.name)
                } else {
                    format!(
                        "Previewing '{}' — click Apply to test or Save to keep.",
                        item.name
                    )
                };
                gtk_label_set_text(s.lbl_status, cstr(&msg).as_ptr());
            }
            rebuild_file_browser_list();
        }
    }
}

pub(super) unsafe extern "C" fn on_cancel_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let win = {
        let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) else {
            return;
        };
        let _ = s.session.cancel_and_revert();
        s.window
    };
    if !win.is_null() {
        gtk_widget_destroy(win);
    }
}

pub(super) unsafe extern "C" fn on_apply_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) else {
        return;
    };
    match s.session.apply_pending() {
        Ok(changed) => {
            apply_besos_theme();
            apply_appearance_css(
                s.css_provider,
                s.session.applied.is_dark(),
                s.session.applied.is_glass(),
                s.session.applied.accent_color(),
            );
            sync_theme_labels(s);
            let _ = update_background_preview(s);
            let msg = if changed {
                "✓ Applied live — click Save to keep or Cancel to revert."
            } else {
                "Already up to date."
            };
            gtk_label_set_text(s.lbl_status, cstr(msg).as_ptr());
        }
        Err(e) => {
            gtk_label_set_text(
                s.lbl_status,
                cstr(&format!("⚠ Failed to apply appearance: {e}")).as_ptr(),
            );
        }
    }
}

pub(super) unsafe extern "C" fn on_save_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let close_win = {
        let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) else {
            return;
        };
        match s.session.save_and_commit() {
            Ok(_) => Some(s.window),
            Err(e) => {
                gtk_label_set_text(
                    s.lbl_status,
                    cstr(&format!("⚠ Failed to save appearance: {e}")).as_ptr(),
                );
                None
            }
        }
    };
    if let Some(win) = close_win {
        if !win.is_null() {
            gtk_widget_destroy(win);
        }
    }
}

pub(super) fn on_external_theme_changed(theme: &BesTheme) {
    unsafe {
        let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) else {
            return;
        };
        let dark = theme.is_dark();
        let glass = theme.is_glass();
        let border = theme.active_window_border;
        let accent = theme.accent_color();
        let mut rebuild_needed = false;
        if s.session.applied.is_dark() != dark
            || s.session.applied.is_glass() != glass
            || s.session.applied.has_active_window_border() != border
            || s.session.applied.accent_color() != accent
        {
            s.session.applied.theme = theme.clone();
            s.session.saved.theme = theme.clone();
            s.session.pending_dark = dark;
            s.session.pending_glass = glass;
            s.session.pending_active_border = border;
            s.session.pending_accent = accent;
            rebuild_needed = true;
            let _ = update_background_preview(s);
        }
        let ext_bg = load_active_background();
        if normalize_wallpaper_path(&ext_bg.wallpaper)
            != normalize_wallpaper_path(&s.session.applied.wallpaper)
        {
            s.session.applied.wallpaper = ext_bg.wallpaper.clone();
            s.session.applied.bg_color = ext_bg.color.clone();
            s.session.saved.wallpaper = ext_bg.wallpaper;
            s.session.saved.bg_color = ext_bg.color;
            s.session.last_applied_source = None;
            let _ = update_background_preview(s);
        }
        let new_icon_color = load_aronnax_icon_color();
        if s.icon_color != new_icon_color {
            s.icon_color = new_icon_color;
            rebuild_needed = true;
        }
        apply_appearance_css(
            s.css_provider,
            s.session.applied.is_dark(),
            s.session.applied.is_glass(),
            s.session.applied.accent_color(),
        );
        sync_theme_labels(s);
        sync_action_buttons(s);
        if rebuild_needed {
            rebuild_file_browser_list_for(s);
        }
    }
}
