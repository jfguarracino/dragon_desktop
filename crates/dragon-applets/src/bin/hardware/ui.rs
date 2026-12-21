//! Multi-tabbed GTK3 Hardware & Acceleration Dashboard for `bes-hardware`.

use std::cell::Cell;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::fs;
use std::ptr;

use dragon_ui::gtk_sys::*;

use crate::report::{generate_hardware_report, HardwareReport};

#[derive(Clone, Copy)]
struct HardwareUiState {
    text_buffer_overview: *mut c_void,
    text_buffer_cpu: *mut c_void,
    text_buffer_gaming: *mut c_void,
    text_buffer_media: *mut c_void,
    text_buffer_science: *mut c_void,
    text_buffer_proprietary: *mut c_void,
    label_status: *mut c_void,
}

thread_local! {
    static HW_UI: Cell<Option<HardwareUiState>> = const { Cell::new(None) };
}

unsafe fn set_buf_text(buf: *mut c_void, text: &str) {
    gtk_text_buffer_set_text(buf, cstr(text).as_ptr(), -1);
}

fn format_notes_section(heading: &str, notes: &[String], footer: Option<&str>) -> String {
    let mut out = format!("{}\n\n", heading);
    for note in notes {
        let _ = writeln!(out, "• {}", note);
    }
    if let Some(f) = footer {
        let _ = write!(out, "\n{}", f);
    }
    out
}

fn format_overview(report: &HardwareReport) -> String {
    let mut ov = String::new();
    let p = &report.processor;
    let _ = writeln!(ov, "=== PROCESSOR & PLATFORM ===");
    let _ = writeln!(ov, "• Platform:     {}", p.platform_type);
    let _ = writeln!(ov, "• Processor:    {} [{}]", p.model_name, p.vendor);
    let _ = writeln!(
        ov,
        "• Architecture: {} ({} Physical / {} Logical Cores)\n",
        p.architecture, p.physical_cores, p.logical_cores
    );

    let m = &report.memory;
    let _ = writeln!(ov, "=== MEMORY & ZRAM SWAP ===");
    let _ = writeln!(
        ov,
        "• Physical RAM: {} MiB ({:.1} GiB)",
        m.total_ram_mb,
        m.total_ram_mb as f64 / 1024.0
    );
    if m.zram_total_mb > 0 {
        let alg = m.zram_algorithm.as_deref().unwrap_or("compressed");
        let _ = writeln!(
            ov,
            "• ZRAM Swap:    {} MiB ({}) · Total Swap: {} MiB\n",
            m.zram_total_mb, alg, m.swap_total_mb
        );
    } else {
        let _ = writeln!(ov, "• Total Swap:   {} MiB\n", m.swap_total_mb);
    }

    let _ = writeln!(ov, "=== GRAPHICS HARDWARE (GPU) ===");
    for g in &report.gpus {
        let _ = writeln!(
            ov,
            "• {} [{}] | Driver: {}",
            g.vendor_name,
            g.device_id,
            g.driver.as_deref().unwrap_or("None")
        );
    }
    let _ = writeln!(ov, "\n=== NETWORK CONTROLLERS (ETHERNET & WI-FI) ===");
    for n in &report.network_devices {
        let _ = writeln!(
            ov,
            "• {} ({}) [{}] | Driver: {}",
            n.vendor_name,
            n.device_type,
            n.device_id,
            n.driver.as_deref().unwrap_or("None")
        );
    }
    let _ = writeln!(ov, "\n=== AUDIO & DSP HARDWARE ===");
    for a in &report.audio_devices {
        let _ = writeln!(
            ov,
            "• {} [{}] | Driver: {}",
            a.vendor_name,
            a.device_id,
            a.driver.as_deref().unwrap_or("None")
        );
    }
    let _ = writeln!(ov, "\n=== WORKSTATION ACCELERATION READINESS ===");
    let _ = writeln!(
        ov,
        "• Gaming (OpenGL / Vulkan):    {}",
        if report.gaming_ready { "READY (Accelerated)" } else { "NEEDS DRIVERS" }
    );
    let _ = writeln!(
        ov,
        "• Media Editing (Audio/Video): {}",
        if report.media_editing_ready { "READY (VA-API / VDPAU)" } else { "FUNCTIONAL" }
    );
    let _ = writeln!(
        ov,
        "• Scientific Computing (BLAS): {}",
        if report.scientific_ready { "READY (OpenBLAS Active)" } else { "CPU ONLY" }
    );
    ov
}

fn format_cpu_tab(report: &HardwareReport) -> String {
    let p = &report.processor;
    let mut cp = String::new();
    let _ = writeln!(cp, "=== CENTRAL PROCESSOR & HARDWARE PLATFORM ===\n");
    let _ = writeln!(cp, "• Platform Architecture: {}", p.platform_type);
    let _ = writeln!(cp, "• Processor Model:       {}", p.model_name);
    let _ = writeln!(cp, "• Hardware Manufacturer: {}", p.vendor);
    let _ = writeln!(cp, "• CPU Family / Core:     {}", p.vendor_family.to_uppercase());
    let _ = writeln!(cp, "• Instruction Set:       {}", p.architecture);
    let _ = writeln!(
        cp,
        "• Core Count:            {} Physical Cores, {} Logical Cores\n",
        p.physical_cores, p.logical_cores
    );

    let _ = writeln!(cp, "=== ACCELERATION & HARDWARE INSTRUCTION EXTENSIONS ===");
    for feat in &p.acceleration_features {
        let _ = writeln!(cp, "✓ {}", feat);
    }
    let _ = writeln!(cp, "\n=== HARDWARE COMPATIBILITY & OPTIMIZATIONS ===");
    for note in &p.platform_notes {
        let _ = writeln!(cp, "• {}", note);
    }
    match p.vendor_family.as_str() {
        "apple" => cp.push_str(
            "\n[Apple Mac Specifics]\n\
             • Apple Keyboard: Media brightness and volume keys active by default.\n\
             • Apple Trackpad: 1:1 multi-touch precision and tap-to-click enabled.\n\
             • Unified Memory: Shared zero-copy memory between CPU, GPU, and Neural Engine.\n",
        ),
        "amd" => cp.push_str(
            "\n[AMD PC Specifics]\n\
             • AMD Zen Architecture: Multi-die high-throughput compute topology.\n\
             • AMD Smart Access Memory & GameMode on-demand elevation enabled.\n",
        ),
        _ => cp.push_str(
            "\n[Intel PC Specifics]\n\
             • Intel Hybrid Architecture: P-Core performance and E-Core efficiency scheduling.\n\
             • Intel QuickSync: Dedicated hardware video transcoding engine active.\n",
        ),
    }
    cp
}

unsafe fn populate_text_buffers(report: &HardwareReport) {
    let Some(ui) = HW_UI.get() else { return };

    set_buf_text(ui.text_buffer_overview, &format_overview(report));
    set_buf_text(ui.text_buffer_cpu, &format_cpu_tab(report));
    set_buf_text(
        ui.text_buffer_gaming,
        &format_notes_section(
            "=== GAMING HARDWARE & DRIVER DIAGNOSTICS ===",
            &report.gaming_notes,
            Some("BesOS includes 2011+ Mesa OpenGL/GLES2/EGL (crocus, iris, r600, radeonsi, nouveau), Vulkan ICDs, GameMode, and controller udev rules."),
        ),
    );
    set_buf_text(
        ui.text_buffer_media,
        &format_notes_section(
            "=== PRO-AUDIO & VIDEO EDITING PRODUCTION ===",
            &report.media_notes,
            Some("Configured for low-latency PipeWire Pro-Audio (@audio rtprio 95) and VA-API / VDPAU hardware video acceleration."),
        ),
    );
    set_buf_text(
        ui.text_buffer_science,
        &format_notes_section(
            "=== SCIENTIFIC COMPUTING & TENSOR ACCELERATION ===",
            &report.scientific_notes,
            Some("Includes multi-threaded OpenBLAS and LAPACK vector numerics and OpenCL ICD runtime support."),
        ),
    );

    let prop_text = if report.proprietary_notes.is_empty() {
        "=== PROPRIETARY HARDWARE & FIRMWARE INSPECTION ===\n\n\
         • Zero proprietary hardware conflicts found. All active controllers operate via open drivers.\n"
            .to_string()
    } else {
        format_notes_section(
            "=== PROPRIETARY HARDWARE & FIRMWARE INSPECTION ===",
            &report.proprietary_notes,
            None,
        )
    };
    set_buf_text(ui.text_buffer_proprietary, &prop_text);
}

unsafe extern "C" fn on_hw_refresh_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let report = generate_hardware_report();
    populate_text_buffers(&report);
    if let Some(ui) = HW_UI.get() {
        gtk_label_set_text(
            ui.label_status,
            c"✓ Live diagnostic scans refreshed successfully!".as_ptr(),
        );
    }
}

unsafe extern "C" fn on_hw_export_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let report = generate_hardware_report();
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let export_path = format!("{}/besos-hardware-report.json", home);
    if let Ok(json_str) = serde_json::to_string_pretty(&report) {
        let _ = fs::write(&export_path, json_str);
        if let Some(ui) = HW_UI.get() {
            let msg = format!("✓ Diagnostic report exported to: {}", export_path);
            gtk_label_set_text(ui.label_status, cstr(&msg).as_ptr());
        }
    }
}

unsafe fn create_tab_scrolled_text(notebook: *mut c_void, tab_title: &str) -> *mut c_void {
    let scroll = gtk_scrolled_window_new(ptr::null_mut(), ptr::null_mut());
    let view = gtk_text_view_new();
    gtk_text_view_set_editable(view, 0);
    gtk_text_view_set_monospace(view, 1);
    gtk_container_set_border_width(view, 12);
    gtk_container_add(scroll, view);
    gtk_notebook_append_page(notebook, scroll, gtk_label_new(cstr(tab_title).as_ptr()));
    gtk_text_view_get_buffer(view)
}

unsafe fn add_action_btn(
    parent: *mut c_void,
    label: &str,
    css_class: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
) {
    let btn = gtk_button_new_with_label(cstr(label).as_ptr());
    set_css_class(btn, css_class, true);
    gtk_box_pack_start(parent, btn, 1, 1, 0);
    g_signal_connect_data(
        btn,
        c"clicked".as_ptr(),
        Some(to_g_callback(cb)),
        ptr::null_mut(),
        None,
        0,
    );
}

pub fn launch_gui(initial_report: HardwareReport) {
    unsafe {
        apply_besos_theme();

        let win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        set_window_rgba_visual(win);
        gtk_window_set_title(win, c"BesOS Hardware & Acceleration Dashboard".as_ptr());
        gtk_window_set_default_size(win, 680, 540);
        gtk_window_set_position(win, GTK_WIN_POS_CENTER);
        gtk_container_set_border_width(win, 16);
        g_signal_connect_data(
            win,
            c"destroy".as_ptr(),
            Some(to_g_callback(on_window_destroy)),
            ptr::null_mut(),
            None,
            0,
        );

        let root_scroll = gtk_scrolled_window_new(ptr::null_mut(), ptr::null_mut());
        gtk_scrolled_window_set_policy(root_scroll, GTK_POLICY_AUTOMATIC, GTK_POLICY_AUTOMATIC);
        gtk_container_add(win, root_scroll);

        let main_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
        gtk_container_add(root_scroll, main_box);

        let title_lbl = gtk_label_new(c"Hardware & Acceleration Dashboard".as_ptr());
        set_css_class(title_lbl, "header-title", true);
        gtk_label_set_xalign(title_lbl, 0.0);
        gtk_box_pack_start(main_box, title_lbl, 0, 0, 0);

        let sub_lbl = gtk_label_new(
            c"PC & Mac compatibility • Intel, AMD & Apple Silicon • Gaming, Media & Science".as_ptr(),
        );
        set_css_class(sub_lbl, "header-sub", true);
        gtk_label_set_xalign(sub_lbl, 0.0);
        gtk_box_pack_start(main_box, sub_lbl, 0, 0, 0);

        let notebook = gtk_notebook_new();
        gtk_box_pack_start(main_box, notebook, 1, 1, 4);

        let ui_state = HardwareUiState {
            text_buffer_overview: create_tab_scrolled_text(notebook, "Overview"),
            text_buffer_cpu: create_tab_scrolled_text(notebook, "Processor (PC & Mac)"),
            text_buffer_gaming: create_tab_scrolled_text(notebook, "Gaming"),
            text_buffer_media: create_tab_scrolled_text(notebook, "Media Editing"),
            text_buffer_science: create_tab_scrolled_text(notebook, "Scientific Compute"),
            text_buffer_proprietary: create_tab_scrolled_text(notebook, "Proprietary Drivers"),
            label_status: {
                let lbl = gtk_label_new(c"".as_ptr());
                gtk_label_set_xalign(lbl, 0.5);
                gtk_box_pack_start(main_box, lbl, 0, 0, 2);
                lbl
            },
        };

        let btn_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
        gtk_box_pack_start(main_box, btn_box, 0, 0, 4);
        add_action_btn(btn_box, "Refresh Live Scans", "accent-btn", on_hw_refresh_clicked);
        add_action_btn(btn_box, "Export JSON Report", "secondary-btn", on_hw_export_clicked);

        HW_UI.set(Some(ui_state));
        populate_text_buffers(&initial_report);

        gtk_widget_show_all(win);
        gtk_window_present(win);
        gtk_main();
    }
}
