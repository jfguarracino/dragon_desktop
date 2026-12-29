//! Live BesOS GTK3 CSS provider management and active-theme file watcher.

use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::system_status::{
    active_theme_file_stamp, generate_besos_gtk_css, generate_rollout_menu_css,
    load_active_theme_with_fallback, ThemeFileStamp,
};
use crate::theme_model::{BesTheme, ComponentType};

use super::gdk_ffi::{gdk_display_get_default, gdk_display_get_default_screen};
use super::glib_ffi::{g_list_free, g_object_set, g_timeout_add};
use super::gtk_ffi::{
    gtk_css_provider_load_from_data, gtk_css_provider_new, gtk_settings_get_default,
    gtk_style_context_add_provider_for_screen, gtk_widget_queue_draw, gtk_window_list_toplevels,
};
use super::types::{gboolean, GTK_STYLE_PROVIDER_PRIORITY_USER};

static BASE_THEME_CSS_PROVIDER: AtomicUsize = AtomicUsize::new(0);
static EXTRA_SCREEN_CSS_PROVIDER: AtomicUsize = AtomicUsize::new(0);
static ROLLOUT_MENU_CSS_PROVIDER: AtomicUsize = AtomicUsize::new(0);
static LIVE_THEME_WATCHER_STARTED: AtomicBool = AtomicBool::new(false);
static LAST_THEME_STAMP: Mutex<Option<ThemeFileStamp>> = Mutex::new(None);
static LIVE_THEME_HOOKS: Mutex<Vec<LiveThemeHook>> = Mutex::new(Vec::new());

#[derive(Clone, Copy)]
enum LiveThemeHook {
    Simple(fn(&BesTheme)),
    WithData(unsafe fn(&BesTheme, *mut c_void), usize),
}

/// Synchronizes GTK's process-wide `gtk-application-prefer-dark-theme` setting live
/// so stock GTK widgets, symbolic icons, scrollbars, and dialogs switch Light <-> Dark immediately.
pub fn sync_gtk_prefer_dark_theme(is_dark: bool) {
    unsafe {
        if gdk_display_get_default().is_null() {
            return;
        }
        let settings = gtk_settings_get_default();
        if !settings.is_null() {
            let val: gboolean = if is_dark { 1 } else { 0 };
            g_object_set(
                settings,
                c"gtk-application-prefer-dark-theme".as_ptr(),
                val,
                std::ptr::null::<c_void>(),
            );
        }
    }
}

/// Requests an immediate repaint on all currently open top-level GTK windows in this process.
pub fn queue_draw_all_toplevels() {
    unsafe {
        if gdk_display_get_default().is_null() {
            return;
        }
        let list = gtk_window_list_toplevels();
        let mut node = list;
        while !node.is_null() {
            let win = (*node).data;
            if !win.is_null() {
                gtk_widget_queue_draw(win);
            }
            node = (*node).next;
        }
        if !list.is_null() {
            g_list_free(list);
        }
    }
}

/// Applies the supplied `BesTheme` stylesheet into the process-wide base BesOS CSS provider.
pub fn apply_besos_theme_for(theme: &BesTheme) {
    let base_css = generate_besos_gtk_css(theme);
    let is_dark = theme.is_dark();
    let is_glass = theme.is_glass();

    let (card_bg, card_img, card_border, card_shadow, menu_bg, btn_bg, btn_hover, trough_bg, border) =
        if is_glass {
            if is_dark {
                (
                    "rgba(34, 40, 50, 0.82)",
                    "linear-gradient(180deg, rgba(255, 255, 255, 0.06) 0%, rgba(20, 24, 30, 0.10) 100%)",
                    "rgba(255, 255, 255, 0.14)",
                    "inset 0 1px 0 rgba(255, 255, 255, 0.12)",
                    "rgba(34, 40, 50, 0.86)",
                    "rgba(43, 51, 64, 0.84)",
                    "rgba(58, 68, 84, 0.90)",
                    "rgba(26, 31, 38, 0.78)",
                    "rgba(255, 255, 255, 0.16)",
                )
            } else {
                (
                    "rgba(255, 255, 255, 0.84)",
                    "linear-gradient(180deg, rgba(255, 255, 255, 0.36) 0%, rgba(231, 236, 242, 0.12) 100%)",
                    "rgba(255, 255, 255, 0.72)",
                    "inset 0 1px 0 rgba(255, 255, 255, 0.80)",
                    "rgba(255, 255, 255, 0.88)",
                    "rgba(231, 236, 242, 0.84)",
                    "rgba(255, 255, 255, 0.92)",
                    "rgba(231, 236, 242, 0.78)",
                    "rgba(148, 163, 184, 0.34)",
                )
            }
        } else {
            let c_bg = if is_dark {
                theme.taskbar_color.as_str()
            } else {
                theme.menu_color.as_str()
            };
            let c_border = if is_dark {
                "rgba(255, 255, 255, 0.09)"
            } else {
                "#D4DCE6"
            };
            let b_bg = if is_dark {
                theme.menu_color.as_str()
            } else {
                theme.taskbar_color.as_str()
            };
            let b_hov = if is_dark { "#343E4E" } else { "#DCE3EC" };
            let tr_bg = if is_dark { "#222832" } else { "#E7ECF2" };
            (
                c_bg,
                "none",
                c_border,
                "none",
                theme.menu_color.as_str(),
                b_bg,
                b_hov,
                tr_bg,
                theme.window_border.as_str(),
            )
        };

    let card_fg = if is_dark {
        if is_glass {
            "#F8FAFC"
        } else {
            theme
                .get_component_color(ComponentType::Window)
                .contrasting_text_hex()
        }
    } else if is_glass {
        "#0F172A"
    } else {
        "#1A202C"
    };
    let menu_fg = if is_glass {
        card_fg
    } else {
        theme
            .get_component_color(ComponentType::Menu)
            .contrasting_text_hex()
    };
    let accent = &theme.taskbar_accent;
    let accent_fg = theme
        .get_component_color(ComponentType::Accent)
        .contrasting_text_hex();
    let muted = if is_dark {
        if is_glass { "#CBD5E1" } else { "#9CA3AF" }
    } else if is_glass {
        "#334155"
    } else {
        "#475569"
    };

    let app_css = format!(
        "{base_css}\n\
        .header-title {{\n\
            font-size: 18px;\n\
            font-weight: 800;\n\
            color: {accent};\n\
        }}\n\
        .header-sub {{\n\
            font-size: 12px;\n\
            color: {muted};\n\
        }}\n\
        .card, frame > border {{\n\
            background-color: {card_bg};\n\
            background-image: {card_img};\n\
            color: {card_fg};\n\
            border: 1px solid {card_border};\n\
            border-radius: 10px;\n\
            padding: 16px;\n\
            box-shadow: {card_shadow};\n\
        }}\n\
        .bes-section {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: none;\n\
            border-radius: 0px;\n\
            padding: 6px 2px;\n\
            box-shadow: none;\n\
        }}\n\
        button:not(.titlebutton) {{\n\
            background-color: {btn_bg};\n\
            color: {card_fg};\n\
            border-radius: 999px;\n\
            padding: 6px 14px;\n\
            box-shadow: {card_shadow};\n\
            background-image: none;\n\
            border: 1px solid {border};\n\
            text-shadow: none;\n\
        }}\n\
        button:not(.titlebutton):hover {{\n\
            background-color: {btn_hover};\n\
            border-color: {accent};\n\
        }}\n\
        button.bes-flat-btn:not(.titlebutton), button.bes-flat-btn:backdrop {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            color: {card_fg};\n\
            border: 1px solid transparent;\n\
            border-radius: 999px;\n\
            padding: 6px 14px;\n\
            box-shadow: none;\n\
            text-shadow: none;\n\
        }}\n\
        button.bes-flat-btn:not(.titlebutton):hover {{\n\
            background-color: {btn_hover};\n\
            border-color: {card_border};\n\
        }}\n\
        button.accent-btn, .accent-btn {{\n\
            background-color: {accent};\n\
            color: {accent_fg};\n\
            font-weight: bold;\n\
            border-radius: 999px;\n\
            padding: 8px 18px;\n\
            border: none;\n\
            box-shadow: none;\n\
            background-image: none;\n\
        }}\n\
        button.accent-btn:hover, .accent-btn:hover {{\n\
            background-color: {accent};\n\
            opacity: 0.92;\n\
        }}\n\
        button.secondary-btn, .secondary-btn {{\n\
            background-color: {menu_bg};\n\
            color: {menu_fg};\n\
            border-radius: 999px;\n\
            padding: 8px 18px;\n\
            border: 1px solid {border};\n\
            box-shadow: {card_shadow};\n\
            background-image: none;\n\
        }}\n\
        combobox button:not(.titlebutton) {{\n\
            border-radius: 8px;\n\
            padding: 6px 10px;\n\
        }}\n\
        treeview header button:not(.titlebutton) {{\n\
            border-radius: 0px;\n\
            padding: 4px 8px;\n\
        }}\n\
        entry {{\n\
            border-radius: 8px;\n\
            border: 1px solid {border};\n\
            background-color: {menu_bg};\n\
            color: {menu_fg};\n\
            box-shadow: none;\n\
            background-image: none;\n\
            padding: 6px 10px;\n\
        }}\n\
        entry:focus {{\n\
            border-color: {accent};\n\
        }}\n\
        spinbutton {{ border-radius: 8px; box-shadow: none; }}\n\
        spinbutton button:not(.titlebutton) {{ border-radius: 6px; padding: 2px 6px; box-shadow: none; background-image: none; }}\n\
        scale trough {{ border-radius: 6px; box-shadow: none; background-color: {trough_bg}; }}\n\
        scale highlight {{ border-radius: 6px; background-color: {accent}; }}\n\
        scale slider {{ border-radius: 50%; background-color: {accent}; box-shadow: none; border: 2px solid {card_bg}; }}\n\
        switch, switch:hover, switch:backdrop {{ border-radius: 999px; box-shadow: none; background-color: {trough_bg}; background-image: none; border: 1px solid {border}; color: transparent; min-width: 44px; min-height: 24px; }}\n\
        switch:checked, switch:checked:hover, switch:checked:backdrop {{ background-color: {accent}; background-image: none; border: 1px solid {accent}; color: transparent; box-shadow: none; }}\n\
        switch:disabled {{ opacity: 0.45; }}\n\
        switch image {{ color: transparent; }}\n\
        switch slider, switch:hover slider, switch:backdrop slider, switch:checked slider, switch:checked:hover slider, switch:checked:backdrop slider {{ border-radius: 999px; background-color: #FFFFFF; background-image: none; border: none; min-width: 18px; min-height: 18px; margin: 2px; box-shadow: 0 1px 2px rgba(0, 0, 0, 0.22); }}\n\
        check:checked, check:checked:hover, check:checked:backdrop, radio:checked, radio:checked:hover, radio:checked:backdrop {{ background-color: {accent}; background-image: none; border-color: {accent}; color: #FFFFFF; box-shadow: none; }}\n\
        .display-monitor-card {{\n\
            background-color: {card_bg};\n\
            background-image: {card_img};\n\
            color: {card_fg};\n\
            border: 2px solid {border};\n\
            border-radius: 10px;\n\
            padding: 12px;\n\
        }}\n\
        .display-monitor-card-selected {{\n\
            background-color: {card_bg};\n\
            background-image: {card_img};\n\
            color: {card_fg};\n\
            border: 2px solid {accent};\n\
            border-radius: 10px;\n\
            padding: 12px;\n\
        }}\n\
        .display-monitor-card-disabled {{\n\
            background-color: {trough_bg};\n\
            border: 2px dashed {border};\n\
            border-radius: 10px;\n\
            padding: 12px;\n\
            opacity: 0.6;\n\
        }}\n"
    );

    sync_gtk_prefer_dark_theme(theme.is_dark());
    apply_css_to_slot(
        &app_css,
        &BASE_THEME_CSS_PROVIDER,
        GTK_STYLE_PROVIDER_PRIORITY_USER + 1,
    );
    apply_rollout_menu_theme(theme);
    queue_draw_all_toplevels();
}

/// Injects the active BesOS stylesheet globally across all GTK3 windows in the process
/// and starts the 200ms live theme watcher so open windows update when `active-theme.toml` changes.
pub fn apply_besos_theme() {
    let theme = load_active_theme_with_fallback(false);
    apply_besos_theme_for(&theme);

    if let Ok(mut guard) = LAST_THEME_STAMP.lock() {
        *guard = active_theme_file_stamp();
    }
    ensure_live_theme_watcher();
}

/// Applies high-contrast BesOS rollout, dropdown, context, and popover menu CSS
/// at `PRIORITY_USER + 50` so neither Adwaita defaults nor per-app rules obscure menus.
pub fn apply_rollout_menu_theme(theme: &BesTheme) {
    sync_gtk_prefer_dark_theme(theme.is_dark());
    let css = generate_rollout_menu_css(theme);
    apply_css_to_slot(
        &css,
        &ROLLOUT_MENU_CSS_PROVIDER,
        GTK_STYLE_PROVIDER_PRIORITY_USER + 50,
    );
}

/// Registers a callback invoked on the GTK main loop whenever `active-theme.toml` changes.
pub fn register_live_theme_callback(cb: fn(&BesTheme)) {
    if let Ok(mut hooks) = LIVE_THEME_HOOKS.lock() {
        hooks.push(LiveThemeHook::Simple(cb));
    }
    ensure_live_theme_watcher();
}

/// Registers a stateful live-retheme callback invoked on the GTK main loop whenever
/// `active-theme.toml` changes on disk.
pub fn register_live_theme_hook(cb: unsafe fn(&BesTheme, *mut c_void), user_data: *mut c_void) {
    if let Ok(mut hooks) = LIVE_THEME_HOOKS.lock() {
        hooks.push(LiveThemeHook::WithData(cb, user_data as usize));
    }
    ensure_live_theme_watcher();
}

/// Ensures the 200ms GLib main-loop watcher for `active-theme.toml` is installed once per process.
pub fn ensure_live_theme_watcher() {
    unsafe {
        if gdk_display_get_default().is_null() {
            return;
        }
    }
    if LIVE_THEME_WATCHER_STARTED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        if let Ok(mut guard) = LAST_THEME_STAMP.lock() {
            if guard.is_none() {
                *guard = active_theme_file_stamp();
            }
        }
        unsafe {
            g_timeout_add(200, Some(on_live_theme_poll_tick), std::ptr::null_mut());
        }
    }
}

unsafe extern "C" fn on_live_theme_poll_tick(_data: *mut c_void) -> gboolean {
    let current = active_theme_file_stamp();
    let changed = match LAST_THEME_STAMP.lock() {
        Ok(mut guard) if *guard != current => {
            *guard = current;
            true
        }
        _ => false,
    };
    if !changed {
        return 1;
    }

    let theme = load_active_theme_with_fallback(false);
    if BASE_THEME_CSS_PROVIDER.load(Ordering::Acquire) != 0 {
        apply_besos_theme_for(&theme);
    } else {
        apply_rollout_menu_theme(&theme);
    }

    let hooks = LIVE_THEME_HOOKS
        .lock()
        .map(|h| h.clone())
        .unwrap_or_default();
    for hook in hooks {
        match hook {
            LiveThemeHook::Simple(cb) => cb(&theme),
            LiveThemeHook::WithData(cb, raw_ptr) => cb(&theme, raw_ptr as *mut c_void),
        }
    }

    queue_draw_all_toplevels();
    1
}

fn apply_css_to_slot(css: &str, slot: &AtomicUsize, priority: u32) {
    unsafe {
        let display = gdk_display_get_default();
        if display.is_null() {
            return;
        }
        let screen = gdk_display_get_default_screen(display);
        if screen.is_null() {
            return;
        }

        let Ok(c_css) = CString::new(css) else {
            return;
        };
        let existing = slot.load(Ordering::Acquire) as *mut c_void;
        let provider = if !existing.is_null() {
            existing
        } else {
            let p = gtk_css_provider_new();
            if p.is_null() {
                return;
            }
            gtk_style_context_add_provider_for_screen(screen, p, priority);
            slot.store(p as usize, Ordering::Release);
            p
        };

        gtk_css_provider_load_from_data(
            provider,
            c_css.as_ptr(),
            css.len() as isize,
            std::ptr::null_mut(),
        );
    }
}

/// Applies an app-specific CSS stylesheet for the default screen on a reusable provider
/// layered above [`apply_besos_theme`] so repeated updates never leak providers.
pub fn apply_css_for_screen(css: &str) {
    apply_css_to_slot(
        css,
        &EXTRA_SCREEN_CSS_PROVIDER,
        GTK_STYLE_PROVIDER_PRIORITY_USER + 2,
    );
}
