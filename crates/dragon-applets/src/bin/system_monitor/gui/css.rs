//! BesOS Light/Dark/Glass GTK3 CSS stylesheet for `bes-system-monitor`.

use dragon_ui::color::ColorRgb;
use dragon_ui::theme_model::BesTheme;

/// Builds BesOS Light/Dark CSS stylesheet for `bes-system-monitor`.
pub fn build_monitor_css(theme: &BesTheme) -> String {
    let is_dark = theme.is_dark();
    let is_glass = theme.is_glass();
    let (bar_bg, status_bg, card_bg, row_bg, row_alt, row_hover, border, pill_bg, pill_hover) =
        if is_glass {
            if is_dark {
                (
                    "rgba(34, 40, 50, 0.82)",
                    "rgba(26, 31, 38, 0.86)",
                    "rgba(34, 40, 50, 0.82)",
                    "rgba(26, 31, 38, 0.84)",
                    "rgba(22, 27, 34, 0.80)",
                    "rgba(52, 62, 76, 0.86)",
                    "rgba(255, 255, 255, 0.14)",
                    "rgba(43, 51, 64, 0.82)",
                    "rgba(58, 68, 84, 0.88)",
                )
            } else {
                (
                    "rgba(231, 236, 242, 0.82)",
                    "rgba(244, 246, 249, 0.86)",
                    "rgba(255, 255, 255, 0.84)",
                    "rgba(255, 255, 255, 0.88)",
                    "rgba(244, 246, 249, 0.84)",
                    "rgba(231, 236, 242, 0.90)",
                    "rgba(148, 163, 184, 0.34)",
                    "rgba(231, 236, 242, 0.82)",
                    "rgba(255, 255, 255, 0.92)",
                )
            }
        } else if is_dark {
            (
                "#222832", "#1A1F26", "#222832", "#222832", "#1E242D",
                "#2B3340", "#343D4B", "#2B3340", "#353E4D",
            )
        } else {
            (
                "#E7ECF2", "#F4F6F9", "#FFFFFF", "#FFFFFF", "#F8FAFC",
                "#E7ECF2", "#D4DCE6", "#E7ECF2", "#DCE3EC",
            )
        };
    let text_primary = if is_dark { "#F8FAFC" } else { "#0F172A" };
    let text_muted = if is_dark {
        if is_glass { "#CBD5E1" } else { "#94A3B8" }
    } else if is_glass {
        "#334155"
    } else {
        "#475569"
    };
    let accent = &theme.taskbar_accent;
    let accent_fg = ColorRgb::from_hex(accent)
        .map(|c| c.contrasting_text_hex())
        .unwrap_or("#FFFFFF");
    let sel_bg = if is_dark { "#0E4A4B" } else { "#D7EFEF" };

    format!(
        "
        .mon-tabbar {{
            background-color: transparent;
            border-bottom: 1px solid {border};
            padding: 4px 12px 7px 12px;
        }}
        .mon-tab-btn {{
            background-color: transparent;
            background-image: none;
            color: {text_primary};
            border: 1px solid transparent;
            border-radius: 999px;
            padding: 5px 16px;
            font-size: 12.5px;
            font-weight: 600;
            box-shadow: none;
        }}
        .mon-tab-btn:hover {{
            background-color: {pill_hover};
            border-color: {border};
        }}
        .mon-tab-active {{
            background-color: {accent};
            background-image: none;
            color: {accent_fg};
            border: 1px solid {accent};
            border-radius: 999px;
            padding: 5px 16px;
            font-size: 12.5px;
            font-weight: 700;
            box-shadow: none;
        }}
        .mon-kpi-card {{
            background-color: {card_bg};
            border: 1px solid {border};
            border-radius: 10px;
            padding: 7px 11px;
        }}
        .mon-kpi-title {{
            color: {text_muted};
            font-size: 10.5px;
            font-weight: 700;
        }}
        .mon-kpi-value {{
            color: {text_primary};
            font-size: 16px;
            font-weight: 800;
        }}
        .mon-kpi-sub {{
            color: {text_muted};
            font-size: 10.5px;
        }}
        .mon-section-card {{
            background-color: {card_bg};
            border: 1px solid {border};
            border-radius: 10px;
            padding: 10px 12px;
        }}
        .mon-section-heading {{
            background-color: transparent;
            border: none;
            padding: 4px 2px;
        }}
        .mon-section-title {{
            color: {text_primary};
            font-size: 13.5px;
            font-weight: 700;
        }}
        .mon-toolbar {{
            background-color: transparent;
            border: none;
            padding: 2px 0px;
        }}
        .mon-btn {{
            background-color: transparent;
            background-image: none;
            color: {text_primary};
            border: 1px solid transparent;
            border-radius: 999px;
            padding: 4px 14px;
            font-size: 12px;
            font-weight: 600;
            box-shadow: none;
        }}
        .mon-btn:hover {{
            background-color: {pill_hover};
            border-color: {border};
        }}
        .mon-btn-active {{
            background-color: {accent};
            background-image: none;
            color: {accent_fg};
            border: 1px solid {accent};
            border-radius: 999px;
            padding: 4px 14px;
            font-size: 12px;
            font-weight: 700;
            box-shadow: none;
        }}
        .mon-btn-danger {{
            background-color: #DC2626;
            background-image: none;
            color: #FFFFFF;
            border: 1px solid #B91C1C;
            border-radius: 999px;
            padding: 4px 14px;
            font-size: 12px;
            font-weight: 700;
            box-shadow: none;
        }}
        .mon-btn-danger:hover {{
            background-color: #B91C1C;
        }}
        .mon-btn-warn {{
            background-color: #D97706;
            background-image: none;
            color: #FFFFFF;
            border: 1px solid #B45309;
            border-radius: 999px;
            padding: 4px 14px;
            font-size: 12px;
            font-weight: 700;
            box-shadow: none;
        }}
        .mon-proc-header {{
            background-color: {bar_bg};
            border: 1px solid {border};
            border-radius: 10px 10px 0 0;
            padding: 4px 8px;
        }}
        button.mon-col-hdr,
        .mon-col-hdr {{
            background-color: transparent;
            background-image: none;
            color: {text_muted};
            border: none;
            border-radius: 0px;
            padding: 2px 4px;
            font-size: 11.5px;
            font-weight: 700;
            box-shadow: none;
        }}
        .mon-col-hdr:hover {{
            color: {accent};
        }}
        .mon-col-hdr-active {{
            color: {accent};
        }}
        .mon-proc-list-frame {{
            background-color: {row_bg};
            border-left: 1px solid {border};
            border-right: 1px solid {border};
            border-bottom: 1px solid {border};
            border-radius: 0 0 10px 10px;
        }}
        button.mon-proc-row,
        .mon-proc-row {{
            background-color: {row_bg};
            background-image: none;
            color: {text_primary};
            border: none;
            border-bottom: 1px solid {bar_bg};
            border-radius: 0px;
            padding: 3px 8px;
            box-shadow: none;
            min-height: 24px;
        }}
        .mon-proc-row-alt {{
            background-color: {row_alt};
        }}
        .mon-proc-row:hover {{
            background-color: {row_hover};
        }}
        .mon-proc-row-selected {{
            background-color: {sel_bg};
            border-left: 3px solid {accent};
        }}
        .mon-mono {{
            font-family: 'DejaVu Sans Mono', monospace;
            font-size: 11.5px;
        }}
        .mon-proc-name {{
            font-size: 12px;
            font-weight: 600;
            color: {text_primary};
        }}
        .mon-muted {{
            color: {text_muted};
            font-size: 11.5px;
        }}
        .mon-badge {{
            background-color: {pill_bg};
            color: {text_primary};
            border-radius: 999px;
            padding: 2px 10px;
            font-size: 10.5px;
            font-weight: 700;
        }}
        .mon-badge-accent {{
            background-color: {accent};
            color: {accent_fg};
            border-radius: 999px;
            padding: 2px 10px;
            font-size: 10.5px;
            font-weight: 700;
        }}
        .mon-badge-warn {{
            background-color: #D97706;
            color: #FFFFFF;
            border-radius: 999px;
            padding: 2px 10px;
            font-size: 10.5px;
            font-weight: 700;
        }}
        .mon-badge-ok {{
            background-color: #059669;
            color: #FFFFFF;
            border-radius: 999px;
            padding: 2px 10px;
            font-size: 10.5px;
            font-weight: 700;
        }}
        .mon-action-bar {{
            background-color: transparent;
            border: none;
            border-top: 1px solid {border};
            padding: 8px 2px 2px 2px;
        }}
        .mon-statusbar {{
            background-color: {status_bg};
            border-top: 1px solid {border};
            padding: 5px 12px;
        }}
        .mon-status-text {{
            color: {text_muted};
            font-size: 11px;
        }}
        .mon-bar trough {{
            min-height: 7px;
            border-radius: 6px;
            background-color: {pill_bg};
        }}
        .mon-bar progress {{
            min-height: 7px;
            border-radius: 6px;
            background-color: {accent};
        }}
        .mon-bar-warn progress {{
            background-color: #D97706;
        }}
        .mon-bar-crit progress {{
            background-color: #DC2626;
        }}
        "
    )
}
