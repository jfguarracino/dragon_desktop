//! Modal System Accent Color Picker Dialog for BesOS/Dragon **Appearance**.
//!
//! Modeled after Aronnax's Color picker: shows a live preview swatch header and a
//! symmetric 3×3 grid of the 9 system accent colors (Teal, Red, Orange, Yellow,
//! Green, Blue, Purple, Pink, Gray), automatically displaying lighter luminous
//! shades whenever Dark Mode is active.

use std::ffi::c_void;

use dragon_common::accent::AccentColor;
use dragon_ui::gtk_sys::*;

use super::browser::{apply_live_appearance_toggles, APPEARANCE_UI};

const PREVIEW_SWATCH_PX: i32 = 46;
const TILE_SWATCH_PX: i32 = 34;

struct AccentDialogWidgets {
    dialog: *mut c_void,
    preview_swatch: *mut c_void,
    preview_subtitle: *mut c_void,
    option_buttons: Vec<(*mut c_void, *mut c_void, AccentColor)>,
}

static mut ACCENT_DIALOG: Option<AccentDialogWidgets> = None;

fn format_preview_subtitle(accent: AccentColor, is_dark: bool) -> String {
    let hex = accent.hex_for_theme(is_dark);
    let shade = if is_dark {
        "Dark Mode lighter shade"
    } else {
        "Light Mode shade"
    };
    format!("Active: {}  ·  {} ({})", accent.label(), hex, shade)
}

/// Opens (or brings to front) the modal Accent Color picker dialog attached to `parent`.
///
/// # Safety
/// Must be called on the GTK main thread with a valid `GtkWindow*` parent pointer.
pub(super) unsafe fn open_accent_color_dialog(
    parent: *mut c_void,
    current_accent: AccentColor,
    is_dark: bool,
) {
    if let Some(ref existing) = *std::ptr::addr_of!(ACCENT_DIALOG) {
        if !existing.dialog.is_null() {
            gtk_window_present(existing.dialog);
            return;
        }
    }

    let dlg = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    set_window_rgba_visual(dlg);
    gtk_window_set_title(dlg, c"Accent Color".as_ptr());
    gtk_window_set_default_size(dlg, 468, 430);
    gtk_window_set_resizable(dlg, 0);
    gtk_window_set_position(dlg, GTK_WIN_POS_CENTER_ON_PARENT);
    if !parent.is_null() {
        gtk_window_set_transient_for(dlg, parent);
    }
    gtk_window_set_modal(dlg, 1);
    gtk_container_set_border_width(dlg, 16);

    let main_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);

    // Live Preview Header (matches Aronnax's Icon Color Dialog header)
    let preview_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
    set_css_class(preview_box, "appearance-color-preview", true);

    let preview_swatch = create_accent_swatch_image(current_accent, is_dark, PREVIEW_SWATCH_PX, true);
    gtk_widget_set_valign(preview_swatch, GTK_ALIGN_CENTER);

    let text_col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 3);
    gtk_widget_set_valign(text_col, GTK_ALIGN_CENTER);
    let lbl_heading = gtk_label_new(std::ptr::null());
    gtk_label_set_markup(lbl_heading, c"<b>System Accent Color</b>".as_ptr());
    gtk_label_set_xalign(lbl_heading, 0.0);

    let sub_text = format_preview_subtitle(current_accent, is_dark);
    let preview_subtitle = gtk_label_new(cstr(&sub_text).as_ptr());
    gtk_label_set_xalign(preview_subtitle, 0.0);
    set_css_class(preview_subtitle, "appearance-path", true);

    gtk_box_pack_start(text_col, lbl_heading, 0, 0, 0);
    gtk_box_pack_start(text_col, preview_subtitle, 0, 0, 0);

    gtk_box_pack_start(preview_box, preview_swatch, 0, 0, 0);
    gtk_box_pack_start(preview_box, text_col, 1, 1, 0);
    gtk_box_pack_start(main_box, preview_box, 0, 0, 0);

    // 3×3 Grid of the 9 selectable system accent colors
    let grid = gtk_grid_new();
    gtk_grid_set_column_spacing(grid, 10);
    gtk_grid_set_row_spacing(grid, 10);
    gtk_grid_set_column_homogeneous(grid, 1);

    let mut option_buttons = Vec::with_capacity(AccentColor::ALL.len());
    for (idx, &color) in AccentColor::ALL.iter().enumerate() {
        let is_selected = color == current_accent;
        let btn = gtk_button_new();
        gtk_widget_set_size_request(btn, 134, 78);
        set_css_class(btn, "appearance-color-option", true);
        if is_selected {
            set_css_class(btn, "appearance-color-option-active", true);
        }
        let tip = format!(
            "{} ({})",
            color.label(),
            color.hex_for_theme(is_dark)
        );
        gtk_widget_set_tooltip_text(btn, cstr(&tip).as_ptr());

        let inner = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
        gtk_widget_set_valign(inner, GTK_ALIGN_CENTER);
        let swatch = create_accent_swatch_image(color, is_dark, TILE_SWATCH_PX, is_selected);
        gtk_widget_set_halign(swatch, GTK_ALIGN_CENTER);
        let lbl = gtk_label_new(cstr(color.short_label()).as_ptr());
        gtk_widget_set_halign(lbl, GTK_ALIGN_CENTER);

        gtk_box_pack_start(inner, swatch, 0, 0, 0);
        gtk_box_pack_start(inner, lbl, 0, 0, 0);
        gtk_container_add(btn, inner);

        gtk_grid_attach(grid, btn, (idx % 3) as i32, (idx / 3) as i32, 1, 1);
        option_buttons.push((btn, swatch, color));

        g_signal_connect_data(
            btn,
            c"clicked".as_ptr(),
            Some(to_g_callback(on_color_tile_clicked)),
            (idx + 1) as *mut c_void,
            None,
            0,
        );
    }
    gtk_box_pack_start(main_box, grid, 1, 1, 2);

    // Footer Close button
    let footer = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    let hint = gtk_label_new(c"Changes preview live — click Save in Appearance to keep.".as_ptr());
    gtk_label_set_xalign(hint, 0.0);
    set_css_class(hint, "appearance-path", true);
    gtk_box_pack_start(footer, hint, 1, 1, 0);

    let btn_close = gtk_button_new_with_label(c"Close".as_ptr());
    set_css_class(btn_close, "accent-btn", true);
    set_css_class(btn_close, "appearance-save-btn", true);
    g_signal_connect_data(
        btn_close,
        c"clicked".as_ptr(),
        Some(to_g_callback(on_close_dialog_clicked)),
        dlg,
        None,
        0,
    );
    gtk_box_pack_end(footer, btn_close, 0, 0, 0);
    gtk_box_pack_end(main_box, footer, 0, 0, 0);

    g_signal_connect_data(
        dlg,
        c"key-press-event".as_ptr(),
        Some(to_g_callback_draw(on_dialog_key_press)),
        dlg,
        None,
        0,
    );
    g_signal_connect_data(
        dlg,
        c"destroy".as_ptr(),
        Some(to_g_callback(on_dialog_destroy)),
        std::ptr::null_mut(),
        None,
        0,
    );

    ACCENT_DIALOG = Some(AccentDialogWidgets {
        dialog: dlg,
        preview_swatch,
        preview_subtitle,
        option_buttons,
    });

    gtk_container_add(dlg, main_box);
    gtk_widget_show_all(dlg);
    gtk_window_present(dlg);
}

unsafe extern "C" fn on_color_tile_clicked(_btn: *mut c_void, user_data: *mut c_void) {
    let raw_idx = user_data as usize;
    if raw_idx == 0 {
        return;
    }
    let Some(&accent) = AccentColor::ALL.get(raw_idx - 1) else {
        return;
    };

    let is_dark = if let Some(ref mut s) = *std::ptr::addr_of_mut!(APPEARANCE_UI) {
        let dark = s.session.pending_dark;
        let glass = s.session.pending_glass;
        let border = s.session.pending_active_border;
        apply_live_appearance_toggles(s, dark, glass, border, accent);
        dark
    } else {
        false
    };

    if let Some(ref dlg_st) = *std::ptr::addr_of!(ACCENT_DIALOG) {
        refresh_accent_swatch_image(dlg_st.preview_swatch, accent, is_dark, PREVIEW_SWATCH_PX, true);
        let sub = format_preview_subtitle(accent, is_dark);
        gtk_label_set_text(dlg_st.preview_subtitle, cstr(&sub).as_ptr());
        for &(opt_btn, opt_swatch, opt_color) in &dlg_st.option_buttons {
            let active = opt_color == accent;
            set_css_class(opt_btn, "appearance-color-option-active", active);
            refresh_accent_swatch_image(opt_swatch, opt_color, is_dark, TILE_SWATCH_PX, active);
        }
    }
}

unsafe extern "C" fn on_close_dialog_clicked(_btn: *mut c_void, data: *mut c_void) {
    if !data.is_null() {
        gtk_widget_destroy(data);
    }
}

unsafe extern "C" fn on_dialog_key_press(
    _widget: *mut c_void,
    event: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    if !event.is_null() && !data.is_null() {
        let key = &*(event as *const GdkEventKey);
        if key.keyval == GDK_KEY_ESCAPE {
            gtk_widget_destroy(data);
            return 1;
        }
    }
    0
}

unsafe extern "C" fn on_dialog_destroy(_widget: *mut c_void, _data: *mut c_void) {
    ACCENT_DIALOG = None;
}
