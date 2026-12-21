//! Top-level unified BesOS GTK3/GTK4 window, headerbar, corner-flattening,
//! and squircle window-control stylesheet generator.

use crate::theme_model::{BesTheme, ComponentType};

use super::menu_css::generate_rollout_menu_css;
use super::widgets_css::{generate_notebook_tabs_css, generate_surface_css};

/// Generates unified BesOS GTK3/GTK4 CSS enforcing active theme colors, continuous
/// 12px outer window corners across headerbar and body, and agreed squircle controls.
pub fn generate_besos_gtk_css(theme: &BesTheme) -> String {
    let is_dark = theme.is_dark();
    let is_glass = theme.is_glass();

    let glass_fg = if is_dark { "#F8FAFC" } else { "#0F172A" };
    let win_fg = if is_glass {
        glass_fg
    } else {
        theme
            .get_component_color(ComponentType::Window)
            .contrasting_text_hex()
    };
    let task_fg = if is_glass {
        glass_fg
    } else {
        theme
            .get_component_color(ComponentType::Taskbar)
            .contrasting_text_hex()
    };
    let menu_fg = if is_glass {
        glass_fg
    } else {
        theme
            .get_component_color(ComponentType::Menu)
            .contrasting_text_hex()
    };
    let accent = &theme.taskbar_accent;
    let accent_fg = theme
        .get_component_color(ComponentType::Accent)
        .contrasting_text_hex();

    let (
        deco_bg,
        deco_border,
        deco_shadow,
        win_bg,
        win_bg_img,
        win_shadow,
        task_bg,
        task_bg_img,
        task_border,
        task_shadow,
        menu_bg,
        border,
    ) = if is_glass {
        if is_dark {
            (
                "transparent",
                "rgba(255, 255, 255, 0.24)",
                "0 4px 16px rgba(0, 0, 0, 0.40)",
                "rgba(32, 39, 49, 0.68)",
                "linear-gradient(155deg, rgba(255, 255, 255, 0.13) 0%, rgba(66, 73, 82, 0.14) 48%, rgba(16, 20, 26, 0.34) 100%)",
                "none",
                "rgba(24, 30, 38, 0.76)",
                "linear-gradient(180deg, rgba(255, 255, 255, 0.14) 0%, rgba(24, 30, 38, 0.06) 100%)",
                "rgba(255, 255, 255, 0.16)",
                "inset 0 1px 0 rgba(255, 255, 255, 0.24)",
                "rgba(44, 52, 64, 0.62)",
                "rgba(255, 255, 255, 0.18)",
            )
        } else {
            (
                "transparent",
                "rgba(255, 255, 255, 0.68)",
                "0 4px 16px rgba(15, 23, 42, 0.26)",
                "rgba(214, 224, 238, 0.68)",
                "linear-gradient(155deg, rgba(255, 255, 255, 0.46) 0%, rgba(200, 212, 230, 0.16) 48%, rgba(163, 170, 190, 0.28) 100%)",
                "none",
                "rgba(232, 238, 248, 0.76)",
                "linear-gradient(180deg, rgba(255, 255, 255, 0.48) 0%, rgba(206, 214, 228, 0.14) 100%)",
                "rgba(255, 255, 255, 0.54)",
                "inset 0 1px 0 rgba(255, 255, 255, 0.84)",
                "rgba(246, 249, 254, 0.66)",
                "rgba(100, 116, 139, 0.36)",
            )
        }
    } else {
        (
            theme.window_color.as_str(),
            theme.window_border.as_str(),
            "0 4px 16px rgba(0, 0, 0, 0.28)",
            theme.window_color.as_str(),
            "none",
            "none",
            theme.taskbar_color.as_str(),
            "none",
            theme.window_border.as_str(),
            "none",
            theme.menu_color.as_str(),
            theme.window_border.as_str(),
        )
    };

    let (close_bg, close_hover, close_fg, ctrl_bg, ctrl_hover, ctrl_fg) = if is_dark {
        ("#00A896", "#2DD4BF", "#000000", "#A3AABE", "#B4BACB", "#000000")
    } else {
        ("#014D4E", "#026B6C", "#FFFFFF", "#424952", "#525A65", "#FFFFFF")
    };

    let active_tab_bg = if is_glass {
        if is_dark {
            "rgba(50, 58, 70, 0.78)"
        } else {
            "rgba(250, 252, 255, 0.80)"
        }
    } else if is_dark {
        theme.taskbar_color.as_str()
    } else if theme.menu_color.eq_ignore_ascii_case("#FFFFFF") {
        "#E8EAEF"
    } else {
        theme.menu_color.as_str()
    };

    let surface_css = generate_surface_css(
        is_glass,
        is_dark,
        border,
        menu_bg,
        menu_fg,
        task_bg,
        task_fg,
        active_tab_bg,
    );
    let notebook_css = generate_notebook_tabs_css(theme, active_tab_bg);
    let rollout_menu_css = generate_rollout_menu_css(theme);
    let name = &theme.name;

    format!(
        "/* BesOS Unified Active Theme GTK Stylesheet: {name} */\n\
        decoration,\n\
        decoration:backdrop {{\n\
            border-radius: 12px;\n\
            border: 1px solid {deco_border};\n\
            background-color: {deco_bg};\n\
            background-image: none;\n\
            box-shadow: {deco_shadow};\n\
        }}\n\
        window,\n\
        window.background,\n\
        window.csd,\n\
        dialog {{\n\
            background-color: {win_bg};\n\
            background-image: {win_bg_img};\n\
            color: {win_fg};\n\
            border-radius: 12px;\n\
            border-color: {border};\n\
            box-shadow: {win_shadow};\n\
        }}\n\
        window.csd,\n\
        window.background.csd {{\n\
            border-top-left-radius: 0px;\n\
            border-top-right-radius: 0px;\n\
            border-bottom-left-radius: 12px;\n\
            border-bottom-right-radius: 12px;\n\
        }}\n\
        .background .titlebar,\n\
        .background .titlebar:backdrop,\n\
        headerbar,\n\
        headerbar:backdrop,\n\
        headerbar.titlebar,\n\
        headerbar.titlebar:backdrop,\n\
        headerbar.default-decoration,\n\
        headerbar.default-decoration:backdrop,\n\
        window headerbar:first-child,\n\
        window headerbar:last-child,\n\
        window headerbar:only-child,\n\
        window separator:first-child + headerbar,\n\
        .titlebar:not(headerbar) {{\n\
            background-color: {task_bg};\n\
            background-image: {task_bg_img};\n\
            color: {task_fg};\n\
            border-top: none;\n\
            border-left: none;\n\
            border-right: none;\n\
            border-bottom: 1px solid {task_border};\n\
            border-top-left-radius: 12px;\n\
            border-top-right-radius: 12px;\n\
            border-bottom-left-radius: 0px;\n\
            border-bottom-right-radius: 0px;\n\
            box-shadow: {task_shadow};\n\
            margin: 0;\n\
        }}\n\
        headerbar label,\n\
        headerbar .title,\n\
        .titlebar label,\n\
        .titlebar .title {{\n\
            color: {task_fg};\n\
            text-shadow: none;\n\
        }}\n\
        window > box,\n\
        window > grid,\n\
        window > scrolledwindow,\n\
        window > paned,\n\
        window > stack,\n\
        .launcher-header,\n\
        .header-bar,\n\
        .aronnax-headerbar {{\n\
            border-top-left-radius: 0px;\n\
            border-top-right-radius: 0px;\n\
        }}\n\
        scrolledwindow,\n\
        viewport {{\n\
            background-color: transparent;\n\
            border: none;\n\
        }}\n\
        window.maximized,\n\
        window.maximized:backdrop,\n\
        window.background.maximized,\n\
        window.background.maximized:backdrop,\n\
        window.csd.maximized,\n\
        window.csd.maximized:backdrop,\n\
        dialog.maximized,\n\
        dialog.maximized:backdrop,\n\
        window.tiled,\n\
        window.tiled:backdrop,\n\
        window.background.tiled,\n\
        window.tiled-top,\n\
        window.tiled-bottom,\n\
        window.tiled-left,\n\
        window.tiled-right,\n\
        window.fullscreen,\n\
        window.fullscreen:backdrop,\n\
        window.background.fullscreen,\n\
        window.solid-csd,\n\
        window.solid-csd:backdrop,\n\
        window.maximized > decoration,\n\
        window.maximized > decoration:backdrop,\n\
        window.maximized decoration,\n\
        window.maximized decoration:backdrop,\n\
        window.tiled > decoration,\n\
        window.tiled decoration,\n\
        window.tiled decoration:backdrop,\n\
        window.tiled-top decoration,\n\
        window.tiled-bottom decoration,\n\
        window.tiled-left decoration,\n\
        window.tiled-right decoration,\n\
        window.fullscreen > decoration,\n\
        window.fullscreen decoration,\n\
        window.fullscreen decoration:backdrop,\n\
        window.solid-csd decoration,\n\
        window.solid-csd decoration:backdrop {{\n\
            border-radius: 0px;\n\
            border-top-left-radius: 0px;\n\
            border-top-right-radius: 0px;\n\
            border-bottom-left-radius: 0px;\n\
            border-bottom-right-radius: 0px;\n\
            border: none;\n\
            box-shadow: none;\n\
        }}\n\
        window.maximized .titlebar,\n\
        window.maximized .titlebar:backdrop,\n\
        window.maximized .titlebar:not(headerbar),\n\
        window.maximized .titlebar:not(headerbar):backdrop,\n\
        window.background.maximized .titlebar,\n\
        window.background.maximized .titlebar:backdrop,\n\
        window.csd.maximized .titlebar,\n\
        window.csd.maximized .titlebar:backdrop,\n\
        window.csd.maximized headerbar,\n\
        window.csd.maximized headerbar:backdrop,\n\
        window.maximized headerbar,\n\
        window.maximized headerbar:backdrop,\n\
        window.maximized headerbar.titlebar,\n\
        window.maximized headerbar.titlebar:backdrop,\n\
        window.maximized headerbar.default-decoration,\n\
        window.maximized headerbar.default-decoration:backdrop,\n\
        window.maximized headerbar.titlebar.default-decoration,\n\
        window.maximized headerbar.titlebar.default-decoration:backdrop,\n\
        window.maximized headerbar:first-child,\n\
        window.maximized headerbar:last-child,\n\
        window.maximized headerbar:only-child,\n\
        window.maximized .titlebar headerbar,\n\
        window.maximized .titlebar > headerbar:first-child,\n\
        window.maximized .titlebar > headerbar:last-child,\n\
        window.maximized separator:first-child + headerbar,\n\
        window.maximized statusbar,\n\
        window.maximized actionbar,\n\
        window.tiled .titlebar,\n\
        window.tiled .titlebar:backdrop,\n\
        window.background.tiled .titlebar,\n\
        window.background.tiled .titlebar:backdrop,\n\
        window.tiled headerbar,\n\
        window.tiled headerbar:backdrop,\n\
        window.tiled headerbar.titlebar,\n\
        window.tiled headerbar.titlebar:backdrop,\n\
        window.tiled headerbar.default-decoration,\n\
        window.tiled headerbar.default-decoration:backdrop,\n\
        window.tiled-top .titlebar,\n\
        window.tiled-top headerbar,\n\
        window.tiled-bottom .titlebar,\n\
        window.tiled-bottom headerbar,\n\
        window.tiled-left .titlebar,\n\
        window.tiled-left headerbar,\n\
        window.tiled-right .titlebar,\n\
        window.tiled-right headerbar,\n\
        window.fullscreen .titlebar,\n\
        window.fullscreen .titlebar:backdrop,\n\
        window.background.fullscreen .titlebar,\n\
        window.background.fullscreen .titlebar:backdrop,\n\
        window.fullscreen headerbar,\n\
        window.fullscreen headerbar:backdrop,\n\
        window.fullscreen headerbar.titlebar,\n\
        window.fullscreen headerbar.default-decoration,\n\
        window.solid-csd .titlebar,\n\
        window.solid-csd headerbar {{\n\
            border-radius: 0px;\n\
            border-top-left-radius: 0px;\n\
            border-top-right-radius: 0px;\n\
            border-bottom-left-radius: 0px;\n\
            border-bottom-right-radius: 0px;\n\
            box-shadow: none;\n\
        }}\n\
        .taskbar-panel {{\n\
            background-color: {task_bg};\n\
            color: {task_fg};\n\
        }}\n\
        .menu-surface {{\n\
            background-color: {menu_bg};\n\
            color: {menu_fg};\n\
        }}\n\
        .accent-btn, .accent-color {{\n\
            background-color: {accent};\n\
            background-image: none;\n\
            color: {accent_fg};\n\
        }}\n\
        headerbar button.titlebutton,\n\
        headerbar button.titlebutton:not(.appmenu),\n\
        headerbar.default-decoration button.titlebutton,\n\
        headerbar.default-decoration button.titlebutton:not(.appmenu),\n\
        .titlebar button.titlebutton,\n\
        .titlebar button.titlebutton:not(.appmenu),\n\
        .titlebar button.titlebutton:backdrop,\n\
        headerbar button.titlebutton:backdrop,\n\
        windowcontrols button,\n\
        windowcontrols button:backdrop {{\n\
            border-radius: 7px;\n\
            min-width: 26px;\n\
            min-height: 26px;\n\
            margin: 3px 3px;\n\
            padding: 0;\n\
            border: none;\n\
            box-shadow: none;\n\
            outline: none;\n\
            background-image: none;\n\
            text-shadow: none;\n\
            -gtk-icon-shadow: none;\n\
            -gtk-icon-style: symbolic;\n\
        }}\n\
        headerbar button.titlebutton.close,\n\
        headerbar button.titlebutton.close:not(.appmenu),\n\
        headerbar.default-decoration button.titlebutton.close,\n\
        .titlebar button.titlebutton.close,\n\
        .titlebar button.titlebutton.close:not(.appmenu),\n\
        button.titlebutton.close,\n\
        button.titlebutton.close:backdrop,\n\
        headerbar button.titlebutton.close:backdrop,\n\
        windowcontrols button.close,\n\
        windowcontrols button.close:backdrop {{\n\
            background-color: {close_bg};\n\
            background-image: none;\n\
            color: {close_fg};\n\
            border-radius: 7px;\n\
        }}\n\
        headerbar button.titlebutton.close image,\n\
        .titlebar button.titlebutton.close image,\n\
        button.titlebutton.close image,\n\
        windowcontrols button.close image {{\n\
            color: {close_fg};\n\
            -gtk-icon-shadow: none;\n\
        }}\n\
        headerbar button.titlebutton.close:hover,\n\
        headerbar button.titlebutton.close:not(.appmenu):hover,\n\
        .titlebar button.titlebutton.close:hover,\n\
        button.titlebutton.close:hover,\n\
        headerbar button.titlebutton.close:backdrop:hover,\n\
        windowcontrols button.close:hover {{\n\
            background-color: {close_hover};\n\
            background-image: none;\n\
            color: {close_fg};\n\
        }}\n\
        headerbar button.titlebutton.minimize,\n\
        headerbar button.titlebutton.minimize:not(.appmenu),\n\
        headerbar button.titlebutton.maximize,\n\
        headerbar button.titlebutton.maximize:not(.appmenu),\n\
        headerbar button.titlebutton.restore,\n\
        headerbar button.titlebutton.restore:not(.appmenu),\n\
        headerbar.default-decoration button.titlebutton.minimize,\n\
        headerbar.default-decoration button.titlebutton.maximize,\n\
        .titlebar button.titlebutton.minimize,\n\
        .titlebar button.titlebutton.maximize,\n\
        .titlebar button.titlebutton.restore,\n\
        button.titlebutton.minimize,\n\
        button.titlebutton.maximize,\n\
        button.titlebutton.restore,\n\
        headerbar button.titlebutton.minimize:backdrop,\n\
        headerbar button.titlebutton.maximize:backdrop,\n\
        headerbar button.titlebutton.restore:backdrop,\n\
        window.maximized headerbar button.titlebutton.maximize,\n\
        windowcontrols button.minimize,\n\
        windowcontrols button.maximize,\n\
        windowcontrols button.restore,\n\
        windowcontrols button.maximize:checked {{\n\
            background-color: {ctrl_bg};\n\
            background-image: none;\n\
            color: {ctrl_fg};\n\
            border-radius: 7px;\n\
        }}\n\
        headerbar button.titlebutton.minimize image,\n\
        headerbar button.titlebutton.maximize image,\n\
        headerbar button.titlebutton.restore image,\n\
        button.titlebutton.minimize image,\n\
        button.titlebutton.maximize image,\n\
        button.titlebutton.restore image,\n\
        windowcontrols button.minimize image,\n\
        windowcontrols button.maximize image,\n\
        windowcontrols button.restore image {{\n\
            color: {ctrl_fg};\n\
            -gtk-icon-shadow: none;\n\
        }}\n\
        headerbar button.titlebutton.minimize:hover,\n\
        headerbar button.titlebutton.minimize:not(.appmenu):hover,\n\
        headerbar button.titlebutton.maximize:hover,\n\
        headerbar button.titlebutton.maximize:not(.appmenu):hover,\n\
        headerbar button.titlebutton.restore:hover,\n\
        .titlebar button.titlebutton.minimize:hover,\n\
        .titlebar button.titlebutton.maximize:hover,\n\
        .titlebar button.titlebutton.restore:hover,\n\
        button.titlebutton.minimize:hover,\n\
        button.titlebutton.maximize:hover,\n\
        button.titlebutton.restore:hover,\n\
        headerbar button.titlebutton.minimize:backdrop:hover,\n\
        headerbar button.titlebutton.maximize:backdrop:hover,\n\
        window.maximized headerbar button.titlebutton.maximize:hover,\n\
        windowcontrols button.minimize:hover,\n\
        windowcontrols button.maximize:hover,\n\
        windowcontrols button.restore:hover,\n\
        windowcontrols button.maximize:checked:hover {{\n\
            background-color: {ctrl_hover};\n\
            background-image: none;\n\
            color: {ctrl_fg};\n\
        }}\n{surface_css}{notebook_css}{rollout_menu_css}"
    )
}
