//! Appearance-specific GTK3 CSS provider rules (theme toggles, file rows, preview matte, footer buttons).

use std::ffi::c_void;

use dragon_ui::gtk_sys::{cstr, gtk_css_provider_load_from_data};

pub(super) unsafe fn apply_appearance_css(css_provider: *mut c_void, is_dark: bool, is_glass: bool) {
    let (
        accent,
        accent_fg,
        row_hover,
        row_sel_bg,
        row_sel_border,
        frame_bg,
        frame_border,
        muted,
        badge_bg,
    ) = if is_dark {
        (
            "#00A896",
            "#000000",
            "rgba(255, 255, 255, 0.09)",
            "rgba(0, 168, 150, 0.24)",
            "#00A896",
            if is_glass { "rgba(22, 27, 35, 0.66)" } else { "#232830" },
            if is_glass { "rgba(255, 255, 255, 0.20)" } else { "#525A65" },
            "#CBD5E1",
            "rgba(0, 168, 150, 0.22)",
        )
    } else {
        (
            "#014D4E",
            "#FFFFFF",
            "rgba(1, 77, 78, 0.08)",
            "rgba(1, 77, 78, 0.14)",
            "#014D4E",
            if is_glass { "rgba(32, 39, 49, 0.72)" } else { "#2C333D" },
            if is_glass { "rgba(255, 255, 255, 0.62)" } else { "#8A93A8" },
            if is_glass { "#334155" } else { "#475569" },
            "rgba(1, 77, 78, 0.14)",
        )
    };

    let css = format!(
        ".appearance-theme-active {{\n\
            font-weight: 800;\n\
            color: {accent};\n\
        }}\n\
        .appearance-theme-inactive {{\n\
            font-weight: 500;\n\
            color: {muted};\n\
        }}\n\
        button.nav-pill-btn {{\n\
            padding: 4px 9px;\n\
            font-size: 11px;\n\
            font-weight: 600;\n\
            border-radius: 8px;\n\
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
        .appearance-preview-frame {{\n\
            background-color: {frame_bg};\n\
            border: 1px solid {frame_border};\n\
            border-radius: 10px;\n\
            padding: 10px;\n\
        }}\n\
        .appearance-badge {{\n\
            background-color: {badge_bg};\n\
            color: {accent};\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
            border-radius: 6px;\n\
            padding: 3px 8px;\n\
        }}\n\
        .appearance-badge-active {{\n\
            background-color: {accent};\n\
            color: {accent_fg};\n\
            font-size: 11px;\n\
            font-weight: 700;\n\
            border-radius: 6px;\n\
            padding: 3px 8px;\n\
        }}\n\
        .appearance-path {{\n\
            font-size: 11px;\n\
            color: {muted};\n\
        }}\n\
        button.appearance-cancel-btn {{\n\
            padding: 7px 16px;\n\
            border-radius: 8px;\n\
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
            border-radius: 8px;\n\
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
            border-radius: 8px;\n\
            font-weight: 700;\n\
        }}\n\
        button.appearance-save-btn:disabled {{\n\
            opacity: 0.45;\n\
        }}\n"
    );

    gtk_css_provider_load_from_data(css_provider, cstr(&css).as_ptr(), -1, std::ptr::null_mut());
}
