//! Unified Dragon GTK3/GTK4 stylesheet generator: tonal surfaces, unified borderless
//! headerbars, minimalist ghost window controls with BesOS-teal Close hover, opt-in
//! 2px active-window focus border, and zero-corner maximized flattening.

use crate::theme_model::{BesTheme, ComponentType};

use super::menu_css::{generate_rollout_menu_css, rollout_accent_fg_hex};
use super::widgets_css::{generate_notebook_tabs_css, generate_surface_css};

/// Generates unified Dragon GTK3/GTK4 CSS enforcing active tonal surfaces, continuous
/// 12px outer corners, borderless headerbars, ghost window controls, and optional focus border.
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
    let accent_fg = rollout_accent_fg_hex(accent, is_dark);

    // Glass windows use high-legibility 0.90 opacity + crisp 1px specular outer border.
    // Headerbar and window body share identical flat rgba fill with zero seam shadow at the junction.
    // Keep CSD decoration shadow geometry (`0 6px 20px`) identical across all four themes so
    // toggling Light/Dark or Solid/Glass never shifts Wayland CSD shadow margins or window size.
    let (
        deco_bg,
        deco_border,
        deco_shadow,
        win_bg,
        win_bg_img,
        win_shadow,
        header_bg,
        header_bg_img,
        header_shadow,
        task_bg,
        menu_bg,
        border,
    ) = if is_glass {
        if is_dark {
            (
                "transparent",
                "rgba(255, 255, 255, 0.16)",
                "0 6px 20px rgba(0, 0, 0, 0.45)",
                "rgba(26, 31, 38, 0.90)",
                "none",
                "none",
                "rgba(26, 31, 38, 0.90)",
                "none",
                "inset 0 1px 0 rgba(255, 255, 255, 0.14)",
                "rgba(34, 40, 50, 0.88)",
                "rgba(43, 51, 64, 0.86)",
                "rgba(255, 255, 255, 0.14)",
            )
        } else {
            (
                "transparent",
                "rgba(255, 255, 255, 0.72)",
                "0 6px 20px rgba(15, 23, 42, 0.16)",
                "rgba(244, 246, 249, 0.90)",
                "none",
                "none",
                "rgba(244, 246, 249, 0.90)",
                "none",
                "inset 0 1px 0 rgba(255, 255, 255, 0.82)",
                "rgba(231, 236, 242, 0.88)",
                "rgba(255, 255, 255, 0.88)",
                "rgba(148, 163, 184, 0.34)",
            )
        }
    } else {
        (
            theme.window_color.as_str(),
            theme.window_border.as_str(),
            if is_dark {
                "0 6px 20px rgba(0, 0, 0, 0.42)"
            } else {
                "0 6px 20px rgba(15, 23, 42, 0.14)"
            },
            theme.window_color.as_str(),
            "none",
            "none",
            theme.window_color.as_str(),
            "none",
            "none",
            theme.taskbar_color.as_str(),
            theme.menu_color.as_str(),
            theme.window_border.as_str(),
        )
    };

    // Opt-in 2px accent active-window ring: keep `border` constant at 1px and slot-match a
    // 2-entry `box-shadow` list (`0 0 0 1px <ring>, {deco_shadow}`) across both `decoration` and
    // `decoration:backdrop` with `transition: none;` (overriding Adwaita's 200ms backdrop
    // transition) so GTK3 CSD shadow extents never dip or shake windows on focus switches.
    let backdrop_deco_shadow = format!("0 0 0 1px transparent, {deco_shadow}");
    let (active_deco_border, active_deco_shadow) = if theme.active_window_border {
        (
            format!("1px solid {accent}"),
            format!("0 0 0 1px {accent}, {deco_shadow}"),
        )
    } else {
        (format!("1px solid {deco_border}"), backdrop_deco_shadow.clone())
    };

    // Minimalist ghost glyphs with soft hover pills; Close hover uses the active system accent.
    let (ctrl_fg, ctrl_backdrop_fg, ctrl_hover_bg) = if is_dark {
        ("#CBD5E1", "rgba(203, 213, 225, 0.55)", "rgba(255, 255, 255, 0.11)")
    } else {
        ("#334155", "rgba(51, 65, 85, 0.52)", "rgba(15, 23, 42, 0.08)")
    };
    let close_hover_bg = accent.as_str();
    let close_hover_fg = accent_fg;

    let active_tab_bg = if is_glass {
        if is_dark {
            "rgba(43, 51, 64, 0.86)"
        } else {
            "rgba(255, 255, 255, 0.90)"
        }
    } else {
        theme.menu_color.as_str()
    };

    let surface_css = generate_surface_css(
        is_glass,
        is_dark,
        border,
        accent,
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
        "/* Dragon Unified Active Theme GTK Stylesheet: {name} */\n\
        decoration {{\n\
            border-radius: 12px;\n\
            margin: 10px;\n\
            border: {active_deco_border};\n\
            background-color: {deco_bg};\n\
            background-image: none;\n\
            box-shadow: {active_deco_shadow};\n\
            transition: none;\n\
        }}\n\
        decoration:backdrop {{\n\
            border-radius: 12px;\n\
            margin: 10px;\n\
            border: 1px solid {deco_border};\n\
            background-color: {deco_bg};\n\
            background-image: none;\n\
            box-shadow: {backdrop_deco_shadow};\n\
            transition: none;\n\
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
            background-color: {header_bg};\n\
            background-image: {header_bg_img};\n\
            color: {win_fg};\n\
            border: none;\n\
            border-bottom: none;\n\
            border-top-left-radius: 12px;\n\
            border-top-right-radius: 12px;\n\
            border-bottom-left-radius: 0px;\n\
            border-bottom-right-radius: 0px;\n\
            box-shadow: {header_shadow};\n\
            margin: 0;\n\
        }}\n\
        headerbar label,\n\
        headerbar .title,\n\
        .titlebar label,\n\
        .titlebar .title {{\n\
            color: {win_fg};\n\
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
            margin: 0px;\n\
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
        windowcontrols button {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            color: {ctrl_fg};\n\
            border-radius: 999px;\n\
            min-width: 26px;\n\
            min-height: 26px;\n\
            margin: 3px 3px;\n\
            padding: 0;\n\
            border: none;\n\
            box-shadow: none;\n\
            outline: none;\n\
            text-shadow: none;\n\
            -gtk-icon-shadow: none;\n\
            -gtk-icon-style: symbolic;\n\
        }}\n\
        headerbar button.titlebutton:backdrop,\n\
        .titlebar button.titlebutton:backdrop,\n\
        windowcontrols button:backdrop {{\n\
            background-color: transparent;\n\
            color: {ctrl_backdrop_fg};\n\
        }}\n\
        headerbar button.titlebutton image,\n\
        .titlebar button.titlebutton image,\n\
        windowcontrols button image {{\n\
            color: {ctrl_fg};\n\
            -gtk-icon-shadow: none;\n\
        }}\n\
        headerbar button.titlebutton:backdrop image,\n\
        .titlebar button.titlebutton:backdrop image,\n\
        windowcontrols button:backdrop image {{\n\
            color: {ctrl_backdrop_fg};\n\
        }}\n\
        headerbar button.titlebutton.minimize:hover,\n\
        headerbar button.titlebutton.maximize:hover,\n\
        headerbar button.titlebutton.restore:hover,\n\
        .titlebar button.titlebutton.minimize:hover,\n\
        .titlebar button.titlebutton.maximize:hover,\n\
        .titlebar button.titlebutton.restore:hover,\n\
        button.titlebutton.minimize:hover,\n\
        button.titlebutton.maximize:hover,\n\
        button.titlebutton.restore:hover,\n\
        windowcontrols button.minimize:hover,\n\
        windowcontrols button.maximize:hover,\n\
        windowcontrols button.restore:hover,\n\
        windowcontrols button.maximize:checked:hover {{\n\
            background-color: {ctrl_hover_bg};\n\
            background-image: none;\n\
            color: {ctrl_fg};\n\
        }}\n\
        headerbar button.titlebutton.close:hover,\n\
        headerbar button.titlebutton.close:not(.appmenu):hover,\n\
        .titlebar button.titlebutton.close:hover,\n\
        button.titlebutton.close:hover,\n\
        headerbar button.titlebutton.close:backdrop:hover,\n\
        windowcontrols button.close:hover {{\n\
            background-color: {close_hover_bg};\n\
            background-image: none;\n\
            color: {close_hover_fg};\n\
        }}\n\
        headerbar button.titlebutton.close:hover image,\n\
        .titlebar button.titlebutton.close:hover image,\n\
        button.titlebutton.close:hover image,\n\
        windowcontrols button.close:hover image {{\n\
            color: {close_hover_fg};\n\
        }}\n{surface_css}{notebook_css}{rollout_menu_css}"
    )
}
