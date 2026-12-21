//! GTK3/GTK4 notebook tab and inner widget surface stylesheet generators.

use crate::theme_model::BesTheme;

/// Generates unified GTK3/GTK4 notebook header and tab styling for the active theme.
/// Clears Adwaita's default inset blue tab shadow (`box-shadow: none`) and draws the
/// selected tab underline in `#014D4E` (Light) or `#00A896` (Dark).
pub fn generate_notebook_tabs_css(theme: &BesTheme, active_tab_bg: &str) -> String {
    let is_dark = theme.is_dark();
    let is_glass = theme.is_glass();
    let win_bg = if is_glass {
        "transparent"
    } else {
        theme.window_color.as_str()
    };
    let border = if is_glass {
        if is_dark {
            "rgba(255, 255, 255, 0.18)"
        } else {
            "rgba(255, 255, 255, 0.56)"
        }
    } else {
        theme.window_border.as_str()
    };
    let trough_bg = if is_glass {
        if is_dark {
            "rgba(24, 30, 38, 0.54)"
        } else {
            "rgba(224, 231, 243, 0.54)"
        }
    } else if is_dark {
        "#2C323A"
    } else {
        "#DCDFE6"
    };
    let muted = if is_dark {
        if is_glass { "#CBD5E1" } else { "#9CA3AF" }
    } else if is_glass {
        "#334155"
    } else {
        "#475569"
    };
    let hover_fg = if is_dark { "#FFFFFF" } else { "#0F172A" };
    let tab_underline = if is_dark { "#00A896" } else { "#014D4E" };

    format!(
        "\n        notebook, notebook.frame {{ background-color: {win_bg}; border: none; }}\n\
        notebook > header,\n\
        notebook > header:backdrop,\n\
        notebook > header.top,\n\
        notebook > header.top:backdrop {{\n\
            background-color: {trough_bg};\n\
            border: none;\n\
            border-bottom: 2px solid {border};\n\
            padding: 4px 6px 0 6px;\n\
        }}\n\
        notebook > header > tabs > tab,\n\
        notebook > header > tabs > tab:backdrop,\n\
        notebook > header.top > tabs > tab,\n\
        notebook > header.top > tabs > tab:backdrop {{\n\
            padding: 8px 18px;\n\
            font-size: 13px;\n\
            font-weight: bold;\n\
            color: {muted};\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: 1px solid transparent;\n\
            border-radius: 8px 8px 0 0;\n\
            margin-right: 4px;\n\
            box-shadow: none;\n\
            text-shadow: none;\n\
        }}\n\
        notebook > header > tabs > tab:hover,\n\
        notebook > header.top > tabs > tab:hover {{\n\
            color: {hover_fg};\n\
            box-shadow: none;\n\
        }}\n\
        notebook > header > tabs > tab:checked,\n\
        notebook > header > tabs > tab:checked:hover,\n\
        notebook > header > tabs > tab:checked:backdrop,\n\
        notebook > header.top > tabs > tab:checked,\n\
        notebook > header.top > tabs > tab:checked:hover,\n\
        notebook > header.top > tabs > tab:checked:backdrop {{\n\
            color: {tab_underline};\n\
            background-color: {active_tab_bg};\n\
            background-image: none;\n\
            border: 1px solid {border};\n\
            border-bottom: 3px solid {tab_underline};\n\
            box-shadow: none;\n\
        }}\n\
        notebook > header.bottom > tabs > tab,\n\
        notebook > header.bottom > tabs > tab:hover,\n\
        notebook > header.bottom > tabs > tab:backdrop,\n\
        notebook > header.left > tabs > tab,\n\
        notebook > header.left > tabs > tab:hover,\n\
        notebook > header.left > tabs > tab:backdrop,\n\
        notebook > header.right > tabs > tab,\n\
        notebook > header.right > tabs > tab:hover,\n\
        notebook > header.right > tabs > tab:backdrop {{\n\
            box-shadow: none;\n\
        }}\n\
        notebook > header.bottom > tabs > tab:checked,\n\
        notebook > header.bottom > tabs > tab:checked:backdrop {{\n\
            color: {tab_underline};\n\
            background-color: {active_tab_bg};\n\
            border-top: 3px solid {tab_underline};\n\
            box-shadow: none;\n\
        }}\n\
        notebook > header.left > tabs > tab:checked,\n\
        notebook > header.left > tabs > tab:checked:backdrop {{\n\
            color: {tab_underline};\n\
            background-color: {active_tab_bg};\n\
            border-right: 3px solid {tab_underline};\n\
            box-shadow: none;\n\
        }}\n\
        notebook > header.right > tabs > tab:checked,\n\
        notebook > header.right > tabs > tab:checked:backdrop {{\n\
            color: {tab_underline};\n\
            background-color: {active_tab_bg};\n\
            border-left: 3px solid {tab_underline};\n\
            box-shadow: none;\n\
        }}\n\
        notebook > stack {{ background-color: {win_bg}; border: none; padding: 8px 0; }}"
    )
}

/// Generates inner view, entry, card, progressbar, and non-titlebar button CSS rules
/// for Glass, Dark, and Light BesOS themes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn generate_surface_css(
    is_glass: bool,
    is_dark: bool,
    border: &str,
    menu_bg: &str,
    menu_fg: &str,
    task_bg: &str,
    task_fg: &str,
    active_tab_bg: &str,
) -> String {
    if is_glass {
        let (view_bg, card_bg, card_img, card_border, card_shadow, btn_bg, btn_shadow, fg) =
            if is_dark {
                (
                    "rgba(24, 30, 38, 0.80)",
                    "rgba(44, 52, 64, 0.62)",
                    "linear-gradient(180deg, rgba(255, 255, 255, 0.08) 0%, rgba(24, 30, 38, 0.12) 100%)",
                    "rgba(255, 255, 255, 0.18)",
                    "inset 0 1px 0 rgba(255, 255, 255, 0.16)",
                    "rgba(58, 67, 80, 0.68)",
                    "inset 0 1px 0 rgba(255, 255, 255, 0.16)",
                    "#F8FAFC",
                )
            } else {
                (
                    "rgba(250, 252, 255, 0.82)",
                    "rgba(246, 249, 254, 0.64)",
                    "linear-gradient(180deg, rgba(255, 255, 255, 0.36) 0%, rgba(226, 232, 242, 0.12) 100%)",
                    "rgba(255, 255, 255, 0.66)",
                    "inset 0 1px 0 rgba(255, 255, 255, 0.74)",
                    "rgba(252, 253, 255, 0.64)",
                    "inset 0 1px 0 rgba(255, 255, 255, 0.80)",
                    "#0F172A",
                )
            };
        return format!(
            "\n        .view,\n\
            iconview,\n\
            treeview.view,\n\
            textview,\n\
            textview text,\n\
            list,\n\
            listbox,\n\
            list > row,\n\
            flowboxchild {{\n\
                background-color: {view_bg};\n\
                background-image: none;\n\
                color: {fg};\n\
                border-color: {border};\n\
            }}\n\
            entry,\n\
            spinbutton,\n\
            combobox button,\n\
            combobox entry {{\n\
                background-color: {card_bg};\n\
                background-image: {card_img};\n\
                color: {fg};\n\
                border-color: {card_border};\n\
                border-radius: 8px;\n\
                box-shadow: {card_shadow};\n\
            }}\n\
            .card,\n\
            frame > border {{\n\
                background-color: {card_bg};\n\
                background-image: {card_img};\n\
                color: {fg};\n\
                border-color: {card_border};\n\
                border-radius: 10px;\n\
                box-shadow: {card_shadow};\n\
            }}\n\
            progressbar trough,\n\
            progressbar progress {{\n\
                border-radius: 6px;\n\
            }}\n\
            button:not(.titlebutton) {{\n\
                background-color: {btn_bg};\n\
                background-image: none;\n\
                color: {fg};\n\
                border-color: {border};\n\
                border-radius: 8px;\n\
                text-shadow: none;\n\
                box-shadow: {btn_shadow};\n\
            }}\n"
        );
    }

    let (surface_bg, surface_fg, btn_bg, btn_fg) = if is_dark {
        (menu_bg, menu_fg, task_bg, task_fg)
    } else {
        (active_tab_bg, "#1A202C", "#DCDFE6", "#1A202C")
    };
    format!(
        "\n        .view,\n\
        iconview,\n\
        treeview.view,\n\
        textview,\n\
        textview text,\n\
        list,\n\
        listbox,\n\
        list > row,\n\
        flowboxchild,\n\
        entry,\n\
        spinbutton,\n\
        combobox button,\n\
        combobox entry,\n\
        .card,\n\
        frame > border {{\n\
            background-color: {surface_bg};\n\
            background-image: none;\n\
            color: {surface_fg};\n\
            border-color: {border};\n\
        }}\n\
        .card,\n\
        frame > border {{\n\
            border-radius: 10px;\n\
        }}\n\
        entry,\n\
        spinbutton,\n\
        combobox button,\n\
        combobox entry {{\n\
            border-radius: 8px;\n\
        }}\n\
        progressbar trough,\n\
        progressbar progress {{\n\
            border-radius: 6px;\n\
        }}\n\
        button:not(.titlebutton) {{\n\
            background-color: {btn_bg};\n\
            background-image: none;\n\
            color: {btn_fg};\n\
            border-color: {border};\n\
            border-radius: 8px;\n\
            text-shadow: none;\n\
            box-shadow: none;\n\
        }}\n"
    )
}
