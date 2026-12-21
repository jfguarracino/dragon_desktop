//! GTK3 stylesheet generator for `bes-editor`, synced to the active BesOS Light/Dark/Glass theme.

use dragon_ui::color::ColorRgb;
use dragon_ui::theme_model::BesTheme;

/// Builds BesOS GTK3 CSS for the plain text editor, aligned with the active Light/Dark theme.
pub fn build_editor_css(theme: &BesTheme, font_size_pt: u32) -> String {
    let is_dark = theme.is_dark();
    let is_glass = theme.is_glass();
    let (toolbar_bg, status_bg, editor_bg, gutter_bg, border, pill_hover, tab_active_bg, tab_inactive_bg) =
        if is_glass {
            if is_dark {
                (
                    "rgba(32, 39, 49, 0.66)",
                    "rgba(24, 30, 38, 0.72)",
                    "rgba(24, 29, 37, 0.84)",
                    "rgba(30, 36, 46, 0.74)",
                    "rgba(255, 255, 255, 0.18)",
                    "rgba(66, 76, 92, 0.80)",
                    "rgba(30, 36, 46, 0.84)",
                    "rgba(38, 45, 56, 0.56)",
                )
            } else {
                (
                    "rgba(232, 238, 248, 0.64)",
                    "rgba(222, 230, 242, 0.72)",
                    "rgba(252, 253, 255, 0.86)",
                    "rgba(238, 243, 250, 0.74)",
                    "rgba(100, 116, 139, 0.34)",
                    "rgba(255, 255, 255, 0.82)",
                    "rgba(252, 253, 255, 0.88)",
                    "rgba(222, 230, 242, 0.58)",
                )
            }
        } else if is_dark {
            (
                "#282D34", "#23282F", "#1E2329", "#252A31", "#49525E",
                "#3C4450", "#1E2329", "#2D333C",
            )
        } else {
            (
                "#E8EAEF", "#DFE2EA", "#FFFFFF", "#F1F3F7", "#9CA3B5",
                "#CFD4DF", "#FFFFFF", "#DCE0E8",
            )
        };
    let editor_fg = if is_dark { "#F1F5F9" } else { "#0F172A" };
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
    let pt = font_size_pt.clamp(8, 32);

    format!(
        "
        .editor-toolbar {{
            background-color: {toolbar_bg};
            border-bottom: 1px solid {border};
            padding: 6px 10px;
        }}
        .editor-find-bar,
        .editor-goto-bar {{
            background-color: {toolbar_bg};
            border-bottom: 1px solid {border};
            padding: 6px 10px;
        }}
        .editor-btn {{
            background-color: transparent;
            background-image: none;
            color: {text_primary};
            border: 1px solid transparent;
            border-radius: 8px;
            padding: 4px 10px;
            font-size: 12px;
            font-weight: 600;
            min-height: 24px;
            box-shadow: none;
        }}
        .editor-btn:hover {{
            background-color: {pill_hover};
            border-color: {border};
        }}
        .editor-btn:checked,
        .editor-btn-active {{
            background-color: {accent};
            background-image: none;
            color: {accent_fg};
            border: 1px solid {accent};
            border-radius: 8px;
            padding: 4px 10px;
            font-size: 12px;
            font-weight: 700;
            min-height: 24px;
            box-shadow: none;
        }}
        .editor-btn-primary {{
            background-color: {accent};
            background-image: none;
            color: {accent_fg};
            border: 1px solid {accent};
            border-radius: 8px;
            padding: 4px 12px;
            font-size: 12px;
            font-weight: 700;
            min-height: 24px;
            box-shadow: none;
        }}
        .editor-btn-danger {{
            background-color: #DC2626;
            background-image: none;
            color: #FFFFFF;
            border: 1px solid #DC2626;
            border-radius: 8px;
            padding: 6px 14px;
            font-size: 12px;
            font-weight: 700;
            box-shadow: none;
        }}
        .editor-tab-close {{
            background-color: transparent;
            background-image: none;
            border: none;
            border-radius: 6px;
            padding: 0px 4px;
            min-width: 18px;
            min-height: 18px;
            font-size: 11px;
            font-weight: 700;
            color: {text_muted};
            box-shadow: none;
        }}
        .editor-tab-close:hover {{
            background-color: {pill_hover};
            color: {text_primary};
        }}
        notebook header {{
            background-color: {toolbar_bg};
            border-bottom: 1px solid {border};
        }}
        notebook tab {{
            background-color: {tab_inactive_bg};
            color: {text_muted};
            border: 1px solid {border};
            border-bottom: none;
            border-top-left-radius: 8px;
            border-top-right-radius: 8px;
            padding: 4px 8px;
            margin: 3px 2px 0px 2px;
        }}
        notebook tab:checked {{
            background-color: {tab_active_bg};
            color: {text_primary};
            font-weight: 700;
        }}
        .editor-view,
        .editor-view text {{
            background-color: {editor_bg};
            color: {editor_fg};
            font-family: \"Bes Mono\", \"DejaVu Sans Mono\", \"Liberation Mono\", monospace;
            font-size: {pt}pt;
        }}
        textview.editor-view border,
        textview.editor-view border.left,
        textview.editor-view .left {{
            background-color: {gutter_bg};
            color: {text_muted};
        }}
        textview.editor-view .current-line-number {{
            color: {text_primary};
            font-weight: 700;
        }}
        .editor-statusbar {{
            background-color: {status_bg};
            border-top: 1px solid {border};
            border-bottom-left-radius: 11px;
            border-bottom-right-radius: 11px;
            padding: 5px 12px;
        }}
        window.maximized .editor-statusbar,
        window.maximized:backdrop .editor-statusbar,
        window.tiled .editor-statusbar,
        window.fullscreen .editor-statusbar,
        window.solid-csd .editor-statusbar {{
            border-radius: 0px;
            border-bottom-left-radius: 0px;
            border-bottom-right-radius: 0px;
        }}
        .status-text {{
            font-size: 11.5px;
            color: {text_muted};
            font-weight: 600;
        }}
        .status-notice {{
            font-size: 11.5px;
            color: {accent};
            font-weight: 700;
        }}
        .status-pill {{
            background-color: transparent;
            color: {text_primary};
            border: 1px solid transparent;
            border-radius: 6px;
            padding: 1px 7px;
            font-size: 11px;
            font-weight: 600;
            min-height: 18px;
            box-shadow: none;
            background-image: none;
        }}
        .status-pill:hover {{
            background-color: {pill_hover};
            border-color: {border};
        }}
        .modal-heading {{
            font-size: 14px;
            font-weight: 700;
            color: {text_primary};
        }}
        .modal-caption {{
            font-size: 12px;
            color: {text_muted};
        }}
        "
    )
}
