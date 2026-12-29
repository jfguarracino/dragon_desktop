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
                    "rgba(34, 40, 50, 0.82)",
                    "rgba(26, 31, 38, 0.86)",
                    "rgba(20, 24, 30, 0.90)",
                    "rgba(26, 31, 38, 0.84)",
                    "rgba(255, 255, 255, 0.14)",
                    "rgba(58, 68, 84, 0.86)",
                    "rgba(26, 31, 38, 0.88)",
                    "rgba(34, 40, 50, 0.72)",
                )
            } else {
                (
                    "rgba(231, 236, 242, 0.82)",
                    "rgba(244, 246, 249, 0.86)",
                    "rgba(255, 255, 255, 0.92)",
                    "rgba(244, 246, 249, 0.84)",
                    "rgba(148, 163, 184, 0.34)",
                    "rgba(255, 255, 255, 0.90)",
                    "rgba(255, 255, 255, 0.92)",
                    "rgba(231, 236, 242, 0.74)",
                )
            }
        } else if is_dark {
            (
                "#222832", "#1A1F26", "#14181E", "#1A1F26", "#343D4B",
                "#2B3340", "#14181E", "#222832",
            )
        } else {
            (
                "#E7ECF2", "#F4F6F9", "#FFFFFF", "#F4F6F9", "#D4DCE6",
                "#DCE3EC", "#FFFFFF", "#E7ECF2",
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
            background-color: transparent;
            border-bottom: 1px solid {border};
            padding: 4px 10px 6px 10px;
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
            border-radius: 999px;
            padding: 4px 12px;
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
            border-radius: 999px;
            padding: 4px 12px;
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
            border-radius: 999px;
            padding: 4px 14px;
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
            border-radius: 999px;
            padding: 6px 16px;
            font-size: 12px;
            font-weight: 700;
            box-shadow: none;
        }}
        .editor-tab-close {{
            background-color: transparent;
            background-image: none;
            border: none;
            border-radius: 999px;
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
            border-radius: 999px;
            padding: 1px 9px;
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
