//! Snapshot-to-widget synchronization across all four System Monitor tabs.

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;

use crate::backend::{
    filter_and_sort_processes, format_bytes, format_rate, format_state_label, format_uptime,
    ProcessScope, ProcessSortColumn,
};

use super::state::{
    set_text, MonitorAppState, FS_POOL_SIZE, NET_POOL_SIZE, PROC_POOL_SIZE, SENSOR_POOL_SIZE,
};

pub(super) unsafe fn apply_active_tab(st: &mut MonitorAppState) {
    for (i, (&btn, &page)) in st.tab_buttons.iter().zip(st.tab_pages.iter()).enumerate() {
        let active = i == st.active_tab;
        set_css_class(btn, "mon-tab-active", active);
        set_css_class(btn, "mon-tab-btn", !active);
        gtk_widget_set_visible(page, i32::from(active));
    }
}

pub(super) unsafe fn apply_scope_styles(st: &MonitorAppState) {
    let active_idx = match st.scope {
        ProcessScope::All => 0,
        ProcessScope::Mine => 1,
        ProcessScope::Active => 2,
    };
    for (i, &btn) in st.scope_buttons.iter().enumerate() {
        set_css_class(btn, "mon-btn-active", i == active_idx);
        set_css_class(btn, "mon-btn", i != active_idx);
    }
}

pub(super) unsafe fn apply_sort_headers(st: &MonitorAppState) {
    let arrow = if st.sort_desc { " ▼" } else { " ▲" };
    let pairs = [
        (st.col_hdr_name, "Process", ProcessSortColumn::Name),
        (st.col_hdr_pid, "PID", ProcessSortColumn::Pid),
        (st.col_hdr_cpu, "CPU %", ProcessSortColumn::Cpu),
        (st.col_hdr_mem, "Memory", ProcessSortColumn::Memory),
        (st.col_hdr_threads, "Threads", ProcessSortColumn::Threads),
    ];
    for (btn, base, col) in pairs {
        let active = st.sort_col == col;
        let lbl = if active {
            format!("{base}{arrow}")
        } else {
            base.to_string()
        };
        gtk_button_set_label(btn, cstr(&lbl).as_ptr());
        set_css_class(btn, "mon-col-hdr-active", active);
    }
}

pub(super) unsafe fn update_status_right(st: &MonitorAppState) {
    let rate = if st.paused {
        "Paused".to_string()
    } else {
        format!("{:.1}s", st.interval_ms as f64 / 1000.0)
    };
    set_text(
        st.lbl_status_right,
        &format!("Refresh: {rate} · Ctrl+1–4 Tabs · Ctrl+F Search · Space Pause"),
    );
}

unsafe fn set_progress_bar_severity(bar: *mut c_void, pct: f64) {
    gtk_progress_bar_set_fraction(bar, (pct / 100.0).clamp(0.0, 1.0));
    set_css_class(bar, "mon-bar-crit", pct >= 90.0);
    set_css_class(bar, "mon-bar-warn", (75.0..90.0).contains(&pct));
}

pub(super) unsafe fn refresh_ui_from_snapshot(st: &mut MonitorAppState) {
    let sub = format!(
        "{} · Up {} · Load {:.2} {:.2} {:.2}",
        st.latest.hostname,
        format_uptime(st.latest.uptime_secs),
        st.latest.load_avg.0,
        st.latest.load_avg.1,
        st.latest.load_avg.2
    );
    gtk_header_bar_set_subtitle(st.header_bar, cstr(&sub).as_ptr());

    set_text(st.kpi_cpu_val, &format!("{:.1}%", st.latest.cpu_total_pct));
    let freq_part = st
        .latest
        .cpu_freq_mhz
        .map(|m| {
            if m >= 1000.0 {
                format!(" · {:.2} GHz", m / 1000.0)
            } else {
                format!(" · {m:.0} MHz")
            }
        })
        .unwrap_or_default();
    set_text(
        st.kpi_cpu_sub,
        &format!(
            "{} cores{freq_part} · Load {:.2}",
            st.latest.cpu_cores_pct.len().max(1),
            st.latest.load_avg.0
        ),
    );
    set_progress_bar_severity(st.kpi_cpu_bar, st.latest.cpu_total_pct);

    set_text(
        st.kpi_mem_val,
        &format!(
            "{} / {}",
            format_bytes(st.latest.mem.used_bytes),
            format_bytes(st.latest.mem.total_bytes)
        ),
    );
    set_text(
        st.kpi_mem_sub,
        &format!(
            "{:.1}% used · Avail {} · Cache {}",
            st.latest.mem.used_pct,
            format_bytes(st.latest.mem.available_bytes),
            format_bytes(st.latest.mem.cached_bytes)
        ),
    );
    set_progress_bar_severity(st.kpi_mem_bar, st.latest.mem.used_pct);

    if st.latest.mem.swap_total_bytes > 0 {
        set_text(
            st.kpi_swap_val,
            &format!(
                "{} / {}",
                format_bytes(st.latest.mem.swap_used_bytes),
                format_bytes(st.latest.mem.swap_total_bytes)
            ),
        );
        let zram_note = st
            .latest
            .mem
            .zram_summary
            .as_deref()
            .unwrap_or("Swap active");
        set_text(
            st.kpi_swap_sub,
            &format!("{:.1}% used · {zram_note}", st.latest.mem.swap_used_pct),
        );
        set_progress_bar_severity(st.kpi_swap_bar, st.latest.mem.swap_used_pct);
    } else {
        set_text(st.kpi_swap_val, "Not active");
        set_text(st.kpi_swap_sub, "No swap or ZRAM device");
        set_progress_bar_severity(st.kpi_swap_bar, 0.0);
    }

    set_text(
        st.kpi_io_val,
        &format!(
            "↓ {}  ↑ {}",
            format_rate(st.latest.net_rx_bps),
            format_rate(st.latest.net_tx_bps)
        ),
    );
    set_text(
        st.kpi_io_sub,
        &format!(
            "Disk R {} · W {}",
            format_rate(st.latest.disk_read_bps),
            format_rate(st.latest.disk_write_bps)
        ),
    );

    if st.active_tab == 0 {
        for da in [st.da_cpu, st.da_cores, st.da_mem, st.da_io] {
            gtk_widget_queue_draw(da);
        }
    }

    refresh_processes_ui(st);
    refresh_filesystems_ui(st);
    refresh_network_sensors_ui(st);
}

unsafe fn set_proc_actions_sensitive(st: &MonitorAppState, sensitive: bool) {
    let flag = i32::from(sensitive);
    for b in [
        st.btn_end_proc,
        st.btn_kill_proc,
        st.btn_pause_proc,
        st.btn_nice_high,
        st.btn_nice_norm,
        st.btn_nice_low,
    ] {
        gtk_widget_set_sensitive(b, flag);
    }
}

pub(super) unsafe fn refresh_processes_ui(st: &mut MonitorAppState) {
    let filtered = filter_and_sort_processes(
        &st.latest.processes,
        &st.search_query,
        st.scope,
        &st.current_user,
        st.sort_col,
        st.sort_desc,
    );

    set_text(
        st.lbl_proc_summary,
        &format!(
            "{} shown / {} total · {} running · {} threads",
            filtered.len(),
            st.latest.processes.len(),
            st.latest.running_processes,
            st.latest.total_threads
        ),
    );

    let sel_pid = st.selected_pid;
    let visible_n = filtered.len().min(PROC_POOL_SIZE);
    for (idx, row) in st.proc_rows.iter().enumerate() {
        if idx < visible_n {
            let p = filtered[idx];
            st.row_pids[idx] = p.pid;
            set_text(row.lbl_name, &p.name);
            set_text(row.lbl_pid, &p.pid.to_string());
            set_text(row.lbl_user, &p.user);
            set_text(row.lbl_state, format_state_label(&p.state));
            set_text(row.lbl_cpu, &format!("{:.1}%", p.cpu_pct));
            set_text(row.lbl_mem, &format_bytes(p.rss_bytes));
            set_text(row.lbl_threads, &p.threads.to_string());
            set_text(row.lbl_nice, &format!("{:+}", p.nice));
            gtk_widget_set_tooltip_text(row.button, cstr(&p.cmdline).as_ptr());
            set_css_class(row.button, "mon-proc-row-selected", sel_pid == Some(p.pid));
            gtk_widget_set_visible(row.button, 1);
        } else {
            st.row_pids[idx] = 0;
            set_css_class(row.button, "mon-proc-row-selected", false);
            gtk_widget_set_visible(row.button, 0);
        }
    }

    let selected_entry = sel_pid.and_then(|pid| st.latest.processes.iter().find(|p| p.pid == pid));
    if let Some(p) = selected_entry {
        let can_control = p.pid > 1 && p.pid != std::process::id();
        let summary = if st.action_feedback.is_empty() {
            format!(
                "Selected: {} (PID {}) · {} · Nice {:+} · RSS {}",
                p.name,
                p.pid,
                format_state_label(&p.state),
                p.nice,
                format_bytes(p.rss_bytes)
            )
        } else {
            format!("{} (PID {}) — {}", p.name, p.pid, st.action_feedback)
        };
        set_text(st.lbl_selected_proc, &summary);
        let is_paused = p.state.starts_with('T') || p.state.starts_with('t');
        gtk_button_set_label(
            st.btn_pause_proc,
            cstr(if is_paused { "Resume" } else { "Pause" }).as_ptr(),
        );
        set_proc_actions_sensitive(st, can_control);
    } else {
        let msg = if st.action_feedback.is_empty() {
            "Select a process row to end, pause, or change priority"
        } else {
            &st.action_feedback
        };
        set_text(st.lbl_selected_proc, msg);
        set_proc_actions_sensitive(st, false);
    }
}

unsafe fn refresh_filesystems_ui(st: &MonitorAppState) {
    set_text(
        st.lbl_disk_summary,
        &format!(
            "{} mounted · Read {} · Write {}",
            st.latest.filesystems.len(),
            format_rate(st.latest.disk_read_bps),
            format_rate(st.latest.disk_write_bps)
        ),
    );
    let n = st.latest.filesystems.len().min(FS_POOL_SIZE);
    for (idx, row) in st.fs_rows.iter().enumerate() {
        if idx < n {
            let fs = &st.latest.filesystems[idx];
            set_text(row.lbl_target, &fs.target);
            set_text(row.lbl_badge, if fs.read_only { "RO" } else { "RW" });
            set_css_class(row.lbl_badge, "mon-badge-warn", fs.read_only);
            set_css_class(row.lbl_badge, "mon-badge", !fs.read_only);
            set_text(row.lbl_meta, &format!("{} ({})", fs.source, fs.fstype));
            set_text(
                row.lbl_usage,
                &format!(
                    "{} / {} ({} free · {:.1}%)",
                    format_bytes(fs.used_bytes),
                    format_bytes(fs.total_bytes),
                    format_bytes(fs.avail_bytes),
                    fs.used_pct
                ),
            );
            let is_immutable_media =
                fs.read_only && matches!(fs.fstype.as_str(), "iso9660" | "squashfs");
            if is_immutable_media {
                gtk_progress_bar_set_fraction(row.bar, (fs.used_pct / 100.0).clamp(0.0, 1.0));
                set_css_class(row.bar, "mon-bar-crit", false);
                set_css_class(row.bar, "mon-bar-warn", false);
            } else {
                set_progress_bar_severity(row.bar, fs.used_pct);
            }
            gtk_widget_set_visible(row.card, 1);
        } else {
            gtk_widget_set_visible(row.card, 0);
        }
    }
}

unsafe fn refresh_network_sensors_ui(st: &MonitorAppState) {
    let ports_txt = if st.latest.sockets.listening_ports.is_empty() {
        String::new()
    } else {
        format!(" · {}", st.latest.sockets.listening_ports.join(", "))
    };
    set_text(
        st.lbl_socket_summary,
        &format!(
            "TCP {} est / {} listen · UDP {}{ports_txt}",
            st.latest.sockets.tcp_established,
            st.latest.sockets.tcp_listen,
            st.latest.sockets.udp_total,
        ),
    );

    let net_n = st.latest.net_interfaces.len().min(NET_POOL_SIZE);
    for (idx, row) in st.net_rows.iter().enumerate() {
        if idx < net_n {
            let nic = &st.latest.net_interfaces[idx];
            set_text(row.lbl_name, &format!("{} ({})", nic.name, nic.kind));
            set_text(row.lbl_state, if nic.is_up { "UP" } else { "DOWN" });
            set_css_class(row.lbl_state, "mon-badge-ok", nic.is_up);
            set_css_class(row.lbl_state, "mon-badge", !nic.is_up);
            set_text(row.lbl_ip, nic.ipv4.as_deref().unwrap_or("No IPv4"));
            set_text(
                row.lbl_rates,
                &format!("↓ {}  ↑ {}", format_rate(nic.rx_bps), format_rate(nic.tx_bps)),
            );
            set_text(
                row.lbl_totals,
                &format!(
                    "Total: ↓ {} / ↑ {}",
                    format_bytes(nic.rx_total_bytes),
                    format_bytes(nic.tx_total_bytes)
                ),
            );
            gtk_widget_set_visible(row.card, 1);
        } else {
            gtk_widget_set_visible(row.card, 0);
        }
    }

    let sens_n = st.latest.sensors.len().min(SENSOR_POOL_SIZE);
    gtk_widget_set_visible(st.lbl_sensor_empty, i32::from(sens_n == 0));
    for (idx, row) in st.sensor_rows.iter().enumerate() {
        if idx < sens_n {
            let s = &st.latest.sensors[idx];
            set_text(row.lbl_title, &format!("{} ({})", s.label, s.kind));
            set_text(row.lbl_chip, &s.chip);
            let val_str = if s.unit == "RPM" {
                format!("{:.0} RPM", s.value)
            } else {
                format!("{:.1} {}", s.value, s.unit)
            };
            let thresh = s
                .crit_value
                .or(s.max_value)
                .map(|m| format!(" / max {m:.0}{}", s.unit))
                .unwrap_or_default();
            set_text(row.lbl_value, &format!("{val_str}{thresh}"));

            if s.kind == "Temperature" {
                let ceil = s.crit_value.or(s.max_value).unwrap_or(100.0).max(40.0);
                set_progress_bar_severity(row.bar, (s.value / ceil * 100.0).clamp(0.0, 100.0));
                gtk_widget_set_visible(row.bar, 1);
            } else {
                gtk_widget_set_visible(row.bar, 0);
            }
            gtk_widget_set_visible(row.card, 1);
        } else {
            gtk_widget_set_visible(row.card, 0);
        }
    }
}
