//! Native BesOS GTK3 CSD + Cairo Frontend for BesOS System Monitor (`bes-system-monitor`).
//!
//! Features:
//! - Unified BesOS Light/Dark live theme switching via `register_live_theme_hook`
//! - Real-time 60-second anti-aliased Cairo resource charts & per-core utilization bars
//! - Pooled-row searchable/sortable Process Manager (zero widget churn, preserved scroll & selection)
//! - Safe Process Actions (End `SIGTERM`, Force Kill `SIGKILL`, Pause/Resume, Debian `renice`)
//! - Mounted File Systems (Debian `findmnt`) & Network/Sensors (Debian `iproute2/ss` & `lm-sensors`)

#[path = "gui/callbacks.rs"]
mod callbacks;
#[path = "gui/css.rs"]
mod css;
#[path = "gui/graphs_cb.rs"]
mod graphs_cb;
#[path = "gui/pages.rs"]
mod pages;
#[path = "gui/refresh.rs"]
mod refresh;
#[path = "gui/state.rs"]
mod state;

use std::cell::RefCell;
use std::rc::Rc;

use dragon_ui::gtk_sys::*;
use dragon_ui::system_status::load_active_theme_with_fallback;

use crate::backend::{
    current_username, format_uptime, MonitorSampler, ProcessScope, ProcessSortColumn,
};
use crate::MonitorTab;

use callbacks::{on_warmup_sample_tick, wire_monitor_signals};
pub use css::build_monitor_css;
use pages::{
    build_filesystems_page, build_network_page, build_processes_page, build_resources_page,
};
use refresh::{apply_active_tab, apply_scope_styles, apply_sort_headers, refresh_ui_from_snapshot};
use state::{
    leak_state_ptr, make_button, make_label, MonitorAppState, SharedState, PROC_POOL_SIZE,
};

/// Launches the BesOS System Monitor GTK3/Cairo GUI window.
pub fn launch_monitor_gui(initial_tab: MonitorTab, initial_interval_ms: u32) {
    unsafe {
        g_set_prgname(cstr("bes-system-monitor").as_ptr());

        let theme = load_active_theme_with_fallback(false);
        apply_besos_theme_for(&theme);
        apply_css_for_screen(&build_monitor_css(&theme));

        let mut sampler = MonitorSampler::new();
        let initial_snap = sampler.sample();
        let backend_badge = sampler.backend_status().summary_badge();
        let current_user = current_username();

        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(window);
        let c_title = cstr("System Monitor");
        gtk_window_set_title(window, c_title.as_ptr());
        gtk_window_set_default_size(window, 1020, 640);
        gtk_window_set_position(window, GTK_WIN_POS_CENTER);
        gtk_window_set_resizable(window, 1);

        let icon_candidates = [
            dragon_common::paths::resolve_icon_file("icon-system-monitor.svg"),
            dragon_common::paths::resolve_icon_png("icon-system-monitor"),
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../assets/icons/icon-system-monitor.svg"
            )
            .to_string(),
        ];
        for path in &icon_candidates {
            if std::path::Path::new(path).exists()
                && gtk_window_set_icon_from_file(window, cstr(path).as_ptr(), std::ptr::null_mut())
                    != 0
            {
                break;
            }
        }

        let header_bar = gtk_header_bar_new();
        gtk_header_bar_set_title(header_bar, c_title.as_ptr());
        let init_sub = format!(
            "{} · Up {} · Load {:.2} {:.2} {:.2}",
            initial_snap.hostname,
            format_uptime(initial_snap.uptime_secs),
            initial_snap.load_avg.0,
            initial_snap.load_avg.1,
            initial_snap.load_avg.2
        );
        gtk_header_bar_set_subtitle(header_bar, cstr(&init_sub).as_ptr());
        gtk_header_bar_set_show_close_button(header_bar, 1);
        if let Some(hdr_icon) =
            load_scaled_icon_widget(&["icon-system-monitor.svg", "icon-system-monitor.png"], 22)
        {
            gtk_header_bar_pack_start(header_bar, hdr_icon);
        }

        let combo_rate = gtk_combo_box_text_new();
        for lbl in ["0.5s", "1.0s", "2.0s"] {
            gtk_combo_box_text_append_text(combo_rate, cstr(lbl).as_ptr());
        }
        let active_rate_idx = match initial_interval_ms {
            0..=750 => 0,
            751..=1500 => 1,
            _ => 2,
        };
        gtk_combo_box_set_active(combo_rate, active_rate_idx);
        gtk_widget_set_tooltip_text(combo_rate, cstr("Sampling refresh interval").as_ptr());

        let btn_pause = make_button("Pause", "mon-btn");
        gtk_widget_set_tooltip_text(
            btn_pause,
            cstr("Pause or resume live updates (Space)").as_ptr(),
        );
        gtk_header_bar_pack_end(header_bar, btn_pause);
        gtk_header_bar_pack_end(header_bar, combo_rate);
        gtk_window_set_titlebar(window, header_bar);

        let root_scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
        gtk_scrolled_window_set_policy(root_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_container_add(window, root_scroll);

        let root_vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
        gtk_container_add(root_scroll, root_vbox);

        let tab_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
        set_css_class(tab_bar, "mon-tabbar", true);
        let mut tab_buttons = [std::ptr::null_mut(); 4];
        for (i, lbl) in ["Resources", "Processes", "File Systems", "Network & Sensors"]
            .iter()
            .enumerate()
        {
            let b = make_button(lbl, "mon-tab-btn");
            gtk_box_pack_start(tab_bar, b, 0, 0, 0);
            tab_buttons[i] = b;
        }
        gtk_box_pack_start(root_vbox, tab_bar, 0, 0, 0);

        let content_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
        gtk_container_set_border_width(content_box, 10);
        gtk_box_pack_start(root_vbox, content_box, 1, 1, 0);

        let res = build_resources_page(content_box, initial_snap.cpu_cores_pct.len());
        let proc_ui = build_processes_page(content_box);
        let fs_ui = build_filesystems_page(content_box);
        let net_ui = build_network_page(content_box);

        let status_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        set_css_class(status_bar, "mon-statusbar", true);
        let lbl_status_left =
            make_label(&format!("Backend: {backend_badge}"), "mon-status-text", Some(0.0));
        gtk_box_pack_start(status_bar, lbl_status_left, 1, 1, 0);
        let lbl_status_right = make_label(
            "Refresh: 1.0s · Ctrl+1–4 Tabs · Ctrl+F Search · Space Pause",
            "mon-status-text",
            Some(1.0),
        );
        gtk_box_pack_end(status_bar, lbl_status_right, 0, 0, 0);
        gtk_box_pack_start(root_vbox, status_bar, 0, 0, 0);

        let state: SharedState = Rc::new(RefCell::new(MonitorAppState {
            sampler,
            latest: initial_snap,
            theme,
            current_user,
            active_tab: initial_tab.index(),
            paused: false,
            interval_ms: initial_interval_ms,
            timer_id: 0,
            search_query: String::new(),
            scope: ProcessScope::All,
            sort_col: ProcessSortColumn::Cpu,
            sort_desc: true,
            selected_pid: None,
            row_pids: vec![0; PROC_POOL_SIZE],
            action_feedback: String::new(),
            header_bar,
            btn_pause,
            tab_buttons,
            tab_pages: [res.page, proc_ui.page, fs_ui.page, net_ui.page],
            kpi_cpu_val: res.kpi_cpu_val,
            kpi_cpu_sub: res.kpi_cpu_sub,
            kpi_cpu_bar: res.kpi_cpu_bar,
            kpi_mem_val: res.kpi_mem_val,
            kpi_mem_sub: res.kpi_mem_sub,
            kpi_mem_bar: res.kpi_mem_bar,
            kpi_swap_val: res.kpi_swap_val,
            kpi_swap_sub: res.kpi_swap_sub,
            kpi_swap_bar: res.kpi_swap_bar,
            kpi_io_val: res.kpi_io_val,
            kpi_io_sub: res.kpi_io_sub,
            da_cpu: res.da_cpu,
            da_cores: res.da_cores,
            da_mem: res.da_mem,
            da_io: res.da_io,
            search_entry: proc_ui.search_entry,
            scope_buttons: proc_ui.scope_buttons,
            lbl_proc_summary: proc_ui.lbl_proc_summary,
            col_hdr_name: proc_ui.col_hdr_name,
            col_hdr_pid: proc_ui.col_hdr_pid,
            col_hdr_cpu: proc_ui.col_hdr_cpu,
            col_hdr_mem: proc_ui.col_hdr_mem,
            col_hdr_threads: proc_ui.col_hdr_threads,
            proc_rows: proc_ui.proc_rows,
            lbl_selected_proc: proc_ui.lbl_selected_proc,
            btn_end_proc: proc_ui.btn_end_proc,
            btn_kill_proc: proc_ui.btn_kill_proc,
            btn_pause_proc: proc_ui.btn_pause_proc,
            btn_nice_high: proc_ui.btn_nice_high,
            btn_nice_norm: proc_ui.btn_nice_norm,
            btn_nice_low: proc_ui.btn_nice_low,
            lbl_disk_summary: fs_ui.lbl_disk_summary,
            fs_rows: fs_ui.fs_rows,
            lbl_socket_summary: net_ui.lbl_socket_summary,
            net_rows: net_ui.net_rows,
            lbl_sensor_empty: net_ui.lbl_sensor_empty,
            sensor_rows: net_ui.sensor_rows,
            lbl_status_right,
        }));

        wire_monitor_signals(window, combo_rate, &state);

        // Show child subtrees first, hide inactive tab pages BEFORE mapping the window
        // so GTK computes initial window geometry strictly for the single active tab.
        gtk_widget_show_all(header_bar);
        gtk_widget_show_all(root_scroll);
        {
            let mut st = state.borrow_mut();
            apply_active_tab(&mut st);
            apply_scope_styles(&st);
            apply_sort_headers(&st);
            refresh_ui_from_snapshot(&mut st);
        }
        gtk_widget_show(window);

        // Fast initial second sample (220ms) so CPU% & rates populate right away before steady polling.
        g_timeout_add(220, Some(on_warmup_sample_tick), leak_state_ptr(&state));

        gtk_main();
    }
}
