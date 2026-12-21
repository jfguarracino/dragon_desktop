//! Cairo drawing signal callbacks for CPU, per-core, Memory/Swap, and Network/Disk charts.

use std::ffi::c_void;

use dragon_ui::color::ColorRgb;
use dragon_ui::gtk_sys::*;
use dragon_ui::theme_model::BesTheme;

use crate::backend::format_rate;
use crate::graphs::{
    compute_auto_scale_peak, draw_per_core_bars, draw_timeseries_graph, GraphSeries,
    TimeSeriesConfig,
};

use super::state::borrow_state;

fn theme_accent_rgb(theme: &BesTheme) -> (f64, f64, f64) {
    ColorRgb::from_hex(&theme.taskbar_accent)
        .map(|c| c.floats())
        .unwrap_or(if theme.is_dark() {
            (0.0, 0.659, 0.588)
        } else {
            (0.004, 0.302, 0.306)
        })
}

fn format_span_label(interval_ms: u32) -> String {
    format!("{}s ago", (60 * interval_ms / 1000).max(30))
}

pub(super) unsafe extern "C" fn on_draw_cpu_graph(
    widget: *mut c_void,
    cr: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    let state = borrow_state(data);
    let st = state.borrow();
    let w = gtk_widget_get_allocated_width(widget) as f64;
    let h = gtk_widget_get_allocated_height(widget) as f64;
    let cur_str = format!("{:.1}%", st.latest.cpu_total_pct);
    let span = format_span_label(st.interval_ms);
    let cfg = TimeSeriesConfig {
        title: "CPU Utilization History",
        is_dark: st.theme.is_dark(),
        fixed_max: Some(100.0),
        y_top_label: "100%".to_string(),
        y_mid_label: "50%".to_string(),
        y_bot_label: "0%".to_string(),
        x_span_label: &span,
    };
    let series = [GraphSeries {
        label: "CPU",
        value_text: &cur_str,
        color: theme_accent_rgb(&st.theme),
        values: &st.latest.cpu_history,
    }];
    draw_timeseries_graph(cr, w, h, &cfg, &series);
    0
}

pub(super) unsafe extern "C" fn on_draw_cores_graph(
    widget: *mut c_void,
    cr: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    let state = borrow_state(data);
    let st = state.borrow();
    let w = gtk_widget_get_allocated_width(widget) as f64;
    let h = gtk_widget_get_allocated_height(widget) as f64;
    draw_per_core_bars(
        cr,
        w,
        h,
        &st.latest.cpu_cores_pct,
        st.theme.is_dark(),
        theme_accent_rgb(&st.theme),
    );
    0
}

pub(super) unsafe extern "C" fn on_draw_mem_graph(
    widget: *mut c_void,
    cr: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    let state = borrow_state(data);
    let st = state.borrow();
    let w = gtk_widget_get_allocated_width(widget) as f64;
    let h = gtk_widget_get_allocated_height(widget) as f64;
    let mem_txt = format!("{:.1}%", st.latest.mem.used_pct);
    let swap_txt = format!("{:.1}%", st.latest.mem.swap_used_pct);
    let span = format_span_label(st.interval_ms);
    let cfg = TimeSeriesConfig {
        title: "Memory & Swap History",
        is_dark: st.theme.is_dark(),
        fixed_max: Some(100.0),
        y_top_label: "100%".to_string(),
        y_mid_label: "50%".to_string(),
        y_bot_label: "0%".to_string(),
        x_span_label: &span,
    };
    let series = [
        GraphSeries {
            label: "RAM",
            value_text: &mem_txt,
            color: theme_accent_rgb(&st.theme),
            values: &st.latest.mem_history,
        },
        GraphSeries {
            label: "Swap",
            value_text: &swap_txt,
            color: (0.851, 0.467, 0.024),
            values: &st.latest.swap_history,
        },
    ];
    draw_timeseries_graph(cr, w, h, &cfg, &series);
    0
}

pub(super) unsafe extern "C" fn on_draw_io_graph(
    widget: *mut c_void,
    cr: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    let state = borrow_state(data);
    let st = state.borrow();
    let w = gtk_widget_get_allocated_width(widget) as f64;
    let h = gtk_widget_get_allocated_height(widget) as f64;

    let net_combined: Vec<f64> = st
        .latest
        .net_rx_history
        .iter()
        .zip(st.latest.net_tx_history.iter())
        .map(|(a, b)| a + b)
        .collect();
    let disk_combined: Vec<f64> = st
        .latest
        .disk_read_history
        .iter()
        .zip(st.latest.disk_write_history.iter())
        .map(|(a, b)| a + b)
        .collect();
    let peak = compute_auto_scale_peak(&[&net_combined, &disk_combined], 64.0 * 1024.0);
    let net_txt = format_rate(st.latest.net_rx_bps + st.latest.net_tx_bps);
    let disk_txt = format_rate(st.latest.disk_read_bps + st.latest.disk_write_bps);
    let span = format_span_label(st.interval_ms);

    let cfg = TimeSeriesConfig {
        title: "Network & Disk Throughput",
        is_dark: st.theme.is_dark(),
        fixed_max: Some(peak),
        y_top_label: format_rate(peak),
        y_mid_label: format_rate(peak * 0.5),
        y_bot_label: "0 B/s".to_string(),
        x_span_label: &span,
    };
    let series = [
        GraphSeries {
            label: "Net",
            value_text: &net_txt,
            color: (0.020, 0.588, 0.412),
            values: &net_combined,
        },
        GraphSeries {
            label: "Disk",
            value_text: &disk_txt,
            color: (0.008, 0.518, 0.780),
            values: &disk_combined,
        },
    ];
    draw_timeseries_graph(cr, w, h, &cfg, &series);
    0
}
