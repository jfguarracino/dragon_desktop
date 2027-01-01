//! Theme-adaptive GTK3 CSS (with invariant red Shut Down styling) and Cairo glyphs for `bes-power`.

use std::f64::consts::PI;
use std::ffi::c_void;

use dragon_ui::color::ColorRgb;
use dragon_ui::gtk_sys::*;
use dragon_ui::power_ui::{add_rounded_rect_path, draw_power_glyph_cairo};
use dragon_ui::system_status::generate_besos_gtk_css;
use dragon_ui::theme_model::{BesTheme, ComponentType};

pub fn hex_to_rgb_f64(hex: &str) -> (f64, f64, f64) {
    ColorRgb::from_hex(hex)
        .map(|c| (c.r as f64 / 255.0, c.g as f64 / 255.0, c.b as f64 / 255.0))
        .unwrap_or((0.95, 0.96, 0.98))
}

/// Builds deterministic GTK3 CSS for BesOS Power Options window.
/// Enforces a solid red `#DC2626` Shut Down button with `#FFFFFF` label independently of theme.
pub fn build_power_css(theme: &BesTheme) -> String {
    let base_css = generate_besos_gtk_css(theme);
    let is_dark = theme.is_dark();
    let is_glass = theme.is_glass();
    let (win_bg, card_bg, row_bg, border) = if is_glass {
        if is_dark {
            (
                "transparent",
                "rgba(36, 43, 54, 0.72)",
                "rgba(52, 60, 74, 0.68)",
                "rgba(255, 255, 255, 0.22)",
            )
        } else {
            (
                "transparent",
                "rgba(244, 248, 254, 0.72)",
                "rgba(252, 253, 255, 0.66)",
                "rgba(255, 255, 255, 0.66)",
            )
        }
    } else {
        (
            theme.window_color.as_str(),
            if is_dark { theme.taskbar_color.as_str() } else { theme.menu_color.as_str() },
            if is_dark { theme.menu_color.as_str() } else { theme.taskbar_color.as_str() },
            theme.window_border.as_str(),
        )
    };
    let fg = if is_dark {
        if is_glass {
            "#F8FAFC"
        } else {
            theme
                .get_component_color(ComponentType::Window)
                .contrasting_text_hex()
        }
    } else {
        "#0F172A"
    };
    let accent = &theme.taskbar_accent;
    let muted = if is_dark { "#94A3B8" } else { "#475569" };
    let hover_bg = if is_dark {
        if is_glass { "rgba(72, 84, 100, 0.80)" } else { "#343E4E" }
    } else if is_glass {
        "rgba(255, 255, 255, 0.88)"
    } else {
        "#DCE3EC"
    };

    format!(
        r#"
        {base_css}
        .power-backdrop {{
            background-color: {win_bg};
            color: {fg};
        }}
        .power-card {{
            background-color: {card_bg};
            border: 1px solid {border};
            border-radius: 12px;
            padding: 16px;
        }}
        .power-muted {{
            color: {muted};
            font-size: 11.5px;
        }}
        .power-status-msg {{
            color: #F59E0B;
            font-size: 12px;
            font-weight: bold;
        }}
        button.power-option-btn, button.power-option-btn:backdrop {{
            background-color: {row_bg};
            background-image: none;
            box-shadow: none;
            text-shadow: none;
            color: {fg};
            border: 1px solid {border};
            border-radius: 999px;
            padding: 9px 18px;
        }}
        button.power-option-btn label, button.power-option-btn:backdrop label {{
            color: {fg};
        }}
        button.power-option-btn:hover, button.power-option-btn:focus {{
            background-color: {hover_bg};
            border-color: {accent};
        }}
        button.power-cancel-btn, button.power-cancel-btn:backdrop {{
            background-color: transparent;
            background-image: none;
            box-shadow: none;
            text-shadow: none;
            color: {fg};
            border: 1px solid {border};
            border-radius: 999px;
            padding: 9px 18px;
        }}
        button.power-cancel-btn label, button.power-cancel-btn:backdrop label {{
            color: {fg};
        }}
        button.power-cancel-btn:hover, button.power-cancel-btn:focus {{
            background-color: {hover_bg};
            border-color: {accent};
        }}
        /* Shut Down button is ALWAYS red independently of theme */
        button.shut-down-btn, button.shut-down-btn:backdrop {{
            background-color: #DC2626;
            background-image: none;
            box-shadow: none;
            text-shadow: none;
            color: #FFFFFF;
            border: 1px solid #B91C1C;
            border-radius: 999px;
            padding: 10px 18px;
        }}
        button.shut-down-btn label, button.shut-down-btn:backdrop label {{
            color: #FFFFFF;
        }}
        button.shut-down-btn:hover, button.shut-down-btn:backdrop:hover, button.shut-down-btn:focus {{
            background-color: #EF4444;
            border-color: #FFFFFF;
        }}
        button.shut-down-btn:active {{
            background-color: #B91C1C;
            border-color: #FFFFFF;
        }}
        "#
    )
}

/// Renders one of the five power action icons onto a Cairo context.
///
/// # Safety
/// `cr` must be a valid non-null `cairo_t*` pointer.
pub unsafe fn draw_action_glyph_cairo(
    cr: *mut c_void,
    w: f64,
    h: f64,
    kind: usize,
    rgb: (f64, f64, f64),
) {
    let cx = w * 0.5;
    let cy = h * 0.5;
    let sz = w.min(h);
    let deg = PI / 180.0;
    let (r, g, b) = rgb;

    cairo_save(cr);
    cairo_set_source_rgba(cr, r, g, b, 0.96);
    cairo_set_line_width(cr, 2.0);
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);

    match kind {
        // Cancel: crisp X mark
        0 => {
            let d = sz * 0.27;
            cairo_move_to(cr, cx - d, cy - d);
            cairo_line_to(cr, cx + d, cy + d);
            cairo_stroke(cr);
            cairo_move_to(cr, cx + d, cy - d);
            cairo_line_to(cr, cx - d, cy + d);
            cairo_stroke(cr);
        }
        // Suspend: mathematically closed crisp crescent moon
        1 => {
            let rr = sz * 0.34;
            cairo_new_sub_path(cr);
            cairo_arc(cr, cx - rr * 0.15, cy, rr, 60.0 * deg, 300.0 * deg);
            cairo_arc_negative(cr, cx + rr * 0.65, cy, rr * 0.916, 250.9 * deg, 109.1 * deg);
            cairo_close_path(cr);
            cairo_stroke(cr);
        }
        // Hibernate: save-to-disk squircle + center dot
        2 => {
            let bw = sz * 0.66;
            add_rounded_rect_path(cr, cx - bw * 0.5, cy - bw * 0.5, bw, bw, sz * 0.14);
            cairo_stroke(cr);
            cairo_new_sub_path(cr);
            cairo_arc(cr, cx, cy, sz * 0.11, 0.0, 2.0 * PI);
            cairo_fill(cr);
        }
        // Restart: circular refresh arc + arrow head
        3 => {
            let rr = sz * 0.32;
            cairo_new_sub_path(cr);
            cairo_arc(cr, cx, cy, rr, -135.0 * deg, 155.0 * deg);
            cairo_stroke(cr);
            let ax = cx + rr * (-135.0 * deg).cos();
            let ay = cy + rr * (-135.0 * deg).sin();
            cairo_move_to(cr, ax - 3.5, ay + 1.0);
            cairo_line_to(cr, ax + 1.5, ay - 3.5);
            cairo_line_to(cr, ax + 2.5, ay + 3.5);
            cairo_stroke(cr);
        }
        // Shut Down: white IEC power glyph
        _ => {
            draw_power_glyph_cairo(cr, cx, cy, sz * 0.30, 2.2, (1.0, 1.0, 1.0));
        }
    }

    cairo_restore(cr);
}
