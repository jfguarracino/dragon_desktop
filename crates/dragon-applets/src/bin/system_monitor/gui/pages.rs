//! GTK3 page builders for Resources, Processes, File Systems, and Network & Sensors tabs.

use std::ffi::c_void;

use dragon_ui::gtk_sys::*;

use super::state::{
    make_button, make_label, FsRowWidgets, NetRowWidgets, ProcRowWidgets, SensorRowWidgets,
    FS_POOL_SIZE, NET_POOL_SIZE, PROC_POOL_SIZE, SENSOR_POOL_SIZE,
};

pub(super) struct ResourcesPageWidgets {
    pub page: *mut c_void,
    pub kpi_cpu_val: *mut c_void,
    pub kpi_cpu_sub: *mut c_void,
    pub kpi_cpu_bar: *mut c_void,
    pub kpi_mem_val: *mut c_void,
    pub kpi_mem_sub: *mut c_void,
    pub kpi_mem_bar: *mut c_void,
    pub kpi_swap_val: *mut c_void,
    pub kpi_swap_sub: *mut c_void,
    pub kpi_swap_bar: *mut c_void,
    pub kpi_io_val: *mut c_void,
    pub kpi_io_sub: *mut c_void,
    pub da_cpu: *mut c_void,
    pub da_cores: *mut c_void,
    pub da_mem: *mut c_void,
    pub da_io: *mut c_void,
}

pub(super) struct ProcessesPageWidgets {
    pub page: *mut c_void,
    pub search_entry: *mut c_void,
    pub scope_buttons: [*mut c_void; 3],
    pub lbl_proc_summary: *mut c_void,
    pub col_hdr_name: *mut c_void,
    pub col_hdr_pid: *mut c_void,
    pub col_hdr_cpu: *mut c_void,
    pub col_hdr_mem: *mut c_void,
    pub col_hdr_threads: *mut c_void,
    pub proc_rows: Vec<ProcRowWidgets>,
    pub lbl_selected_proc: *mut c_void,
    pub btn_end_proc: *mut c_void,
    pub btn_kill_proc: *mut c_void,
    pub btn_pause_proc: *mut c_void,
    pub btn_nice_high: *mut c_void,
    pub btn_nice_norm: *mut c_void,
    pub btn_nice_low: *mut c_void,
}

pub(super) struct FilesystemsPageWidgets {
    pub page: *mut c_void,
    pub lbl_disk_summary: *mut c_void,
    pub fs_rows: Vec<FsRowWidgets>,
}

pub(super) struct NetworkPageWidgets {
    pub page: *mut c_void,
    pub lbl_socket_summary: *mut c_void,
    pub net_rows: Vec<NetRowWidgets>,
    pub lbl_sensor_empty: *mut c_void,
    pub sensor_rows: Vec<SensorRowWidgets>,
}

unsafe fn build_kpi_card(
    title: &str,
    with_bar: bool,
) -> (*mut c_void, *mut c_void, *mut c_void, *mut c_void) {
    let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
    set_css_class(card, "mon-kpi-card", true);
    gtk_widget_set_hexpand(card, 1);

    let lt = make_label(title, "mon-kpi-title", Some(0.0));
    gtk_label_set_ellipsize(lt, PANGO_ELLIPSIZE_END);
    gtk_box_pack_start(card, lt, 0, 0, 0);

    let lv = make_label("--", "mon-kpi-value", Some(0.0));
    gtk_label_set_ellipsize(lv, PANGO_ELLIPSIZE_END);
    gtk_box_pack_start(card, lv, 0, 0, 0);

    let bar = if with_bar {
        let pb = gtk_progress_bar_new();
        set_css_class(pb, "mon-bar", true);
        gtk_box_pack_start(card, pb, 0, 0, 2);
        pb
    } else {
        std::ptr::null_mut()
    };

    let ls = make_label("...", "mon-kpi-sub", Some(0.0));
    gtk_label_set_ellipsize(ls, PANGO_ELLIPSIZE_END);
    gtk_box_pack_start(card, ls, 0, 0, 0);

    (card, lv, ls, bar)
}

unsafe fn make_drawing_area(w: i32, h: i32, vexpand: bool) -> *mut c_void {
    let da = gtk_drawing_area_new();
    gtk_widget_set_size_request(da, w, h);
    gtk_widget_set_hexpand(da, 1);
    if vexpand {
        gtk_widget_set_vexpand(da, 1);
    }
    da
}

pub(super) unsafe fn build_resources_page(
    content_box: *mut c_void,
    core_count: usize,
) -> ResourcesPageWidgets {
    let page = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    gtk_box_pack_start(content_box, page, 1, 1, 0);

    let kpi_grid = gtk_grid_new();
    gtk_grid_set_column_spacing(kpi_grid, 10);
    gtk_grid_set_column_homogeneous(kpi_grid, 1);

    let (card_cpu, kpi_cpu_val, kpi_cpu_sub, kpi_cpu_bar) = build_kpi_card("CPU USAGE", true);
    let (card_mem, kpi_mem_val, kpi_mem_sub, kpi_mem_bar) = build_kpi_card("MEMORY", true);
    let (card_swap, kpi_swap_val, kpi_swap_sub, kpi_swap_bar) = build_kpi_card("SWAP / ZRAM", true);
    let (card_io, kpi_io_val, kpi_io_sub, _) = build_kpi_card("NETWORK & DISK I/O", false);

    for (col, card) in [card_cpu, card_mem, card_swap, card_io].into_iter().enumerate() {
        gtk_grid_attach(kpi_grid, card, col as i32, 0, 1, 1);
    }
    gtk_box_pack_start(page, kpi_grid, 0, 0, 0);

    let da_cpu = make_drawing_area(220, 128, true);
    gtk_box_pack_start(page, da_cpu, 1, 1, 0);

    let cores_h = if core_count > 4 { 82 } else { 58 };
    let da_cores = make_drawing_area(220, cores_h, false);
    gtk_box_pack_start(page, da_cores, 0, 0, 0);

    let bottom_graphs = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    let da_mem = make_drawing_area(140, 134, true);
    let da_io = make_drawing_area(140, 134, true);
    gtk_box_pack_start(bottom_graphs, da_mem, 1, 1, 0);
    gtk_box_pack_start(bottom_graphs, da_io, 1, 1, 0);
    gtk_box_pack_start(page, bottom_graphs, 1, 1, 0);

    ResourcesPageWidgets {
        page,
        kpi_cpu_val,
        kpi_cpu_sub,
        kpi_cpu_bar,
        kpi_mem_val,
        kpi_mem_sub,
        kpi_mem_bar,
        kpi_swap_val,
        kpi_swap_sub,
        kpi_swap_bar,
        kpi_io_val,
        kpi_io_sub,
        da_cpu,
        da_cores,
        da_mem,
        da_io,
    }
}

pub(super) unsafe fn build_processes_page(content_box: *mut c_void) -> ProcessesPageWidgets {
    let page = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
    gtk_box_pack_start(content_box, page, 1, 1, 0);

    let proc_toolbar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    set_css_class(proc_toolbar, "mon-toolbar", true);

    let search_entry = gtk_entry_new();
    gtk_entry_set_placeholder_text(
        search_entry,
        cstr("Search processes by name, PID, user, or command... (Ctrl+F)").as_ptr(),
    );
    gtk_widget_set_hexpand(search_entry, 1);
    gtk_box_pack_start(proc_toolbar, search_entry, 1, 1, 0);

    let mut scope_buttons = [std::ptr::null_mut(); 3];
    for (i, lbl) in ["All", "Mine", "Active"].iter().enumerate() {
        let b = make_button(lbl, "mon-btn");
        gtk_box_pack_start(proc_toolbar, b, 0, 0, 0);
        scope_buttons[i] = b;
    }

    let lbl_proc_summary = make_label("0 processes", "mon-badge", None);
    gtk_box_pack_end(proc_toolbar, lbl_proc_summary, 0, 0, 0);
    gtk_box_pack_start(page, proc_toolbar, 0, 0, 0);

    let proc_table_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    let col_hdr_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    set_css_class(col_hdr_row, "mon-proc-header", true);

    let make_col_btn = |text: &str, width: i32, expand: bool| -> *mut c_void {
        let b = make_button(text, "mon-col-hdr");
        gtk_button_set_relief(b, 2);
        if width > 0 {
            gtk_widget_set_size_request(b, width, -1);
        }
        gtk_box_pack_start(col_hdr_row, b, i32::from(expand), i32::from(expand), 0);
        b
    };
    let make_col_static = |text: &str, width: i32| -> *mut c_void {
        let l = make_label(text, "mon-col-hdr", Some(0.0));
        gtk_widget_set_size_request(l, width, -1);
        gtk_box_pack_start(col_hdr_row, l, 0, 0, 0);
        l
    };

    let col_hdr_name = make_col_btn("Process", 140, true);
    let col_hdr_pid = make_col_btn("PID", 60, false);
    let _col_user = make_col_static("User", 74);
    let _col_state = make_col_static("State", 66);
    let col_hdr_cpu = make_col_btn("CPU % ▼", 70, false);
    let col_hdr_mem = make_col_btn("Memory", 82, false);
    let col_hdr_threads = make_col_btn("Threads", 60, false);
    let _col_nice = make_col_static("Nice", 44);
    gtk_box_pack_start(proc_table_box, col_hdr_row, 0, 0, 0);

    let proc_scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
    gtk_scrolled_window_set_policy(proc_scroll, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    gtk_widget_set_size_request(proc_scroll, -1, 220);
    set_css_class(proc_scroll, "mon-proc-list-frame", true);
    let proc_rows_vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    gtk_container_add(proc_scroll, proc_rows_vbox);
    gtk_box_pack_start(proc_table_box, proc_scroll, 1, 1, 0);

    let proc_hscroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
    gtk_scrolled_window_set_policy(proc_hscroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_NEVER);
    gtk_container_add(proc_hscroll, proc_table_box);
    gtk_box_pack_start(page, proc_hscroll, 1, 1, 0);

    // Pre-allocate reusable pooled process rows (zero widget churn across live ticks).
    let mut proc_rows = Vec::with_capacity(PROC_POOL_SIZE);
    for idx in 0..PROC_POOL_SIZE {
        let btn = gtk_button_new();
        gtk_button_set_relief(btn, 2);
        set_css_class(btn, "mon-proc-row", true);
        if idx % 2 == 1 {
            set_css_class(btn, "mon-proc-row-alt", true);
        }
        let hbox = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
        gtk_container_add(btn, hbox);

        let make_cell = |width: i32, xalign: f32, class: &str, expand: bool| -> *mut c_void {
            let l = make_label("", class, Some(xalign));
            gtk_label_set_ellipsize(l, PANGO_ELLIPSIZE_END);
            if width > 0 {
                gtk_widget_set_size_request(l, width, -1);
            }
            gtk_box_pack_start(hbox, l, i32::from(expand), i32::from(expand), 0);
            l
        };

        proc_rows.push(ProcRowWidgets {
            button: btn,
            lbl_name: make_cell(140, 0.0, "mon-proc-name", true),
            lbl_pid: make_cell(60, 1.0, "mon-mono", false),
            lbl_user: make_cell(74, 0.0, "mon-muted", false),
            lbl_state: make_cell(66, 0.0, "mon-muted", false),
            lbl_cpu: make_cell(70, 1.0, "mon-mono", false),
            lbl_mem: make_cell(82, 1.0, "mon-mono", false),
            lbl_threads: make_cell(60, 1.0, "mon-mono", false),
            lbl_nice: make_cell(44, 1.0, "mon-mono", false),
        });
        gtk_box_pack_start(proc_rows_vbox, btn, 0, 0, 0);
    }

    let action_bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    set_css_class(action_bar, "mon-action-bar", true);

    let lbl_selected_proc = make_label(
        "Select a process row to end, pause, or change priority",
        "mon-muted",
        Some(0.0),
    );
    gtk_label_set_ellipsize(lbl_selected_proc, PANGO_ELLIPSIZE_END);
    gtk_box_pack_start(action_bar, lbl_selected_proc, 1, 1, 0);

    let btn_nice_high = make_button("Nice -5", "mon-btn");
    let btn_nice_norm = make_button("Nice 0", "mon-btn");
    let btn_nice_low = make_button("Nice +10", "mon-btn");
    let btn_pause_proc = make_button("Pause", "mon-btn");
    let btn_end_proc = make_button("End Process", "mon-btn-warn");
    let btn_kill_proc = make_button("Force Kill", "mon-btn-danger");

    for b in [
        btn_nice_high,
        btn_nice_norm,
        btn_nice_low,
        btn_pause_proc,
        btn_end_proc,
        btn_kill_proc,
    ] {
        gtk_widget_set_sensitive(b, 0);
        gtk_box_pack_start(action_bar, b, 0, 0, 0);
    }
    let action_hscroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
    gtk_scrolled_window_set_policy(action_hscroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_NEVER);
    gtk_container_add(action_hscroll, action_bar);
    gtk_box_pack_start(page, action_hscroll, 0, 0, 0);

    ProcessesPageWidgets {
        page,
        search_entry,
        scope_buttons,
        lbl_proc_summary,
        col_hdr_name,
        col_hdr_pid,
        col_hdr_cpu,
        col_hdr_mem,
        col_hdr_threads,
        proc_rows,
        lbl_selected_proc,
        btn_end_proc,
        btn_kill_proc,
        btn_pause_proc,
        btn_nice_high,
        btn_nice_norm,
        btn_nice_low,
    }
}

unsafe fn make_section_header(title: &str, badge_text: Option<&str>) -> (*mut c_void, *mut c_void) {
    let hdr = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    set_css_class(hdr, "mon-section-heading", true);
    let lbl = make_label(title, "mon-section-title", Some(0.0));
    gtk_label_set_ellipsize(lbl, PANGO_ELLIPSIZE_END);
    gtk_box_pack_start(hdr, lbl, 1, 1, 0);
    let badge = if let Some(txt) = badge_text {
        let b = make_label(txt, "mon-badge-accent", None);
        gtk_box_pack_end(hdr, b, 0, 0, 0);
        b
    } else {
        std::ptr::null_mut()
    };
    (hdr, badge)
}

pub(super) unsafe fn build_filesystems_page(content_box: *mut c_void) -> FilesystemsPageWidgets {
    let page = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    gtk_box_pack_start(content_box, page, 1, 1, 0);

    let (disk_hdr, lbl_disk_summary) = make_section_header(
        "Mounted File Systems & Disk Throughput",
        Some("Disk Read 0 B/s · Write 0 B/s"),
    );
    gtk_box_pack_start(page, disk_hdr, 0, 0, 0);

    let fs_scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
    gtk_scrolled_window_set_policy(fs_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
    let fs_vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);
    gtk_container_add(fs_scroll, fs_vbox);
    gtk_box_pack_start(page, fs_scroll, 1, 1, 0);

    let mut fs_rows = Vec::with_capacity(FS_POOL_SIZE);
    for _ in 0..FS_POOL_SIZE {
        let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 5);
        set_css_class(card, "mon-section-card", true);
        let top = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);

        let lbl_target = make_label("", "mon-proc-name", Some(0.0));
        let lbl_badge = make_label("", "mon-badge", None);
        let lbl_meta = make_label("", "mon-muted", Some(0.0));
        gtk_label_set_ellipsize(lbl_meta, PANGO_ELLIPSIZE_END);
        let lbl_usage = make_label("", "mon-mono", Some(1.0));

        gtk_box_pack_start(top, lbl_target, 0, 0, 0);
        gtk_box_pack_start(top, lbl_badge, 0, 0, 0);
        gtk_box_pack_start(top, lbl_meta, 1, 1, 0);
        gtk_box_pack_end(top, lbl_usage, 0, 0, 0);
        gtk_box_pack_start(card, top, 0, 0, 0);

        let bar = gtk_progress_bar_new();
        set_css_class(bar, "mon-bar", true);
        gtk_box_pack_start(card, bar, 0, 0, 0);
        gtk_box_pack_start(fs_vbox, card, 0, 0, 0);

        fs_rows.push(FsRowWidgets {
            card,
            lbl_target,
            lbl_badge,
            lbl_meta,
            lbl_usage,
            bar,
        });
    }

    FilesystemsPageWidgets {
        page,
        lbl_disk_summary,
        fs_rows,
    }
}

pub(super) unsafe fn build_network_page(content_box: *mut c_void) -> NetworkPageWidgets {
    let page = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    gtk_box_pack_start(content_box, page, 1, 1, 0);

    let ns_scroll = gtk_scrolled_window_new(std::ptr::null_mut(), std::ptr::null_mut());
    gtk_scrolled_window_set_policy(ns_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
    let ns_vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    gtk_container_add(ns_scroll, ns_vbox);
    gtk_box_pack_start(page, ns_scroll, 1, 1, 0);

    let (net_hdr, lbl_socket_summary) = make_section_header(
        "Network Interfaces & Active Sockets (Debian iproute2)",
        Some("TCP 0 est · 0 listen · UDP 0"),
    );
    gtk_box_pack_start(ns_vbox, net_hdr, 0, 0, 0);

    let mut net_rows = Vec::with_capacity(NET_POOL_SIZE);
    for _ in 0..NET_POOL_SIZE {
        let card = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        set_css_class(card, "mon-section-card", true);

        let lbl_name = make_label("", "mon-proc-name", Some(0.0));
        gtk_widget_set_size_request(lbl_name, 140, -1);
        let lbl_state = make_label("", "mon-badge", None);
        let lbl_ip = make_label("", "mon-mono", Some(0.0));
        let lbl_rates = make_label("", "mon-mono", Some(1.0));
        let lbl_totals = make_label("", "mon-muted", Some(1.0));

        gtk_box_pack_start(card, lbl_name, 0, 0, 0);
        gtk_box_pack_start(card, lbl_state, 0, 0, 0);
        gtk_box_pack_start(card, lbl_ip, 1, 1, 0);
        gtk_box_pack_start(card, lbl_rates, 0, 0, 0);
        gtk_box_pack_end(card, lbl_totals, 0, 0, 0);
        gtk_box_pack_start(ns_vbox, card, 0, 0, 0);

        net_rows.push(NetRowWidgets {
            card,
            lbl_name,
            lbl_state,
            lbl_ip,
            lbl_rates,
            lbl_totals,
        });
    }

    let (sens_hdr, _) =
        make_section_header("Hardware Temperatures, Fans & Voltages (Debian lm-sensors)", None);
    gtk_box_pack_start(ns_vbox, sens_hdr, 0, 0, 0);

    let lbl_sensor_empty = make_label(
        "No physical thermal or fan sensors exposed on this machine (common in virtual machines). Real laptops and desktops automatically display CPU, GPU, NVMe, and fan readings via Debian lm-sensors.",
        "mon-section-card",
        Some(0.0),
    );
    gtk_label_set_line_wrap(lbl_sensor_empty, 1);
    set_css_class(lbl_sensor_empty, "mon-muted", true);
    gtk_box_pack_start(ns_vbox, lbl_sensor_empty, 0, 0, 0);

    let mut sensor_rows = Vec::with_capacity(SENSOR_POOL_SIZE);
    for _ in 0..SENSOR_POOL_SIZE {
        let card = gtk_box_new(GTK_ORIENTATION_VERTICAL, 4);
        set_css_class(card, "mon-section-card", true);
        let top = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);

        let lbl_title = make_label("", "mon-proc-name", Some(0.0));
        let lbl_chip = make_label("", "mon-muted", Some(0.0));
        let lbl_value = make_label("", "mon-mono", Some(1.0));

        gtk_box_pack_start(top, lbl_title, 0, 0, 0);
        gtk_box_pack_start(top, lbl_chip, 1, 1, 0);
        gtk_box_pack_end(top, lbl_value, 0, 0, 0);
        gtk_box_pack_start(card, top, 0, 0, 0);

        let bar = gtk_progress_bar_new();
        set_css_class(bar, "mon-bar", true);
        gtk_box_pack_start(card, bar, 0, 0, 0);
        gtk_box_pack_start(ns_vbox, card, 0, 0, 0);

        sensor_rows.push(SensorRowWidgets {
            card,
            lbl_title,
            lbl_chip,
            lbl_value,
            bar,
        });
    }

    NetworkPageWidgets {
        page,
        lbl_socket_summary,
        net_rows,
        lbl_sensor_empty,
        sensor_rows,
    }
}
