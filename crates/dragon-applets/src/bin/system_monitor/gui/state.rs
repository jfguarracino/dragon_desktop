//! Shared GUI state structs, pooled row references, and GTK widget/signal helpers.

use std::cell::RefCell;
use std::ffi::{c_void, CStr};
use std::rc::Rc;

use dragon_ui::gtk_sys::*;
use dragon_ui::theme_model::BesTheme;

use crate::backend::{MonitorSampler, MonitorSnapshot, ProcessScope, ProcessSortColumn};

pub(super) const PROC_POOL_SIZE: usize = 100;
pub(super) const FS_POOL_SIZE: usize = 24;
pub(super) const NET_POOL_SIZE: usize = 16;
pub(super) const SENSOR_POOL_SIZE: usize = 24;

pub(super) struct ProcRowWidgets {
    pub button: *mut c_void,
    pub lbl_name: *mut c_void,
    pub lbl_pid: *mut c_void,
    pub lbl_user: *mut c_void,
    pub lbl_state: *mut c_void,
    pub lbl_cpu: *mut c_void,
    pub lbl_mem: *mut c_void,
    pub lbl_threads: *mut c_void,
    pub lbl_nice: *mut c_void,
}

pub(super) struct FsRowWidgets {
    pub card: *mut c_void,
    pub lbl_target: *mut c_void,
    pub lbl_badge: *mut c_void,
    pub lbl_meta: *mut c_void,
    pub lbl_usage: *mut c_void,
    pub bar: *mut c_void,
}

pub(super) struct NetRowWidgets {
    pub card: *mut c_void,
    pub lbl_name: *mut c_void,
    pub lbl_state: *mut c_void,
    pub lbl_ip: *mut c_void,
    pub lbl_rates: *mut c_void,
    pub lbl_totals: *mut c_void,
}

pub(super) struct SensorRowWidgets {
    pub card: *mut c_void,
    pub lbl_title: *mut c_void,
    pub lbl_chip: *mut c_void,
    pub lbl_value: *mut c_void,
    pub bar: *mut c_void,
}

pub(super) struct MonitorAppState {
    pub sampler: MonitorSampler,
    pub latest: MonitorSnapshot,
    pub theme: BesTheme,
    pub current_user: String,
    pub active_tab: usize,
    pub paused: bool,
    pub interval_ms: u32,
    pub timer_id: u32,

    pub search_query: String,
    pub scope: ProcessScope,
    pub sort_col: ProcessSortColumn,
    pub sort_desc: bool,
    pub selected_pid: Option<u32>,
    pub row_pids: Vec<u32>,
    pub action_feedback: String,

    pub header_bar: *mut c_void,
    pub btn_pause: *mut c_void,
    pub tab_buttons: [*mut c_void; 4],
    pub tab_pages: [*mut c_void; 4],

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

    pub lbl_disk_summary: *mut c_void,
    pub fs_rows: Vec<FsRowWidgets>,

    pub lbl_socket_summary: *mut c_void,
    pub net_rows: Vec<NetRowWidgets>,
    pub lbl_sensor_empty: *mut c_void,
    pub sensor_rows: Vec<SensorRowWidgets>,

    pub lbl_status_right: *mut c_void,
}

pub(super) type SharedState = Rc<RefCell<MonitorAppState>>;

pub(super) fn leak_state_ptr(rc: &SharedState) -> *mut c_void {
    Rc::into_raw(Rc::clone(rc)) as *mut c_void
}

pub(super) unsafe fn borrow_state(data: *mut c_void) -> SharedState {
    let raw = data as *const RefCell<MonitorAppState>;
    Rc::increment_strong_count(raw);
    Rc::from_raw(raw)
}

pub(super) unsafe fn set_text(label: *mut c_void, text: &str) {
    if !label.is_null() {
        gtk_label_set_text(label, cstr(text).as_ptr());
    }
}

pub(super) unsafe fn read_entry(entry: *mut c_void) -> String {
    if entry.is_null() {
        return String::new();
    }
    let ptr = gtk_entry_get_text(entry);
    if ptr.is_null() {
        String::new()
    } else {
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    }
}

pub(super) unsafe fn make_label(text: &str, css_class: &str, xalign: Option<f32>) -> *mut c_void {
    let l = gtk_label_new(cstr(text).as_ptr());
    if let Some(a) = xalign {
        gtk_label_set_xalign(l, a);
    }
    set_css_class(l, css_class, true);
    l
}

pub(super) unsafe fn make_button(label: &str, css_class: &str) -> *mut c_void {
    let b = gtk_button_new_with_label(cstr(label).as_ptr());
    set_css_class(b, css_class, true);
    b
}

pub(super) unsafe fn connect_cb(
    widget: *mut c_void,
    signal: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
    data: *mut c_void,
) {
    g_signal_connect_data(
        widget,
        cstr(signal).as_ptr(),
        Some(to_g_callback(cb)),
        data,
        None,
        0,
    );
}

pub(super) unsafe fn connect_draw_cb(
    widget: *mut c_void,
    signal: &str,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> gboolean,
    data: *mut c_void,
) {
    g_signal_connect_data(
        widget,
        cstr(signal).as_ptr(),
        Some(to_g_callback_draw(cb)),
        data,
        None,
        0,
    );
}
