//! Theme-matched GTK3 CSS generation for `bes-taskbar`.

use dragon_ui::gtk_sys::{apply_css_for_screen, apply_rollout_menu_theme};
use dragon_ui::system_status::generate_besos_gtk_css;
use dragon_ui::theme_model::{BesTheme, ComponentType};

/// Generates and applies the theme-matched CSS once at startup (size classes are toggled
/// cleanly on `preview_widget` without re-parsing CSS on every button click).
pub(super) unsafe fn apply_taskbar_theme(theme: &BesTheme) {
    let is_dark = theme.is_dark();
    let is_glass = theme.is_glass();
    let task_rgb = theme.get_component_color(ComponentType::Taskbar);
    let (win_bg, card_bg, task_bg, border, footer_bg, hover_bg) = if is_glass {
        if is_dark {
            (
                "rgba(26, 31, 38, 0.86)",
                "rgba(34, 40, 50, 0.82)",
                "rgba(34, 40, 50, 0.88)",
                "rgba(255, 255, 255, 0.14)",
                "rgba(26, 31, 38, 0.88)",
                "rgba(58, 68, 84, 0.86)",
            )
        } else {
            (
                "rgba(244, 246, 249, 0.88)",
                "rgba(255, 255, 255, 0.84)",
                "rgba(231, 236, 242, 0.88)",
                "rgba(148, 163, 184, 0.34)",
                "rgba(244, 246, 249, 0.88)",
                "rgba(255, 255, 255, 0.92)",
            )
        }
    } else {
        (
            theme.window_color.as_str(),
            theme.menu_color.as_str(),
            theme.taskbar_color.as_str(),
            theme.window_border.as_str(),
            if is_dark { "#1A1F26" } else { "#F4F6F9" },
            if is_dark { "#353E4D" } else { "#DCE3EC" },
        )
    };
    let win_fg = if is_glass {
        if is_dark { "#F8FAFC" } else { "#0F172A" }
    } else {
        theme
            .get_component_color(ComponentType::Window)
            .contrasting_text_hex()
    };
    let card_fg = if is_glass {
        win_fg
    } else {
        theme
            .get_component_color(ComponentType::Menu)
            .contrasting_text_hex()
    };
    let task_fg = if is_glass {
        win_fg
    } else {
        task_rgb.contrasting_text_hex()
    };
    let accent = &theme.taskbar_accent;
    let accent_fg = theme
        .get_component_color(ComponentType::Accent)
        .contrasting_text_hex();
    let muted_fg = if is_dark { "#CBD5E1" } else { "#334155" };

    let base_css = generate_besos_gtk_css(theme);
    let css = format!(
        r#"
        {base_css}
        .header-bar {{
            background-color: transparent;
            background-image: none;
            color: {win_fg};
            border: none;
            padding: 6px 16px 2px 16px;
        }}
        .header-sub {{
            font-size: 12px;
            color: {muted_fg};
        }}
        .section-card {{
            background-color: transparent;
            color: {win_fg};
            border: none;
            border-bottom: 1px solid {border};
            border-radius: 0px;
            padding: 4px 4px 7px 4px;
            margin-bottom: 1px;
        }}
        .mode-choice-btn, .pos-choice-btn {{
            background-color: {card_bg};
            background-image: none;
            color: {card_fg};
            border: 1px solid {border};
            border-radius: 999px;
            padding: 5px 14px;
            font-weight: 600;
            font-size: 12px;
            box-shadow: none;
        }}
        .mode-choice-btn:hover, .pos-choice-btn:hover {{
            background-color: {hover_bg};
            border-color: {accent};
        }}
        .mode-choice-btn:checked, .pos-choice-btn:checked {{
            background-color: {accent};
            background-image: none;
            border-color: {accent};
            color: {accent_fg};
        }}
        .mode-choice-btn:checked label, .pos-choice-btn:checked label {{
            color: {accent_fg};
        }}
        .mode-choice-btn:checked radio:checked,
        .mode-choice-btn:checked radio:checked:hover,
        .mode-choice-btn:checked radio:checked:backdrop,
        .pos-choice-btn:checked radio:checked,
        .pos-choice-btn:checked radio:checked:hover,
        .pos-choice-btn:checked radio:checked:backdrop {{
            background-color: #FFFFFF;
            background-image: none;
            border-color: #FFFFFF;
            color: {accent};
        }}
        .preview-monitor-card {{
            background-color: #1A202C;
            border: 2px solid {border};
            border-radius: 10px;
            padding: 6px;
        }}
        .preview-screen-surface {{
            background-color: {win_bg};
            border-radius: 8px;
            border: 1px solid {border};
            min-height: 82px;
        }}
        .preview-floating-horizontal {{
            background-color: {task_bg};
            color: {task_fg};
            border: 1px solid {accent};
            border-radius: 12px;
            padding: 2px 12px;
            margin: 5px 10px;
        }}
        .preview-floating-vertical {{
            background-color: {task_bg};
            color: {task_fg};
            border: 1px solid {accent};
            border-radius: 12px;
            padding: 8px 4px;
            margin: 10px 5px;
        }}
        .preview-taskbar-horizontal {{
            background-color: {task_bg};
            color: {task_fg};
            border: 1px solid {accent};
            padding: 2px 10px;
        }}
        .preview-taskbar-vertical {{
            background-color: {task_bg};
            color: {task_fg};
            border: 1px solid {accent};
            padding: 8px 4px;
        }}
        .preview-dock-horizontal {{
            background-color: rgba({tr}, {tg}, {tb}, 0.94);
            color: {task_fg};
            border: 1px solid {accent};
            border-radius: 14px;
            padding: 2px 18px;
            margin: 5px 72px;
        }}
        .preview-dock-vertical {{
            background-color: rgba({tr}, {tg}, {tb}, 0.94);
            color: {task_fg};
            border: 1px solid {accent};
            border-radius: 14px;
            padding: 12px 4px;
            margin: 18px 5px;
        }}
        .preview-floating-horizontal.preview-size-small,
        .preview-taskbar-horizontal.preview-size-small,
        .preview-dock-horizontal.preview-size-small {{ min-height: 22px; }}
        .preview-floating-horizontal.preview-size-medium,
        .preview-taskbar-horizontal.preview-size-medium,
        .preview-dock-horizontal.preview-size-medium {{ min-height: 30px; }}
        .preview-floating-horizontal.preview-size-large,
        .preview-taskbar-horizontal.preview-size-large,
        .preview-dock-horizontal.preview-size-large {{ min-height: 38px; }}
        .preview-floating-vertical.preview-size-small,
        .preview-taskbar-vertical.preview-size-small,
        .preview-dock-vertical.preview-size-small {{ min-width: 24px; }}
        .preview-floating-vertical.preview-size-medium,
        .preview-taskbar-vertical.preview-size-medium,
        .preview-dock-vertical.preview-size-medium {{ min-width: 34px; }}
        .preview-floating-vertical.preview-size-large,
        .preview-taskbar-vertical.preview-size-large,
        .preview-dock-vertical.preview-size-large {{ min-width: 44px; }}
        .preview-status-pill {{
            background-color: rgba({tr}, {tg}, {tb}, 0.56);
            color: {task_fg};
            border: 1px solid {border};
            border-radius: 999px;
            padding: 3px 12px;
            margin: 6px;
        }}
        .bes-footer-bar {{
            background-color: {footer_bg};
            border-top: 1px solid {border};
            border-bottom-left-radius: 11px;
            border-bottom-right-radius: 11px;
            padding: 8px 16px;
        }}
        button.wm-anchor-btn {{
            border-radius: 999px;
            padding: 4px 12px;
            font-size: 12px;
            min-height: 24px;
        }}
        window.maximized .bes-footer-bar,
        window.maximized:backdrop .bes-footer-bar,
        window.tiled .bes-footer-bar,
        window.fullscreen .bes-footer-bar,
        window.solid-csd .bes-footer-bar {{
            border-radius: 0px;
            border-bottom-left-radius: 0px;
            border-bottom-right-radius: 0px;
        }}
        button.primary-action-btn,
        button.primary-action-btn:backdrop {{
            background-color: {accent};
            background-image: none;
            color: {accent_fg};
            font-weight: bold;
            font-size: 13px;
            border-radius: 999px;
            padding: 8px 20px;
            border: 1px solid {accent};
            box-shadow: none;
        }}
        button.primary-action-btn label,
        button.primary-action-btn:backdrop label {{
            color: {accent_fg};
        }}
        button.primary-action-btn:hover {{
            opacity: 0.92;
        }}
        button.apply-action-btn,
        button.apply-action-btn:backdrop {{
            background-color: {card_bg};
            background-image: none;
            color: {accent};
            font-weight: bold;
            font-size: 13px;
            border-radius: 999px;
            padding: 8px 18px;
            border: 2px solid {accent};
            box-shadow: none;
        }}
        button.apply-action-btn label,
        button.apply-action-btn:backdrop label {{
            color: {accent};
        }}
        button.apply-action-btn:hover {{
            background-color: {hover_bg};
        }}
        .secondary-action-btn {{
            background-color: {card_bg};
            background-image: none;
            color: {card_fg};
            font-weight: 600;
            font-size: 13px;
            border-radius: 999px;
            padding: 8px 16px;
            border: 1px solid {border};
            box-shadow: none;
        }}
        .secondary-action-btn:hover {{
            background-color: {hover_bg};
        }}
    "#,
        tr = task_rgb.r,
        tg = task_rgb.g,
        tb = task_rgb.b,
    );

    apply_css_for_screen(&css);
    apply_rollout_menu_theme(theme);
}
