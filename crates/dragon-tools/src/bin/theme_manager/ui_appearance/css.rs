//! Appearance-specific GTK3 CSS provider rules (toggle switch rows, file rows,
//! preview matte, and Cancel / Apply / Save footer buttons).

use std::ffi::c_void;

use dragon_ui::color::ColorRgb;
use dragon_ui::gtk_sys::{cstr, gtk_css_provider_load_from_data};
use dragon_ui::system_status::rollout_accent_fg_hex;
use dragon_ui::theme_model::AccentColor;

/// Builds the Appearance window stylesheet for the active Light/Dark, Solid/Glass, and Accent mode.
pub(crate) fn build_appearance_css(
    is_dark: bool,
    is_glass: bool,
    accent_color: AccentColor,
) -> String {
    let accent = accent_color.hex_for_theme(is_dark);
    let accent_fg = rollout_accent_fg_hex(accent, is_dark);
    let acc_rgb = ColorRgb::from_hex(accent).unwrap_or(ColorRgb { r: 1, g: 77, b: 78 });
    let row_sel_bg = format!(
        "rgba({}, {}, {}, {})",
        acc_rgb.r,
        acc_rgb.g,
        acc_rgb.b,
        if is_dark { "0.22" } else { "0.13" }
    );
    let badge_bg = format!(
        "rgba({}, {}, {}, {})",
        acc_rgb.r,
        acc_rgb.g,
        acc_rgb.b,
        if is_dark { "0.18" } else { "0.12" }
    );
    let row_hover = if is_dark {
        "rgba(255, 255, 255, 0.08)".to_string()
    } else {
        format!("rgba({}, {}, {}, 0.07)", acc_rgb.r, acc_rgb.g, acc_rgb.b)
    };
    let (label_fg, frame_bg, frame_border, muted, preview_card_bg) = if is_dark {
        (
            "#F8FAFC",
            if is_glass { "rgba(20, 24, 30, 0.78)" } else { "#14181E" },
            if is_glass { "rgba(255, 255, 255, 0.16)" } else { "#343D4B" },
            "#94A3B8",
            if is_glass { "rgba(255, 255, 255, 0.05)" } else { "#222832" },
        )
    } else {
        (
            "#0F172A",
            if is_glass { "rgba(26, 31, 38, 0.80)" } else { "#1E2530" },
            if is_glass { "rgba(255, 255, 255, 0.68)" } else { "#D4DCE6" },
            "#475569",
            if is_glass { "rgba(15, 23, 42, 0.04)" } else { "#EEF2F7" },
        )
    };
    let row_sel_border = accent;

    format!(
        ".appearance-switch-label {{\n\
            font-size: 13px;\n\
            font-weight: 600;\n\
            color: {label_fg};\n\
        }}\n\
        button.appearance-color-btn {{\n\
            padding: 4px 12px;\n\
            font-size: 12px;\n\
            font-weight: 600;\n\
            border-radius: 999px;\n\
            color: {label_fg};\n\
            background-color: {badge_bg};\n\
            background-image: none;\n\
            border: 1px solid {frame_border};\n\
            box-shadow: none;\n\
        }}\n\
        button.appearance-color-btn:hover {{\n\
            background-color: {row_sel_bg};\n\
            border-color: {accent};\n\
        }}\n\
        .appearance-color-preview {{\n\
            background-color: {preview_card_bg};\n\
            border: 1px solid {frame_border};\n\
            border-radius: 10px;\n\
            padding: 10px 14px;\n\
        }}\n\
        button.appearance-color-option {{\n\
            padding: 8px 6px;\n\
            border-radius: 10px;\n\
            border: 1px solid {frame_border};\n\
            background-color: transparent;\n\
            background-image: none;\n\
            box-shadow: none;\n\
        }}\n\
        button.appearance-color-option:hover {{\n\
            background-color: {row_hover};\n\
            border-color: {accent};\n\
        }}\n\
        button.appearance-color-option-active {{\n\
            background-color: {row_sel_bg};\n\
            border: 2px solid {accent};\n\
        }}\n\
        button.nav-pill-btn {{\n\
            padding: 4px 12px;\n\
            font-size: 11px;\n\
            font-weight: 600;\n\
            border-radius: 999px;\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: 1px solid transparent;\n\
            box-shadow: none;\n\
        }}\n\
        button.nav-pill-btn:hover {{\n\
            background-color: {row_hover};\n\
            border-color: transparent;\n\
        }}\n\
        button.appearance-row {{\n\
            padding: 6px 9px;\n\
            border-radius: 8px;\n\
            border: 1px solid transparent;\n\
            background-color: transparent;\n\
            background-image: none;\n\
            box-shadow: none;\n\
        }}\n\
        button.appearance-row:hover {{\n\
            background-color: {row_hover};\n\
            border-color: transparent;\n\
        }}\n\
        button.appearance-row-selected {{\n\
            background-color: {row_sel_bg};\n\
            border: 1px solid {row_sel_border};\n\
        }}\n\
        .appearance-theme-card {{\n\
            padding: 10px 14px;\n\
        }}\n\
        .appearance-footer-wrap {{\n\
            padding: 8px 14px 10px 14px;\n\
        }}\n\
        .appearance-preview-frame {{\n\
            background-color: {frame_bg};\n\
            border: 1px solid {frame_border};\n\
            border-radius: 10px;\n\
            padding: 8px;\n\
        }}\n\
        .appearance-badge {{\n\
            background-color: {badge_bg};\n\
            color: {accent};\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
            border-radius: 999px;\n\
            padding: 3px 10px;\n\
        }}\n\
        .appearance-badge-active {{\n\
            background-color: {accent};\n\
            color: {accent_fg};\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
            border-radius: 999px;\n\
            padding: 3px 10px;\n\
        }}\n\
        .appearance-path {{\n\
            font-size: 11px;\n\
            color: {muted};\n\
        }}\n\
        button.appearance-cancel-btn {{\n\
            padding: 7px 16px;\n\
            border-radius: 999px;\n\
            font-weight: 600;\n\
            background-color: transparent;\n\
            background-image: none;\n\
            border: 1px solid {frame_border};\n\
            box-shadow: none;\n\
        }}\n\
        button.appearance-cancel-btn:hover {{\n\
            background-color: {row_hover};\n\
        }}\n\
        button.appearance-apply-btn {{\n\
            padding: 7px 16px;\n\
            border-radius: 999px;\n\
            font-weight: 700;\n\
            color: {accent};\n\
            background-color: {badge_bg};\n\
            background-image: none;\n\
            border: 1px solid {accent};\n\
            box-shadow: none;\n\
        }}\n\
        button.appearance-apply-btn:hover {{\n\
            background-color: {row_sel_bg};\n\
        }}\n\
        button.appearance-apply-btn:disabled {{\n\
            opacity: 0.45;\n\
        }}\n\
        button.appearance-save-btn {{\n\
            padding: 7px 18px;\n\
            border-radius: 999px;\n\
            font-weight: 700;\n\
        }}\n\
        button.appearance-save-btn:disabled {{\n\
            opacity: 0.45;\n\
        }}\n"
    )
}

pub(super) unsafe fn apply_appearance_css(
    css_provider: *mut c_void,
    is_dark: bool,
    is_glass: bool,
    accent_color: AccentColor,
) {
    let css = build_appearance_css(is_dark, is_glass, accent_color);
    gtk_css_provider_load_from_data(css_provider, cstr(&css).as_ptr(), -1, std::ptr::null_mut());
}
