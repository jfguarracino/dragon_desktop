//! GTK3 Power Options modal dialog and event callbacks for `bes-power`.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr;

use dragon_ui::gtk_sys::*;
use dragon_ui::power_ui::build_power_squircle_widget;
use dragon_ui::system_status::load_active_theme_with_fallback;
use dragon_ui::theme_model::ComponentType;

use crate::actions::{cleanup_pid_file, execute_power_action, PowerAction};
use crate::render::{build_power_css, draw_action_glyph_cairo, hex_to_rgb_f64};

struct PowerDialogState {
    lbl_status: *mut c_void,
    dry_run: bool,
    fg_rgb: (f64, f64, f64),
    accent_rgb: (f64, f64, f64),
}

thread_local! {
    static DIALOG_STATE: RefCell<Option<PowerDialogState>> = const { RefCell::new(None) };
}

unsafe extern "C" fn on_draw_action_glyph(
    widget: *mut c_void,
    cr: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    let kind = data as usize;
    let w = gtk_widget_get_allocated_width(widget).max(1) as f64;
    let h = gtk_widget_get_allocated_height(widget).max(1) as f64;
    let rgb = if kind == 4 {
        (1.0, 1.0, 1.0)
    } else {
        DIALOG_STATE.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|st| if kind == 0 { st.fg_rgb } else { st.accent_rgb })
                .unwrap_or((0.95, 0.96, 0.98))
        })
    };
    draw_action_glyph_cairo(cr, w, h, kind, rgb);
    0
}

unsafe fn show_status(lbl_status: *mut c_void, msg: &str) {
    if !lbl_status.is_null() {
        gtk_label_set_text(lbl_status, cstr(msg).as_ptr());
        gtk_widget_set_visible(lbl_status, 1);
    }
}

unsafe extern "C" fn on_action_clicked(_btn: *mut c_void, data: *mut c_void) {
    let idx = data as usize;
    let action = PowerAction::all()[idx.min(4)];
    let (dry_run, lbl_status) = DIALOG_STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| (s.dry_run, s.lbl_status))
            .unwrap_or((false, ptr::null_mut()))
    });

    if action == PowerAction::Cancel {
        cleanup_pid_file();
        gtk_main_quit();
        return;
    }

    match execute_power_action(action, dry_run) {
        Ok(msg) if dry_run => show_status(lbl_status, &msg),
        Ok(_) => {
            cleanup_pid_file();
            gtk_main_quit();
        }
        Err(err) => show_status(lbl_status, &err),
    }
}

unsafe extern "C" fn on_key_press(
    _w: *mut c_void,
    event: *mut c_void,
    _data: *mut c_void,
) -> gboolean {
    if !event.is_null() {
        let ev = &*(event as *const GdkEventKey);
        if ev.keyval == GDK_KEY_ESCAPE {
            cleanup_pid_file();
            gtk_main_quit();
            return 1;
        }
    }
    0
}

unsafe extern "C" fn on_power_window_destroy(w: *mut c_void, data: *mut c_void) {
    cleanup_pid_file();
    on_window_destroy(w, data);
}

unsafe fn build_action_button(idx: usize, action: PowerAction) -> *mut c_void {
    let btn = gtk_button_new();
    let cls = match action {
        PowerAction::ShutDown => "shut-down-btn",
        PowerAction::Cancel => "power-cancel-btn",
        _ => "power-option-btn",
    };
    set_css_class(btn, cls, true);

    let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
    let glyph = gtk_drawing_area_new();
    gtk_widget_set_size_request(glyph, 24, 24);
    g_signal_connect_data(
        glyph,
        c"draw".as_ptr(),
        Some(to_g_callback_draw(on_draw_action_glyph)),
        idx as *mut c_void,
        None,
        0,
    );
    gtk_box_pack_start(row, glyph, 0, 0, 0);

    let text_col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 1);
    let lbl_title = gtk_label_new(ptr::null());
    let title_markup = if action == PowerAction::ShutDown {
        format!(
            "<span font_weight='bold' size='11500' foreground='#FFFFFF'>{}</span>",
            action.label()
        )
    } else {
        format!("<span font_weight='bold' size='11500'>{}</span>", action.label())
    };
    gtk_label_set_markup(lbl_title, cstr(&title_markup).as_ptr());
    gtk_label_set_xalign(lbl_title, 0.0);

    let lbl_desc = gtk_label_new(ptr::null());
    let desc_markup = if action == PowerAction::ShutDown {
        format!("<span size='small' foreground='#FEE2E2'>{}</span>", action.subtitle())
    } else {
        format!("<span size='small'>{}</span>", action.subtitle())
    };
    gtk_label_set_markup(lbl_desc, cstr(&desc_markup).as_ptr());
    if action != PowerAction::ShutDown {
        set_css_class(lbl_desc, "power-muted", true);
    }
    gtk_label_set_xalign(lbl_desc, 0.0);

    gtk_box_pack_start(text_col, lbl_title, 0, 0, 0);
    gtk_box_pack_start(text_col, lbl_desc, 0, 0, 0);
    gtk_box_pack_start(row, text_col, 1, 1, 0);
    gtk_container_add(btn, row);

    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(on_action_clicked)),
        idx as *mut c_void,
        None,
        0,
    );
    btn
}

pub fn launch_power_dialog(dry_run: bool) {
    if !is_gui_available() {
        eprintln!("BesOS Power Options requires an active graphical session.");
        cleanup_pid_file();
        return;
    }

    let theme = load_active_theme_with_fallback(false);
    let fg_hex = if theme.is_dark() {
        theme
            .get_component_color(ComponentType::Window)
            .contrasting_text_hex()
    } else {
        "#1E293B"
    };
    let fg_rgb = hex_to_rgb_f64(fg_hex);
    let accent_rgb = hex_to_rgb_f64(&theme.taskbar_accent);

    unsafe {
        let css = build_power_css(&theme);
        apply_css_for_screen(&css);
        apply_rollout_menu_theme(&theme);
        register_live_theme_callback(|t| {
            apply_css_for_screen(&build_power_css(t));
            apply_rollout_menu_theme(t);
        });

        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(window);
        gtk_window_set_title(window, c"Power Options".as_ptr());
        gtk_window_set_default_size(window, 430, 445);
        gtk_window_set_resizable(window, 0);
        gtk_window_set_decorated(window, 1);
        gtk_window_set_position(window, GTK_WIN_POS_CENTER);
        gtk_container_set_border_width(window, 0);

        let hb = gtk_header_bar_new();
        gtk_header_bar_set_show_close_button(hb, 1);
        gtk_header_bar_set_title(hb, c"Power Options".as_ptr());
        gtk_header_bar_set_subtitle(hb, c"Choose a system power state".as_ptr());
        gtk_window_set_titlebar(window, hb);

        let root = gtk_box_new(GTK_ORIENTATION_VERTICAL, 14);
        set_css_class(root, "power-backdrop", true);
        gtk_container_set_border_width(root, 18);
        gtk_container_add(window, root);

        let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
        set_css_class(card, "power-card", true);
        gtk_box_pack_start(root, card, 1, 1, 0);

        let hero = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        gtk_box_pack_start(hero, build_power_squircle_widget(42), 0, 0, 0);

        let hero_text = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
        let lbl_head = gtk_label_new(ptr::null());
        gtk_label_set_markup(
            lbl_head,
            c"<span font_weight='bold' size='large'>System Power Options</span>".as_ptr(),
        );
        gtk_label_set_xalign(lbl_head, 0.0);
        let lbl_sub = gtk_label_new(c"Select an action for this BesOS session".as_ptr());
        set_css_class(lbl_sub, "power-muted", true);
        gtk_label_set_xalign(lbl_sub, 0.0);
        gtk_box_pack_start(hero_text, lbl_head, 0, 0, 0);
        gtk_box_pack_start(hero_text, lbl_sub, 0, 0, 0);
        gtk_box_pack_start(hero, hero_text, 1, 1, 0);
        gtk_box_pack_start(card, hero, 0, 0, 4);

        let lbl_status = gtk_label_new(c"".as_ptr());
        set_css_class(lbl_status, "power-status-msg", true);
        gtk_label_set_xalign(lbl_status, 0.0);
        gtk_label_set_line_wrap(lbl_status, 1);
        gtk_box_pack_start(card, lbl_status, 0, 0, 0);

        let mut cancel_btn_ptr: *mut c_void = ptr::null_mut();
        for (idx, action) in PowerAction::all().iter().copied().enumerate() {
            let btn = build_action_button(idx, action);
            if action == PowerAction::Cancel {
                cancel_btn_ptr = btn;
            }
            gtk_box_pack_start(card, btn, 0, 0, 0);
        }

        DIALOG_STATE.with(|cell| {
            *cell.borrow_mut() = Some(PowerDialogState {
                lbl_status,
                dry_run,
                fg_rgb,
                accent_rgb,
            });
        });

        g_signal_connect_data(
            window,
            c"key-press-event".as_ptr(),
            Some(to_g_callback_draw(on_key_press)),
            ptr::null_mut(),
            None,
            0,
        );
        g_signal_connect_data(
            window,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_power_window_destroy)),
            ptr::null_mut(),
            None,
            0,
        );

        gtk_widget_show_all(window);
        gtk_widget_set_visible(lbl_status, 0);
        if !cancel_btn_ptr.is_null() {
            gtk_widget_grab_focus(cancel_btn_ptr);
        }
        gtk_window_present(window);
        gtk_main();
    }
}
