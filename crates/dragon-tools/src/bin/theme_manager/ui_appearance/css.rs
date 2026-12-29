//! Appearance-specific GTK3 CSS provider rules (segmented pill toggles, file rows,
//! preview matte, and Cancel / Apply / Save footer buttons).

use std::ffi::c_void;

use dragon_ui::gtk_sys::{cstr, gtk_css_provider_load_from_data};

/// Builds the Appearance window stylesheet for the active Light/Dark & Solid/Glass mode.
pub(crate) fn build_appearance_css(is_dark: bool, is_glass: bool) -> String {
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
        seg_track_bg,
        seg_track_border,
        seg_fg,
    ) = if is_dark {
        (
            "#00A896",
            "#000000",
            "rgba(255, 255, 255, 0.08)",
            "rgba(0, 168, 150, 0.22)",
            "#00A896",
            if is_glass { "rgba(20, 24, 30, 0.78)" } else { "#14181E" },
            if is_glass { "rgba(255, 255, 255, 0.16)" } else { "#343D4B" },
            "#94A3B8",
            "rgba(0, 168, 150, 0.18)",
            if is_glass { "rgba(26, 31, 38, 0.72)" } else { "#1A1F26" },
            if is_glass { "rgba(255, 255, 255, 0.14)" } else { "#343D4B" },
            "#CBD5E1",
        )
    } else {
        (
            "#014D4E",
            "#FFFFFF",
            "rgba(1, 77, 78, 0.07)",
            "rgba(1, 77, 78, 0.13)",
            "#014D4E",
            if is_glass { "rgba(26, 31, 38, 0.80)" } else { "#1E2530" },
            if is_glass { "rgba(255, 255, 255, 0.68)" } else { "#D4DCE6" },
            "#475569",
            "rgba(1, 77, 78, 0.12)",
            if is_glass { "rgba(231, 236, 242, 0.80)" } else { "#E7ECF2" },
            if is_glass { "rgba(255, 255, 255, 0.72)" } else { "#D4DCE6" },
            "#334155",
        )
    };

    format!(
        ".dragon-seg-track {{\n\
            background-color: {seg_track_bg};\n\
            border: 1px solid {seg_track_border};\n\
            border-radius: 999px;\n\
            padding: 3px;\n\
        }}\n\
        button.dragon-seg-btn {{\n\
            padding: 5px 14px;\n\
            min-width: 82px;\n\
            font-size: 12px;\n\
            font-weight: 600;\n\
            border-radius: 999px;\n\
            background-color: transparent;\n\
            background-image: none;\n\
            color: {seg_fg};\n\
            border: none;\n\
            box-shadow: none;\n\
            text-shadow: none;\n\
        }}\n\
        button.dragon-seg-btn:hover {{\n\
            background-color: {row_hover};\n\
        }}\n\
        button.dragon-seg-btn.dragon-seg-btn-active,\n\
        button.dragon-seg-btn.dragon-seg-btn-active:hover {{\n\
            background-color: {accent};\n\
            background-image: none;\n\
            color: {accent_fg};\n\
            font-weight: 600;\n\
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

pub(super) unsafe fn apply_appearance_css(css_provider: *mut c_void, is_dark: bool, is_glass: bool) {
    let css = build_appearance_css(is_dark, is_glass);
    gtk_css_provider_load_from_data(css_provider, cstr(&css).as_ptr(), -1, std::ptr::null_mut());
}
