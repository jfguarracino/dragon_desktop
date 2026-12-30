//! Fullscreen GTK3 lock screen overlay, live clock, and unlock signal callbacks.

use std::cell::RefCell;
use std::ffi::{c_void, CStr};
use std::ptr;

use dragon_ui::gtk_sys::*;
use dragon_ui::power_ui::{
    build_lock_squircle_widget, build_power_squircle_widget, spawn_power_window,
};
use dragon_ui::system_status::{
    generate_besos_gtk_css, load_active_theme_with_fallback,
};
use dragon_ui::theme_model::BesTheme;
use chrono::Local;

use crate::auth::{cleanup_pid_file, current_hostname, verify_user_password};

struct LockScreenState {
    lbl_clock: *mut c_void,
    lbl_date: *mut c_void,
    lbl_feedback: *mut c_void,
    entry_password: *mut c_void,
    password_required: bool,
    unlocked: bool,
    username: String,
    accent_hex: String,
    danger_hex: String,
}

thread_local! {
    static LOCK_STATE: RefCell<Option<LockScreenState>> = const { RefCell::new(None) };
}

unsafe fn refresh_clock_labels(st: &LockScreenState) {
    let now = Local::now();
    let time_markup = format!(
        "<span font_desc='Bes Sans Serif Bold 38'>{}</span>",
        now.format("%H:%M:%S")
    );
    let date_markup = format!(
        "<span font_desc='Bes Sans Serif 12'>{}</span>",
        now.format("%A, %B %d, %Y")
    );
    gtk_label_set_markup(st.lbl_clock, cstr(&time_markup).as_ptr());
    gtk_label_set_markup(st.lbl_date, cstr(&date_markup).as_ptr());
}

unsafe extern "C" fn on_clock_tick(_data: *mut c_void) -> gboolean {
    LOCK_STATE.with(|cell| {
        if let Some(ref st) = *cell.borrow() {
            refresh_clock_labels(st);
            1
        } else {
            0
        }
    })
}

unsafe fn attempt_unlock() {
    let should_quit = LOCK_STATE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(ref mut st) = *borrow else {
            return true;
        };

        let candidate = if st.entry_password.is_null() {
            String::new()
        } else {
            let ptr = gtk_entry_get_text(st.entry_password);
            if ptr.is_null() {
                String::new()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        };

        let verified = if !st.password_required {
            Ok(())
        } else {
            verify_user_password(&candidate)
        };

        match verified {
            Ok(()) => {
                st.unlocked = true;
                let msg = format!(
                    "<span foreground='{}'><b>Unlocking session for {}...</b></span>",
                    st.accent_hex,
                    escape_markup(&st.username)
                );
                gtk_label_set_markup(st.lbl_feedback, cstr(&msg).as_ptr());
                true
            }
            Err(msg) => {
                if !st.entry_password.is_null() {
                    gtk_entry_set_text(st.entry_password, c"".as_ptr());
                    gtk_widget_grab_focus(st.entry_password);
                }
                let err_markup = format!(
                    "<span foreground='{}'><b>{}</b></span>",
                    st.danger_hex,
                    escape_markup(&msg)
                );
                gtk_label_set_markup(st.lbl_feedback, cstr(&err_markup).as_ptr());
                false
            }
        }
    });

    if should_quit {
        cleanup_pid_file();
        gtk_main_quit();
    }
}

unsafe extern "C" fn on_unlock_clicked(_btn: *mut c_void, _data: *mut c_void) {
    attempt_unlock();
}

unsafe extern "C" fn on_password_activate(_entry: *mut c_void, _data: *mut c_void) {
    attempt_unlock();
}

unsafe extern "C" fn on_power_btn_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let _ = spawn_power_window();
}

unsafe extern "C" fn on_lock_delete_event(
    _w: *mut c_void,
    _ev: *mut c_void,
    _data: *mut c_void,
) -> gboolean {
    let allow_close = LOCK_STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .is_none_or(|st| st.unlocked || !st.password_required)
    });
    if allow_close {
        cleanup_pid_file();
        0
    } else {
        // Keep lock overlay open while password authentication is enforced
        1
    }
}

unsafe extern "C" fn on_lock_destroy(w: *mut c_void, data: *mut c_void) {
    cleanup_pid_file();
    on_window_destroy(w, data);
}

pub fn build_lock_css(theme: &BesTheme) -> String {
    let base_css = generate_besos_gtk_css(theme);
    let accent = &theme.menu_accent;
    let card_bg = if theme.is_dark() { "#222832" } else { "#FFFFFF" };
    let card_fg = if theme.is_dark() { "#F8FAFC" } else { "#0F172A" };
    let border = &theme.window_border;

    let unlock_bg = theme.accent_color().hex_for_theme(theme.is_dark());
    let unlock_hover = theme.accent_color().hover_hex_for_theme(theme.is_dark());
    let unlock_fg = dragon_ui::system_status::rollout_accent_fg_hex(unlock_bg, theme.is_dark());
    let unlock_hover_fg =
        dragon_ui::system_status::rollout_accent_fg_hex(unlock_hover, theme.is_dark());

    format!(
        r#"
        {base_css}
        window.lock-backdrop {{
            background-color: #1A1F26;
            background-image: linear-gradient(145deg, #181C23, #222832);
        }}
        .lock-card {{
            background-color: {card_bg};
            background-image: none;
            color: {card_fg};
            border: 1px solid {border};
            border-radius: 12px;
            padding: 28px 34px;
            box-shadow: 0 18px 40px rgba(0, 0, 0, 0.45);
        }}
        .lock-card label {{
            color: {card_fg};
        }}
        .lock-clock {{
            color: #FFFFFF;
        }}
        .lock-date {{
            color: #CBD5E1;
        }}
        button.unlock-btn, button.unlock-btn:backdrop {{
            background-color: {unlock_bg};
            background-image: none;
            color: {unlock_fg};
            font-weight: bold;
            border: 1px solid {unlock_hover};
            border-radius: 999px;
            padding: 9px 24px;
            box-shadow: none;
            text-shadow: none;
        }}
        button.unlock-btn label {{
            color: {unlock_fg};
        }}
        button.unlock-btn:hover {{
            background-color: {unlock_hover};
            color: {unlock_hover_fg};
        }}
        button.unlock-btn:hover label {{
            color: {unlock_hover_fg};
        }}
        button.lock-power-btn, button.lock-power-btn:backdrop {{
            background-color: transparent;
            background-image: none;
            border: 1px solid {border};
            border-radius: 999px;
            padding: 5px 16px;
            box-shadow: none;
            color: {card_fg};
        }}
        button.lock-power-btn:hover {{
            border-color: {accent};
        }}
        entry.lock-entry {{
            border-radius: 8px;
            padding: 9px 12px;
            min-width: 260px;
        }}
    "#
    )
}

pub fn launch_lock_ui(username: String, password_required: bool) {
    let active_theme = load_active_theme_with_fallback(false);
    let hostname = current_hostname();

    unsafe {
        let css = build_lock_css(&active_theme);
        apply_css_for_screen(&css);
        apply_rollout_menu_theme(&active_theme);
        register_live_theme_callback(|t| {
            apply_css_for_screen(&build_lock_css(t));
            apply_rollout_menu_theme(t);
        });

        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(window);
        set_css_class(window, "lock-backdrop", true);
        gtk_window_set_title(window, c"BesOS Lock Screen".as_ptr());
        gtk_window_set_decorated(window, 0);
        gtk_window_set_skip_taskbar_hint(window, 1);
        gtk_window_set_keep_above(window, 1);
        gtk_window_set_default_size(window, 1280, 800);
        gtk_window_fullscreen(window);

        g_signal_connect_data(
            window,
            c"delete-event".as_ptr(),
            Some(to_g_callback_draw(on_lock_delete_event)),
            ptr::null_mut(),
            None,
            0,
        );
        g_signal_connect_data(
            window,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_lock_destroy)),
            ptr::null_mut(),
            None,
            0,
        );

        let outer = gtk_box_new(GTK_ORIENTATION_VERTICAL, 18);
        gtk_widget_set_halign(outer, GTK_ALIGN_CENTER);
        gtk_widget_set_valign(outer, GTK_ALIGN_CENTER);
        gtk_container_add(window, outer);

        let lbl_clock = gtk_label_new(ptr::null());
        set_css_class(lbl_clock, "lock-clock", true);
        let lbl_date = gtk_label_new(ptr::null());
        set_css_class(lbl_date, "lock-date", true);
        gtk_box_pack_start(outer, lbl_clock, 0, 0, 0);
        gtk_box_pack_start(outer, lbl_date, 0, 0, 0);

        let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 14);
        set_css_class(card, "lock-card", true);
        gtk_widget_set_size_request(card, 380, -1);
        gtk_box_pack_start(outer, card, 0, 0, 6);

        let emblem_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        gtk_widget_set_halign(emblem_row, GTK_ALIGN_CENTER);
        let (dragon_logo, besos_logo) = if active_theme.is_dark() {
            ("dragon-logo-dark.svg", "besos-logo-dark.svg")
        } else {
            ("dragon-logo-light.svg", "besos-logo-light.svg")
        };
        if let Some(logo) = load_scaled_icon_widget(&[dragon_logo, besos_logo, "dragon-icon.svg", "besos-icon.svg"], 44) {
            gtk_box_pack_start(emblem_row, logo, 0, 0, 0);
        }
        gtk_box_pack_start(emblem_row, build_lock_squircle_widget(44), 0, 0, 0);
        gtk_box_pack_start(card, emblem_row, 0, 0, 0);

        let lbl_user = gtk_label_new(ptr::null());
        let user_markup = format!(
            "<span font_desc='Bes Sans Serif Bold 15'>{}</span>\n<span size='small'>@{} · Session Locked</span>",
            escape_markup(&username),
            escape_markup(&hostname)
        );
        gtk_label_set_markup(lbl_user, cstr(&user_markup).as_ptr());
        gtk_box_pack_start(card, lbl_user, 0, 0, 0);

        let entry_password = gtk_entry_new();
        set_css_class(entry_password, "lock-entry", true);
        gtk_entry_set_visibility(entry_password, 0);
        let placeholder = if password_required {
            c"Enter password to unlock..."
        } else {
            c"Live session (no password set)"
        };
        gtk_entry_set_placeholder_text(entry_password, placeholder.as_ptr());
        g_signal_connect_data(
            entry_password,
            c"activate".as_ptr(),
            Some(to_g_callback(on_password_activate)),
            ptr::null_mut(),
            None,
            0,
        );
        gtk_box_pack_start(card, entry_password, 0, 0, 0);

        let initial_hint = if password_required {
            c"Enter your account password and press Enter to unlock."
        } else {
            c"Click Unlock or press Enter to return to desktop."
        };
        let lbl_feedback = gtk_label_new(initial_hint.as_ptr());
        gtk_box_pack_start(card, lbl_feedback, 0, 0, 0);

        let btn_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        gtk_widget_set_halign(btn_row, GTK_ALIGN_CENTER);

        let btn_power = gtk_button_new();
        set_css_class(btn_power, "lock-power-btn", true);
        gtk_widget_set_tooltip_text(btn_power, c"Power Options".as_ptr());
        let p_hbox = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        gtk_box_pack_start(p_hbox, build_power_squircle_widget(22), 0, 0, 0);
        gtk_box_pack_start(p_hbox, gtk_label_new(c"Power".as_ptr()), 0, 0, 0);
        gtk_container_add(btn_power, p_hbox);
        g_signal_connect_data(
            btn_power,
            c"clicked".as_ptr(),
            Some(to_g_callback(on_power_btn_clicked)),
            ptr::null_mut(),
            None,
            0,
        );
        gtk_box_pack_start(btn_row, btn_power, 0, 0, 0);

        let btn_unlock = gtk_button_new_with_label(c"Unlock".as_ptr());
        set_css_class(btn_unlock, "unlock-btn", true);
        g_signal_connect_data(
            btn_unlock,
            c"clicked".as_ptr(),
            Some(to_g_callback(on_unlock_clicked)),
            ptr::null_mut(),
            None,
            0,
        );
        gtk_box_pack_start(btn_row, btn_unlock, 0, 0, 0);
        gtk_box_pack_start(card, btn_row, 0, 0, 4);

        let state = LockScreenState {
            lbl_clock,
            lbl_date,
            lbl_feedback,
            entry_password,
            password_required,
            unlocked: false,
            username,
            accent_hex: active_theme.menu_accent.clone(),
            danger_hex: "#DC2626".to_string(),
        };
        refresh_clock_labels(&state);
        LOCK_STATE.with(|cell| {
            *cell.borrow_mut() = Some(state);
        });

        g_timeout_add(1000, Some(on_clock_tick), ptr::null_mut());
        gtk_widget_show_all(window);
        gtk_window_present(window);
        gtk_widget_grab_focus(if password_required {
            entry_password
        } else {
            btn_unlock
        });
        gtk_main();
    }
}
