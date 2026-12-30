//! High-contrast GTK3/GTK4 rollout, dropdown, context, and popover menu CSS.

use crate::color::ColorRgb;
use crate::theme_model::BesTheme;

/// Selects pure black (`#000000`) or pure white (`#FFFFFF`) text using WCAG 2.1 relative
/// luminance so hover highlights in rollout menus always achieve maximum contrast
/// (e.g. `#000000` on Dark Mode `#00A896` teal = 6.76:1; `#FFFFFF` on Light Mode `#014D4E` = 9.65:1).
pub fn rollout_accent_fg_hex(accent_hex: &str, is_dark: bool) -> &'static str {
    let Ok(rgb) = ColorRgb::from_hex(accent_hex) else {
        return if is_dark { "#000000" } else { "#FFFFFF" };
    };
    let lin = |c: u8| -> f64 {
        let s = f64::from(c) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b);
    let contrast_white = 1.05 / (lum + 0.05);
    let contrast_black = (lum + 0.05) / 0.05;
    if contrast_black >= contrast_white {
        "#000000"
    } else {
        "#FFFFFF"
    }
}

/// Generates high-contrast CSS for GTK3/GTK4 rollout, dropdown, context, and popover menus.
/// - Light theme: black text (`#000000`) over white background (`#FFFFFF` / frosted white in Glass).
/// - Dark theme: white text (`#FFFFFF`) over black background (`#000000` / frosted black in Glass).
pub fn generate_rollout_menu_css(theme: &BesTheme) -> String {
    let is_dark = theme.is_dark();
    let is_glass = theme.is_glass();
    let (popup_bg, popup_fg, popup_disabled, popup_sep) = if is_dark {
        if is_glass {
            (
                "rgba(0, 0, 0, 0.92)",
                "#FFFFFF",
                "#9CA3AF",
                "rgba(255, 255, 255, 0.16)",
            )
        } else {
            ("#000000", "#FFFFFF", "#9CA3AF", "#333A45")
        }
    } else if is_glass {
        (
            "rgba(255, 255, 255, 0.94)",
            "#000000",
            "#475569",
            "rgba(15, 23, 42, 0.14)",
        )
    } else {
        ("#FFFFFF", "#000000", "#64748B", "#CBD5E1")
    };
    let border = if is_glass {
        if is_dark {
            "rgba(255, 255, 255, 0.24)"
        } else {
            "rgba(100, 116, 139, 0.42)"
        }
    } else {
        theme.window_border.as_str()
    };
    let accent = &theme.taskbar_accent;
    let accent_fg = rollout_accent_fg_hex(accent, is_dark);

    format!(
        "\n        window.popup,\n\
        window.background.popup,\n\
        window.csd.popup,\n\
        window.background.csd.popup,\n\
        window.popup:backdrop,\n\
        window.background.popup:backdrop,\n\
        window.popup > decoration,\n\
        window.popup > frame,\n\
        window.popup > frame > border,\n\
        window.popup scrolledwindow,\n\
        window.popup viewport,\n\
        menu,\n\
        menu:backdrop,\n\
        .menu,\n\
        .context-menu,\n\
        .csd.popup,\n\
        window.popup menu,\n\
        window.popup .menu,\n\
        combobox window.popup,\n\
        combobox window.popup menu,\n\
        combobox window.popup > frame,\n\
        combobox window.popup scrolledwindow,\n\
        combobox window.popup viewport,\n\
        popover,\n\
        popover:backdrop,\n\
        popover.background,\n\
        popover.background:backdrop,\n\
        popover.menu,\n\
        popover > contents,\n\
        popover.menu > contents,\n\
        popover > arrow,\n\
        dropdown > popover,\n\
        dropdown > popover > contents {{\n\
            background-color: {popup_bg};\n\
            background-image: none;\n\
            color: {popup_fg};\n\
            border: 1px solid {border};\n\
            border-radius: 10px;\n\
            box-shadow: 0 4px 14px rgba(0, 0, 0, 0.28);\n\
        }}\n\
        window.popup > decoration,\n\
        window.popup scrolledwindow,\n\
        window.popup viewport,\n\
        combobox window.popup scrolledwindow,\n\
        combobox window.popup viewport,\n\
        popover > arrow {{\n\
            border: none;\n\
            box-shadow: none;\n\
        }}\n\
        menubar,\n\
        menubar:backdrop {{\n\
            background-color: {popup_bg};\n\
            background-image: none;\n\
            color: {popup_fg};\n\
            border-bottom: 1px solid {popup_sep};\n\
        }}\n\
        menubar > menuitem,\n\
        menubar > menuitem:backdrop {{\n\
            background-color: transparent;\n\
            background-image: none;\n\
            color: {popup_fg};\n\
        }}\n\
        menubar > menuitem * {{\n\
            color: {popup_fg};\n\
            text-shadow: none;\n\
        }}\n\
        menubar > menuitem:hover,\n\
        menubar > menuitem:selected {{\n\
            background-color: {accent};\n\
            background-image: none;\n\
            color: {accent_fg};\n\
        }}\n\
        menubar > menuitem:hover *,\n\
        menubar > menuitem:selected * {{\n\
            color: {accent_fg};\n\
        }}\n\
        menu > arrow,\n\
        .menu > arrow {{\n\
            background-color: {popup_bg};\n\
            background-image: none;\n\
            color: {popup_fg};\n\
            border: none;\n\
            min-height: 16px;\n\
        }}\n\
        menu menuitem,\n\
        menu menuitem:backdrop,\n\
        .menu menuitem,\n\
        .context-menu menuitem,\n\
        combobox window.popup menuitem,\n\
        combobox window.popup treeview,\n\
        combobox window.popup treeview.view,\n\
        window.popup treeview,\n\
        window.popup treeview.view,\n\
        window.popup list,\n\
        window.popup list > row,\n\
        popover modelbutton,\n\
        popover modelbutton:backdrop,\n\
        popover menuitem,\n\
        popover button:not(.titlebutton),\n\
        popover checkbutton,\n\
        popover radiobutton,\n\
        popover list,\n\
        popover list > row,\n\
        popover listview,\n\
        popover listview > row,\n\
        dropdown > popover listview,\n\
        dropdown > popover listview > row {{\n\
            background-color: {popup_bg};\n\
            background-image: none;\n\
            color: {popup_fg};\n\
            border: none;\n\
            box-shadow: none;\n\
            text-shadow: none;\n\
        }}\n\
        menu menuitem *,\n\
        menu menuitem label,\n\
        menu menuitem cellview,\n\
        menu menuitem accelerator,\n\
        menu menuitem arrow,\n\
        menu menuitem check,\n\
        menu menuitem radio,\n\
        menu menuitem image,\n\
        .menu menuitem *,\n\
        .menu menuitem label,\n\
        .menu menuitem cellview,\n\
        .context-menu menuitem *,\n\
        combobox window.popup menuitem *,\n\
        combobox window.popup menuitem label,\n\
        combobox window.popup menuitem cellview,\n\
        combobox window.popup *,\n\
        window.popup cellview,\n\
        window.popup label,\n\
        popover *,\n\
        popover modelbutton *,\n\
        popover modelbutton label,\n\
        popover menuitem *,\n\
        popover menuitem label,\n\
        popover button:not(.titlebutton) *,\n\
        popover checkbutton *,\n\
        popover radiobutton *,\n\
        popover label,\n\
        popover list > row *,\n\
        popover list > row label,\n\
        popover listview > row *,\n\
        dropdown > popover listview > row * {{\n\
            color: {popup_fg};\n\
            text-shadow: none;\n\
            -gtk-icon-shadow: none;\n\
        }}\n\
        menu menuitem:hover,\n\
        menu menuitem:selected,\n\
        menu menuitem:active,\n\
        .menu menuitem:hover,\n\
        .menu menuitem:selected,\n\
        .context-menu menuitem:hover,\n\
        .context-menu menuitem:selected,\n\
        combobox window.popup menuitem:hover,\n\
        combobox window.popup menuitem:selected,\n\
        combobox window.popup treeview.view:hover,\n\
        combobox window.popup treeview.view:selected,\n\
        window.popup treeview:selected,\n\
        window.popup treeview.view:selected,\n\
        window.popup list > row:hover,\n\
        window.popup list > row:selected,\n\
        popover modelbutton:hover,\n\
        popover modelbutton:selected,\n\
        popover menuitem:hover,\n\
        popover button:not(.titlebutton):hover,\n\
        popover checkbutton:hover,\n\
        popover radiobutton:hover,\n\
        popover list > row:hover,\n\
        popover list > row:selected,\n\
        popover listview > row:hover,\n\
        popover listview > row:selected,\n\
        dropdown > popover listview > row:hover,\n\
        dropdown > popover listview > row:selected {{\n\
            background-color: {accent};\n\
            background-image: none;\n\
            color: {accent_fg};\n\
        }}\n\
        menu menuitem:hover *,\n\
        menu menuitem:hover label,\n\
        menu menuitem:hover cellview,\n\
        menu menuitem:hover accelerator,\n\
        menu menuitem:hover arrow,\n\
        menu menuitem:hover check,\n\
        menu menuitem:hover radio,\n\
        menu menuitem:hover image,\n\
        menu menuitem:selected *,\n\
        menu menuitem:selected label,\n\
        menu menuitem:selected cellview,\n\
        .menu menuitem:hover *,\n\
        .menu menuitem:hover label,\n\
        .menu menuitem:hover cellview,\n\
        .context-menu menuitem:hover *,\n\
        combobox window.popup menuitem:hover *,\n\
        combobox window.popup menuitem:hover label,\n\
        combobox window.popup menuitem:hover cellview,\n\
        combobox window.popup menuitem:selected *,\n\
        popover modelbutton:hover *,\n\
        popover modelbutton:hover label,\n\
        popover menuitem:hover *,\n\
        popover menuitem:hover label,\n\
        popover button:not(.titlebutton):hover *,\n\
        popover checkbutton:hover *,\n\
        popover radiobutton:hover *,\n\
        popover list > row:hover *,\n\
        popover list > row:hover label,\n\
        popover list > row:selected *,\n\
        popover list > row:selected label,\n\
        popover listview > row:hover *,\n\
        popover listview > row:selected *,\n\
        dropdown > popover listview > row:hover *,\n\
        dropdown > popover listview > row:selected * {{\n\
            color: {accent_fg};\n\
        }}\n\
        menu menuitem:disabled,\n\
        menu menuitem:disabled *,\n\
        menu menuitem:disabled label,\n\
        menu menuitem:disabled cellview,\n\
        .menu menuitem:disabled,\n\
        .menu menuitem:disabled *,\n\
        .menu menuitem:disabled label,\n\
        popover modelbutton:disabled,\n\
        popover modelbutton:disabled *,\n\
        popover modelbutton:disabled label,\n\
        popover button:not(.titlebutton):disabled,\n\
        popover button:not(.titlebutton):disabled * {{\n\
            color: {popup_disabled};\n\
        }}\n\
        menu separator,\n\
        .menu separator,\n\
        popover separator {{\n\
            background-color: {popup_sep};\n\
            min-height: 1px;\n\
            margin: 4px 6px;\n\
        }}"
    )
}
