//! Custom Anti-Aliased Cairo Vector Graph Renderers for BesOS System Monitor.
//!
//! Renders live 60-second scrolling area/line charts and per-CPU-core meters
//! directly onto `GtkDrawingArea` canvases with full live BesOS Light/Dark
//! theme adaptation.

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;

const CAIRO_FONT_SLANT_NORMAL: i32 = 0;
const CAIRO_FONT_WEIGHT_NORMAL: i32 = 0;
const CAIRO_FONT_WEIGHT_BOLD: i32 = 1;

/// One plotted time-series curve with label, RGB color, and sample values (oldest -> newest).
pub struct GraphSeries<'a> {
    pub label: &'a str,
    pub value_text: &'a str,
    pub color: (f64, f64, f64),
    pub values: &'a [f64],
}

/// Configuration for [`draw_timeseries_graph`].
pub struct TimeSeriesConfig<'a> {
    pub title: &'a str,
    pub is_dark: bool,
    pub fixed_max: Option<f64>,
    pub y_top_label: String,
    pub y_mid_label: String,
    pub y_bot_label: String,
    pub x_span_label: &'a str,
}

unsafe fn rounded_rect(cr: *mut c_void, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let deg = std::f64::consts::PI / 180.0;
    cairo_new_sub_path(cr);
    cairo_arc(cr, x + w - rad, y + rad, rad, -90.0 * deg, 0.0);
    cairo_arc(cr, x + w - rad, y + h - rad, rad, 0.0, 90.0 * deg);
    cairo_arc(cr, x + rad, y + h - rad, rad, 90.0 * deg, 180.0 * deg);
    cairo_arc(cr, x + rad, y + rad, rad, 180.0 * deg, 270.0 * deg);
    cairo_close_path(cr);
}

unsafe fn select_sans_font(cr: *mut c_void, size: f64, bold: bool) {
    let c_font = cstr("Sans");
    cairo_select_font_face(
        cr,
        c_font.as_ptr(),
        CAIRO_FONT_SLANT_NORMAL,
        if bold {
            CAIRO_FONT_WEIGHT_BOLD
        } else {
            CAIRO_FONT_WEIGHT_NORMAL
        },
    );
    cairo_set_font_size(cr, size);
}

unsafe fn draw_text(
    cr: *mut c_void,
    text: &str,
    x: f64,
    y: f64,
    size: f64,
    bold: bool,
    rgba: (f64, f64, f64, f64),
) {
    let c_txt = cstr(text);
    select_sans_font(cr, size, bold);
    cairo_set_source_rgba(cr, rgba.0, rgba.1, rgba.2, rgba.3);
    cairo_move_to(cr, x, y);
    cairo_show_text(cr, c_txt.as_ptr());
}

unsafe fn measure_text_w(cr: *mut c_void, text: &str, size: f64, bold: bool) -> f64 {
    let c_txt = cstr(text);
    select_sans_font(cr, size, bold);
    let mut ext = CairoTextExtents::default();
    cairo_text_extents(cr, c_txt.as_ptr(), &mut ext);
    ext.x_advance
}

/// Computes a smooth, nice upper scale bound for dynamic rate charts (bytes/sec).
pub fn compute_auto_scale_peak(series: &[&[f64]], min_floor: f64) -> f64 {
    let mut raw_max = 0.0f64;
    for s in series {
        for &v in *s {
            if v.is_finite() && v > raw_max {
                raw_max = v;
            }
        }
    }
    let target = (raw_max * 1.18).max(min_floor);
    // Snap to friendly binary steps so Y-axis scale feels steady
    let steps = [
        1024.0 * 16.0,
        1024.0 * 64.0,
        1024.0 * 256.0,
        1024.0 * 1024.0,
        1024.0 * 1024.0 * 4.0,
        1024.0 * 1024.0 * 16.0,
        1024.0 * 1024.0 * 64.0,
        1024.0 * 1024.0 * 256.0,
        1024.0 * 1024.0 * 1024.0,
    ];
    for &st in &steps {
        if target <= st {
            return st;
        }
    }
    target
}

/// Renders a multi-series 60-second scrolling area + line chart onto a Cairo context.
///
/// # Safety
/// `cr` must be a valid, non-null `cairo_t*` provided by GTK's `draw` signal.
pub unsafe fn draw_timeseries_graph(
    cr: *mut c_void,
    width: f64,
    height: f64,
    cfg: &TimeSeriesConfig<'_>,
    series: &[GraphSeries<'_>],
) {
    if cr.is_null() || width < 80.0 || height < 60.0 {
        return;
    }

    let (bg_card, bg_plot, border_col, grid_col, text_main, text_muted) = if cfg.is_dark {
        (
            (0.188, 0.216, 0.251, 1.0), // #303740
            (0.125, 0.145, 0.173, 1.0), // #20252C
            (0.286, 0.322, 0.369, 1.0), // #49525E
            (1.0, 1.0, 1.0, 0.10),
            (0.953, 0.969, 0.984, 1.0),
            (0.616, 0.678, 0.753, 1.0),
        )
    } else {
        (
            (0.973, 0.980, 0.992, 1.0), // #F8FAFC
            (1.0, 1.0, 1.0, 1.0),       // #FFFFFF
            (0.690, 0.725, 0.792, 1.0), // #B0B9CA
            (0.06, 0.09, 0.16, 0.09),
            (0.059, 0.090, 0.165, 1.0),
            (0.278, 0.333, 0.412, 1.0),
        )
    };

    cairo_save(cr);

    // Outer card frame (smooth concentric interior corners)
    rounded_rect(cr, 0.5, 0.5, width - 1.0, height - 1.0, 10.0);
    cairo_set_source_rgba(cr, bg_card.0, bg_card.1, bg_card.2, bg_card.3);
    cairo_fill_preserve(cr);
    cairo_set_source_rgba(cr, border_col.0, border_col.1, border_col.2, border_col.3);
    cairo_set_line_width(cr, 1.0);
    cairo_stroke(cr);

    // Header row: title on left, live legend + values on right
    let header_y = 22.0;
    draw_text(cr, cfg.title, 14.0, header_y, 12.5, true, text_main);

    let mut rx = width - 14.0;
    for s in series.iter().rev() {
        let combined = format!("{}: {}", s.label, s.value_text);
        let tw = measure_text_w(cr, &combined, 11.2, true);
        let pill_w = tw + 22.0;
        let px = rx - pill_w;
        rounded_rect(cr, px, 7.0, pill_w, 21.0, 6.0);
        cairo_set_source_rgba(cr, s.color.0, s.color.1, s.color.2, if cfg.is_dark { 0.22 } else { 0.12 });
        cairo_fill(cr);

        // Color dot
        cairo_new_sub_path(cr);
        cairo_arc(cr, px + 10.0, 17.5, 3.6, 0.0, 2.0 * std::f64::consts::PI);
        cairo_set_source_rgba(cr, s.color.0, s.color.1, s.color.2, 1.0);
        cairo_fill(cr);

        draw_text(cr, &combined, px + 18.0, 21.2, 11.2, true, text_main);
        rx = px - 8.0;
    }

    // Plot area geometry
    let plot_x = 14.0;
    let plot_y = 34.0;
    let plot_w = (width - 28.0).max(40.0);
    let plot_h = (height - 56.0).max(28.0);

    // Plot box fill & subtle frame
    rounded_rect(cr, plot_x, plot_y, plot_w, plot_h, 8.0);
    cairo_set_source_rgba(cr, bg_plot.0, bg_plot.1, bg_plot.2, bg_plot.3);
    cairo_fill_preserve(cr);
    cairo_set_source_rgba(cr, border_col.0, border_col.1, border_col.2, 0.55);
    cairo_set_line_width(cr, 1.0);
    cairo_stroke(cr);

    // Clip curves and grid inside plot box
    cairo_save(cr);
    rounded_rect(cr, plot_x + 1.0, plot_y + 1.0, plot_w - 2.0, plot_h - 2.0, 7.0);
    cairo_clip(cr);

    // Subtle dashed horizontal gridlines (25%, 50%, 75%)
    let dashes = [4.0f64, 4.0f64];
    cairo_set_dash(cr, dashes.as_ptr(), 2, 0.0);
    cairo_set_line_width(cr, 1.0);
    cairo_set_source_rgba(cr, grid_col.0, grid_col.1, grid_col.2, grid_col.3);
    for frac in [0.25, 0.50, 0.75] {
        let gy = (plot_y + plot_h * frac).round() + 0.5;
        cairo_move_to(cr, plot_x, gy);
        cairo_line_to(cr, plot_x + plot_w, gy);
        cairo_stroke(cr);
    }
    // Subtle vertical quarter gridlines
    for frac in [0.25, 0.50, 0.75] {
        let gx = (plot_x + plot_w * frac).round() + 0.5;
        cairo_move_to(cr, gx, plot_y);
        cairo_line_to(cr, gx, plot_y + plot_h);
        cairo_stroke(cr);
    }
    cairo_set_dash(cr, std::ptr::null(), 0, 0.0);

    // Determine Y-axis ceiling
    let max_y = cfg.fixed_max.unwrap_or_else(|| {
        let refs: Vec<&[f64]> = series.iter().map(|s| s.values).collect();
        compute_auto_scale_peak(&refs, 16.0 * 1024.0)
    });
    let safe_max = max_y.max(1e-6);

    // Draw each series with soft vertical gradient fill + crisp rounded stroke
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);

    for s in series {
        let n = s.values.len();
        if n < 2 {
            continue;
        }
        let step_x = plot_w / ((n - 1) as f64);

        // Filled gradient area under curve
        cairo_new_path(cr);
        for (i, &val) in s.values.iter().enumerate() {
            let norm = (val / safe_max).clamp(0.0, 1.0);
            let px = plot_x + i as f64 * step_x;
            let py = plot_y + plot_h - norm * (plot_h - 4.0) - 2.0;
            if i == 0 {
                cairo_move_to(cr, px, plot_y + plot_h);
                cairo_line_to(cr, px, py);
            } else {
                cairo_line_to(cr, px, py);
            }
        }
        cairo_line_to(cr, plot_x + plot_w, plot_y + plot_h);
        cairo_close_path(cr);

        let pat = cairo_pattern_create_linear(0.0, plot_y, 0.0, plot_y + plot_h);
        if !pat.is_null() {
            cairo_pattern_add_color_stop_rgba(
                pat,
                0.0,
                s.color.0,
                s.color.1,
                s.color.2,
                if cfg.is_dark { 0.34 } else { 0.24 },
            );
            cairo_pattern_add_color_stop_rgba(pat, 1.0, s.color.0, s.color.1, s.color.2, 0.02);
            cairo_set_source(cr, pat);
            cairo_fill(cr);
            cairo_pattern_destroy(pat);
        }

        // Crisp foreground stroke
        cairo_new_path(cr);
        let mut last_px = plot_x;
        let mut last_py = plot_y + plot_h - 2.0;
        for (i, &val) in s.values.iter().enumerate() {
            let norm = (val / safe_max).clamp(0.0, 1.0);
            let px = plot_x + i as f64 * step_x;
            let py = plot_y + plot_h - norm * (plot_h - 4.0) - 2.0;
            if i == 0 {
                cairo_move_to(cr, px, py);
            } else {
                cairo_line_to(cr, px, py);
            }
            last_px = px;
            last_py = py;
        }
        cairo_set_source_rgba(cr, s.color.0, s.color.1, s.color.2, 1.0);
        cairo_set_line_width(cr, 2.2);
        cairo_stroke(cr);

        // Live endpoint dot
        cairo_new_sub_path(cr);
        cairo_arc(cr, last_px - 2.0, last_py, 3.2, 0.0, 2.0 * std::f64::consts::PI);
        cairo_set_source_rgba(cr, s.color.0, s.color.1, s.color.2, 1.0);
        cairo_fill(cr);
    }

    // Y-axis scale annotations tucked inside left edge of plot
    draw_text(cr, &cfg.y_top_label, plot_x + 6.0, plot_y + 13.0, 9.8, false, text_muted);
    draw_text(
        cr,
        &cfg.y_mid_label,
        plot_x + 6.0,
        plot_y + plot_h * 0.5 - 3.0,
        9.8,
        false,
        text_muted,
    );
    draw_text(
        cr,
        &cfg.y_bot_label,
        plot_x + 6.0,
        plot_y + plot_h - 5.0,
        9.8,
        false,
        text_muted,
    );

    cairo_restore(cr);

    // X-axis footer labels
    let foot_y = height - 6.0;
    draw_text(cr, cfg.x_span_label, plot_x, foot_y, 9.8, false, text_muted);
    let now_w = measure_text_w(cr, "Now", 9.8, false);
    draw_text(cr, "Now", plot_x + plot_w - now_w, foot_y, 9.8, false, text_muted);

    cairo_restore(cr);
}

/// Renders a responsive multi-column per-CPU-core horizontal utilization bar card.
///
/// # Safety
/// `cr` must be a valid, non-null `cairo_t*` provided by GTK's `draw` signal.
pub unsafe fn draw_per_core_bars(
    cr: *mut c_void,
    width: f64,
    height: f64,
    cores_pct: &[f64],
    is_dark: bool,
    accent_rgb: (f64, f64, f64),
) {
    if cr.is_null() || width < 80.0 || height < 44.0 {
        return;
    }

    let (bg_card, track_col, border_col, text_main, text_muted) = if is_dark {
        (
            (0.188, 0.216, 0.251, 1.0),
            (0.125, 0.145, 0.173, 1.0),
            (0.286, 0.322, 0.369, 1.0),
            (0.953, 0.969, 0.984, 1.0),
            (0.616, 0.678, 0.753, 1.0),
        )
    } else {
        (
            (0.973, 0.980, 0.992, 1.0),
            (0.863, 0.882, 0.914, 1.0),
            (0.690, 0.725, 0.792, 1.0),
            (0.059, 0.090, 0.165, 1.0),
            (0.278, 0.333, 0.412, 1.0),
        )
    };

    cairo_save(cr);

    rounded_rect(cr, 0.5, 0.5, width - 1.0, height - 1.0, 10.0);
    cairo_set_source_rgba(cr, bg_card.0, bg_card.1, bg_card.2, bg_card.3);
    cairo_fill_preserve(cr);
    cairo_set_source_rgba(cr, border_col.0, border_col.1, border_col.2, border_col.3);
    cairo_set_line_width(cr, 1.0);
    cairo_stroke(cr);

    let title = format!("Per-Core Utilization ({} logical cores)", cores_pct.len().max(1));
    draw_text(cr, &title, 14.0, 20.0, 11.8, true, text_main);

    let n = cores_pct.len().max(1);
    let cols = if n <= 2 { n } else { 4 };
    let rows = n.div_ceil(cols);
    let pad_x = 14.0;
    let top_y = 28.0;
    let gap_x = 14.0;
    let gap_y = 6.0;
    let cell_w = ((width - pad_x * 2.0 - gap_x * (cols as f64 - 1.0)) / cols as f64).max(60.0);
    let avail_h = (height - top_y - 10.0).max(16.0);
    let cell_h = ((avail_h - gap_y * (rows as f64 - 1.0)) / rows as f64).clamp(16.0, 26.0);

    for (idx, &pct_raw) in cores_pct.iter().take(16).enumerate() {
        let pct = pct_raw.clamp(0.0, 100.0);
        let c = idx % cols;
        let r = idx / cols;
        let x = pad_x + c as f64 * (cell_w + gap_x);
        let y = top_y + r as f64 * (cell_h + gap_y);
        if y + cell_h > height - 4.0 {
            break;
        }

        let lbl = format!("CPU {}", idx);
        let pct_txt = format!("{:.0}%", pct);
        draw_text(cr, &lbl, x, y + 11.0, 10.2, true, text_muted);
        let pw = measure_text_w(cr, &pct_txt, 10.2, true);
        draw_text(cr, &pct_txt, x + cell_w - pw, y + 11.0, 10.2, true, text_main);

        let bar_y = y + 14.0;
        let bar_h = (cell_h - 14.0).clamp(5.0, 8.0);
        rounded_rect(cr, x, bar_y, cell_w, bar_h, 4.0);
        cairo_set_source_rgba(cr, track_col.0, track_col.1, track_col.2, track_col.3);
        cairo_fill(cr);

        let fill_w = (cell_w * (pct / 100.0)).max(if pct > 0.5 { bar_h } else { 0.0 });
        if fill_w > 0.0 {
            let col = if pct >= 90.0 {
                (0.863, 0.149, 0.149) // crimson
            } else if pct >= 70.0 {
                (0.851, 0.467, 0.024) // amber
            } else {
                accent_rgb
            };
            rounded_rect(cr, x, bar_y, fill_w.min(cell_w), bar_h, 4.0);
            cairo_set_source_rgba(cr, col.0, col.1, col.2, 0.96);
            cairo_fill(cr);
        }
    }

    cairo_restore(cr);
}
