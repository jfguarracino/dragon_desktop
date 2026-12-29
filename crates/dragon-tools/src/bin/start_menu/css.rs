//! Theme-adaptive GTK3 CSS generation and live theme binding for `bes-start-menu`.

use dragon_ui::gtk_sys::{
    apply_css_for_screen, apply_rollout_menu_theme, register_live_theme_callback,
};
use dragon_ui::system_status::generate_besos_gtk_css;
use dragon_ui::theme_model::{BesTheme, ComponentType};

pub fn build_launcher_theme_css(theme: &BesTheme) -> String {
    let base_css = generate_besos_gtk_css(theme);
    let is_dark = theme.is_dark();
    let is_glass = theme.is_glass();
    let (task_bg, menu_bg, border) = if is_glass {
        if is_dark {
            (
                "rgba(24, 30, 39, 0.74)",
                "rgba(34, 41, 52, 0.72)",
                "rgba(255, 255, 255, 0.22)",
            )
        } else {
            (
                "rgba(226, 233, 245, 0.74)",
                "rgba(242, 246, 252, 0.72)",
                "rgba(255, 255, 255, 0.66)",
            )
        }
    } else {
        (
            theme.taskbar_color.as_str(),
            theme.menu_color.as_str(),
            theme.window_border.as_str(),
        )
    };
    let task_fg = if is_glass {
        if is_dark { "#F8FAFC" } else { "#0F172A" }
    } else {
        theme
            .get_component_color(ComponentType::Taskbar)
            .contrasting_text_hex()
    };
    let menu_fg = if is_glass {
        if is_dark { "#F8FAFC" } else { "#0F172A" }
    } else {
        theme
            .get_component_color(ComponentType::Menu)
            .contrasting_text_hex()
    };
    let accent = &theme.menu_accent;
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

    format!(
        r#"
        {base_css}
        window.launcher-window-frameless,
        window.launcher-window-frameless:backdrop {{
            background-color: transparent;
            background-image: none;
            box-shadow: none;
        }}
        .launcher-card {{
            background-color: {menu_bg};
            background-image: none;
            border: 1px solid {border};
            border-radius: 12px;
        }}
        .launchpad-titlebar {{
            padding: 8px 14px;
            min-height: 44px;
        }}
        .launcher-header {{
            background-color: {task_bg};
            background-image: none;
            color: {task_fg};
            border-bottom: 1px solid {border};
            border-top-left-radius: 11px;
            border-top-right-radius: 11px;
            padding: 12px 16px;
        }}
        .menu-sidebar {{
            background-color: {task_bg};
            background-image: none;
            color: {task_fg};
            border-right: 1px solid {border};
            border-bottom-left-radius: 11px;
            padding: 10px;
        }}
        .menu-apps-pane {{
            background-color: {menu_bg};
            background-image: none;
            color: {menu_fg};
            border-bottom-right-radius: 11px;
        }}
        .section-banner {{
            color: {accent};
            padding: 10px 14px 4px 14px;
        }}
        button.menu-row-btn, button.menu-row-btn:backdrop {{
            background-color: transparent;
            background-image: none;
            box-shadow: none;
            text-shadow: none;
            color: {menu_fg};
            border: 1px solid transparent;
            border-radius: 8px;
            padding: 7px 10px;
        }}
        button.menu-row-btn label {{
            color: {menu_fg};
        }}
        button.menu-row-btn:hover, button.menu-row-btn:active,
        button.menu-row-btn.kbd-selected {{
            background-color: {accent};
            background-image: none;
            color: {accent_fg};
        }}
        button.menu-row-btn.kbd-selected {{
            border-color: {accent_fg};
        }}
        button.menu-row-btn:hover label,
        button.menu-row-btn.kbd-selected label {{
            color: {accent_fg};
        }}
        button.grid-tile-btn, button.grid-tile-btn:backdrop, button.grid-tile-btn:focus {{
            background-color: transparent;
            background-image: none;
            box-shadow: none;
            text-shadow: none;
            color: {menu_fg};
            border: none;
            outline: none;
            border-radius: 10px;
            padding: 10px 8px;
        }}
        button.grid-tile-btn label, button.grid-tile-btn:backdrop label {{
            color: {menu_fg};
        }}
        button.grid-tile-btn:hover, button.grid-tile-btn:active,
        button.grid-tile-btn.kbd-selected {{
            background-color: {accent};
            background-image: none;
            color: {accent_fg};
            border: none;
        }}
        button.grid-tile-btn.kbd-selected {{
            box-shadow: inset 0 0 0 2px {accent_fg};
        }}
        button.grid-tile-btn:hover label,
        button.grid-tile-btn.kbd-selected label {{
            color: {accent_fg};
        }}
        button.sidebar-btn, button.sidebar-btn:backdrop {{
            background-color: transparent;
            background-image: none;
            box-shadow: none;
            text-shadow: none;
            color: {task_fg};
            border: 1px solid transparent;
            border-radius: 999px;
            padding: 4px 14px;
        }}
        button.sidebar-btn label {{
            color: {task_fg};
        }}
        button.sidebar-btn:hover, button.sidebar-btn:active,
        button.cat-btn-active, button.cat-btn-active:backdrop {{
            background-color: {accent};
            background-image: none;
            color: {accent_fg};
            border-color: {accent};
        }}
        button.sidebar-btn.kbd-selected {{
            border: 2px solid {accent_fg};
        }}
        button.sidebar-btn:hover label, button.cat-btn-active label {{
            color: {accent_fg};
            font-weight: bold;
        }}
        .dim-sub {{
            color: {muted};
            font-size: 11px;
        }}
        entry, entry:backdrop {{
            background-color: {menu_bg};
            background-image: none;
            color: {menu_fg};
            border: 1px solid {border};
            border-radius: 8px;
            padding: 6px 10px;
            box-shadow: none;
        }}
        entry:focus {{
            border-color: {accent};
        }}
        button.close-action-btn, button.close-action-btn:backdrop {{
            background-color: {accent};
            background-image: none;
            box-shadow: none;
            text-shadow: none;
            color: {accent_fg};
            font-weight: bold;
            border-radius: 999px;
            padding: 6px 16px;
            border: none;
        }}
        button.close-action-btn label {{
            color: {accent_fg};
        }}
        button.close-action-btn:hover {{
            opacity: 0.9;
        }}
        button.lock-launcher-btn, button.lock-launcher-btn:backdrop,
        button.power-launcher-btn, button.power-launcher-btn:backdrop {{
            background-color: transparent;
            background-image: none;
            box-shadow: none;
            text-shadow: none;
            color: {task_fg};
            border: 1px solid transparent;
            border-radius: 999px;
            padding: 3px 12px 3px 3px;
        }}
        button.lock-launcher-btn, button.lock-launcher-btn:backdrop {{
            padding: 3px;
        }}
        button.power-launcher-btn label {{
            color: {menu_fg};
        }}
        .menu-sidebar button.power-launcher-btn label {{
            color: {task_fg};
        }}
        button.lock-launcher-btn:hover, button.power-launcher-btn:hover,
        button.lock-launcher-btn.kbd-selected, button.power-launcher-btn.kbd-selected {{
            background-color: {accent};
            border-color: {accent_fg};
        }}
        button.power-launcher-btn:hover label, .menu-sidebar button.power-launcher-btn:hover label,
        button.power-launcher-btn.kbd-selected label, .menu-sidebar button.power-launcher-btn.kbd-selected label {{
            color: {accent_fg};
        }}
    "#
    )
}

/// Applies launcher theme CSS, rollout menu styling, and registers live theme updates.
pub unsafe fn apply_launcher_theme(theme: &BesTheme) {
    apply_css_for_screen(&build_launcher_theme_css(theme));
    apply_rollout_menu_theme(theme);
    register_live_theme_callback(|t| {
        apply_css_for_screen(&build_launcher_theme_css(t));
        apply_rollout_menu_theme(t);
    });
}
