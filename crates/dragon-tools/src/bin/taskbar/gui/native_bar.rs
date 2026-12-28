//! Standalone lightweight native desktop bar widget (`bes-taskbar --bar`).

use std::ffi::c_void;
use std::process::Command;

use dragon_ui::gtk_sys::*;
use dragon_ui::system_status::{
    load_active_theme_with_fallback, read_system_network_status, read_system_power_status,
};
use dragon_ui::taskbar_config::*;

use super::css::apply_taskbar_theme;

static mut NATIVE_BAR_STATUS_LABEL: *mut c_void = std::ptr::null_mut();

unsafe extern "C" fn on_native_launch_clicked(_btn: *mut c_void, data: *mut c_void) {
    let mode_flag = if data as usize == 1 { "dock" } else { "taskbar" };
    let _ = Command::new("/usr/local/bin/bes-start-menu")
        .args(["--mode", mode_flag, "--toggle"])
        .spawn();
}

unsafe extern "C" fn on_native_aronnax_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let _ = Command::new("/usr/local/bin/aronnax").spawn();
}

unsafe extern "C" fn on_native_terminal_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let _ = Command::new("/usr/bin/weston-terminal").spawn();
}

unsafe extern "C" fn on_native_status_tick(_data: *mut c_void) -> gboolean {
    if !NATIVE_BAR_STATUS_LABEL.is_null() {
        let net = read_system_network_status().format_label();
        let pwr = read_system_power_status().format_label();
        let tm = chrono::Local::now().format("%a %b %d, %I:%M:%S %p").to_string();
        let text = format!("{net}  |  {pwr}  |  {tm}");
        gtk_label_set_text(NATIVE_BAR_STATUS_LABEL, cstr(&text).as_ptr());
    }
    1
}

unsafe fn add_bar_icon_button(
    bar_box: *mut c_void,
    icons: &[&str],
    fallback_label: &str,
    icon_px: i32,
    padding: u32,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
    user_data: *mut c_void,
) {
    let btn = gtk_button_new();
    if let Some(img) = load_scaled_icon_widget(icons, icon_px) {
        gtk_container_add(btn, img);
    } else {
        gtk_button_set_label(btn, cstr(fallback_label).as_ptr());
    }
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(cb)),
        user_data,
        None,
        0,
    );
    gtk_box_pack_start(bar_box, btn, 0, 0, padding);
}

/// Launches an independent lightweight GTK3 bar window pinned to the edge of the screen.
pub fn launch_native_bar(config: TaskbarConfig) {
    if !is_gui_available() {
        eprintln!("[!] Cannot launch native desktop bar without display server.");
        return;
    }

    unsafe {
        let theme = load_active_theme_with_fallback(false);
        apply_taskbar_theme(&theme);
        register_live_theme_callback(|t| apply_taskbar_theme(t));

        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        gtk_window_set_title(window, c"BesOS Taskbar".as_ptr());
        gtk_window_set_resizable(window, 0);
        gtk_window_set_decorated(window, 0);

        let bar_px = config.panel_size.panel_px_for_mode(config.mode) as i32;
        let icon_px = config.panel_size.icon_px_for_mode(config.mode) as i32;
        let is_horizontal = matches!(config.position, ScreenBorder::Bottom | ScreenBorder::Top);
        if is_horizontal {
            gtk_window_set_default_size(window, 1920, bar_px);
        } else {
            gtk_window_set_default_size(window, bar_px, 1080);
        }

        let bar_box = gtk_box_new(
            if is_horizontal {
                GTK_ORIENTATION_HORIZONTAL
            } else {
                GTK_ORIENTATION_VERTICAL
            },
            8,
        );
        gtk_container_add(window, bar_box);

        let (dragon_logo, besos_logo) = if theme.is_dark() {
            ("dragon-logo-dark.svg", "besos-logo-dark.svg")
        } else {
            ("dragon-logo-light.svg", "besos-logo-light.svg")
        };
        let is_dock_flag = usize::from(config.mode == TaskbarMode::Dock);
        add_bar_icon_button(
            bar_box,
            &[dragon_logo, besos_logo, "dragon-icon.svg", "besos-icon.svg"],
            "Launch",
            icon_px,
            4,
            on_native_launch_clicked,
            is_dock_flag as *mut c_void,
        );
        add_bar_icon_button(
            bar_box,
            &["icon-aronnax.svg"],
            "Files",
            icon_px,
            2,
            on_native_aronnax_clicked,
            std::ptr::null_mut(),
        );
        add_bar_icon_button(
            bar_box,
            &["icon-terminal.svg"],
            "Terminal",
            icon_px,
            2,
            on_native_terminal_clicked,
            std::ptr::null_mut(),
        );

        let spacer = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
        gtk_box_pack_start(bar_box, spacer, 1, 1, 0);

        let lbl_status = gtk_label_new(c"".as_ptr());
        NATIVE_BAR_STATUS_LABEL = lbl_status;
        on_native_status_tick(std::ptr::null_mut());
        if config.mode != TaskbarMode::Dock {
            gtk_box_pack_start(bar_box, lbl_status, 0, 0, 10);
        }
        g_timeout_add(1000, Some(on_native_status_tick), std::ptr::null_mut());

        g_signal_connect_data(
            window,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_window_destroy)),
            std::ptr::null_mut(),
            None,
            0,
        );

        gtk_widget_show_all(window);
        gtk_window_present(window);
        gtk_main();
    }
}
