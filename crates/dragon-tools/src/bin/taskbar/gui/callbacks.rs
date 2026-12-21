//! GTK signal callbacks and live-theme sync handlers for `bes-taskbar`.

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;
use dragon_ui::taskbar_config::*;
use dragon_ui::theme_model::BesTheme;

use super::css::apply_taskbar_theme;
use super::state::{
    commit_all_changes, push_live_preview_and_status, revert_all_if_unapplied,
    update_footer_preview_status, update_gui_from_state, UI,
};

unsafe fn apply_toggle_edit(button: *mut c_void, edit: impl FnOnce(&mut TaskbarConfig)) {
    if let Some(ref mut s) = UI {
        if s.is_syncing || gtk_toggle_button_get_active(button) == 0 {
            return;
        }
        edit(&mut s.session.draft);
        update_gui_from_state();
        push_live_preview_and_status();
    }
}

pub(super) unsafe extern "C" fn on_mode_toggled(button: *mut c_void, data: *mut c_void) {
    let mode = match data as usize {
        1 => TaskbarMode::Taskbar,
        2 => TaskbarMode::Dock,
        _ => TaskbarMode::FloatingBar,
    };
    apply_toggle_edit(button, |cfg| cfg.set_mode(mode));
}

pub(super) unsafe extern "C" fn on_size_toggled(button: *mut c_void, data: *mut c_void) {
    let size = match data as usize {
        1 => PanelSize::Medium,
        2 => PanelSize::Large,
        _ => PanelSize::Small,
    };
    apply_toggle_edit(button, |cfg| cfg.set_panel_size(size));
}

pub(super) unsafe extern "C" fn on_pos_toggled(button: *mut c_void, data: *mut c_void) {
    let border = match data as usize {
        1 => ScreenBorder::Top,
        2 => ScreenBorder::Left,
        3 => ScreenBorder::Right,
        _ => ScreenBorder::Bottom,
    };
    apply_toggle_edit(button, |cfg| cfg.position = border);
}

pub(super) unsafe extern "C" fn on_autohide_switched(
    switch_widget: *mut c_void,
    _gparam: *mut c_void,
    _data: *mut c_void,
) {
    if let Some(ref mut s) = UI {
        if s.is_syncing {
            return;
        }
        s.session.draft.auto_hide = gtk_switch_get_active(switch_widget) != 0;
        update_gui_from_state();
        push_live_preview_and_status();
    }
}

/// **Cancel** — reverts any live preview changes back to the last committed state and closes.
pub(super) unsafe extern "C" fn on_cancel_clicked(_button: *mut c_void, _data: *mut c_void) {
    revert_all_if_unapplied();
    if let Some(ref mut s) = UI {
        s.closing_handled = true;
    }
    gtk_main_quit();
}

unsafe fn set_error_status(err: &anyhow::Error) {
    if let Some(ref s) = UI {
        let msg = format!(
            "<span foreground='#DC2626' font_weight='bold'>✗ Error applying settings:</span> {}",
            escape_markup(&err.to_string())
        );
        gtk_label_set_markup(s.lbl_status, cstr(&msg).as_ptr());
    }
}

/// **Apply** — commits and applies changes to the desktop immediately while keeping window open.
pub(super) unsafe extern "C" fn on_apply_clicked(_button: *mut c_void, _data: *mut c_void) {
    match commit_all_changes() {
        Ok(()) => {
            if let Some(ref s) = UI {
                let msg = format!(
                    "<span foreground='#059669' font_weight='bold'>✓ Applied!</span> <b>{}</b> · <b>{}</b> · <b>{}</b>",
                    s.session.committed.mode,
                    s.session.committed.position,
                    s.session.committed.panel_size,
                );
                gtk_label_set_markup(s.lbl_status, cstr(&msg).as_ptr());
            }
        }
        Err(e) => set_error_status(&e),
    }
}

/// **Accept** — commits and applies changes to the desktop and closes the app.
pub(super) unsafe extern "C" fn on_accept_clicked(_button: *mut c_void, _data: *mut c_void) {
    match commit_all_changes() {
        Ok(()) => {
            if let Some(ref mut s) = UI {
                s.closing_handled = true;
            }
            gtk_main_quit();
        }
        Err(e) => set_error_status(&e),
    }
}

/// Closing via titlebar `X` behaves like `Cancel` so unaccepted preview changes never linger.
pub(super) unsafe extern "C" fn on_taskbar_window_destroy(_window: *mut c_void, _data: *mut c_void) {
    let already_handled = (*std::ptr::addr_of!(UI))
        .as_ref()
        .map(|s| s.closing_handled)
        .unwrap_or(true);
    if !already_handled {
        revert_all_if_unapplied();
    }
    gtk_main_quit();
}

/// Pressing `Escape` cancels unapplied live preview changes and closes the window cleanly.
pub(super) unsafe extern "C" fn on_taskbar_key_press(
    _window: *mut c_void,
    event: *mut c_void,
    _data: *mut c_void,
) -> gboolean {
    if !event.is_null() {
        let ev = &*(event as *const GdkEventKey);
        if ev.keyval == GDK_KEY_ESCAPE {
            on_cancel_clicked(std::ptr::null_mut(), std::ptr::null_mut());
            return 1;
        }
    }
    0
}

pub(super) fn on_taskbar_live_theme_changed(theme: &BesTheme) {
    unsafe {
        apply_taskbar_theme(theme);
        if let Some(ref mut s) = UI {
            s.theme = theme.clone();
            update_gui_from_state();
            update_footer_preview_status();
        }
    }
}
