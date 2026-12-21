//! GTK3 signal wiring, polling timers, keyboard shortcuts, and process action callbacks.

use std::ffi::c_void;
use std::rc::Rc;

use dragon_ui::gtk_sys::*;
use dragon_ui::theme_model::BesTheme;

use crate::backend::{
    send_process_signal, set_process_nice, ProcessScope, ProcessSortColumn, SIGCONT, SIGKILL,
    SIGSTOP, SIGTERM,
};

use super::css::build_monitor_css;
use super::graphs_cb::{
    on_draw_cores_graph, on_draw_cpu_graph, on_draw_io_graph, on_draw_mem_graph,
};
use super::refresh::{
    apply_active_tab, apply_scope_styles, apply_sort_headers, refresh_processes_ui,
    refresh_ui_from_snapshot, update_status_right,
};
use super::state::{
    borrow_state, connect_cb, connect_draw_cb, leak_state_ptr, read_entry, MonitorAppState,
    SharedState, PROC_POOL_SIZE,
};

const GDK_KEY_1: u32 = 0x0031;
const GDK_KEY_2: u32 = 0x0032;
const GDK_KEY_3: u32 = 0x0033;
const GDK_KEY_4: u32 = 0x0034;
const GDK_KEY_F_LOWER: u32 = 0x0066;
const GDK_KEY_F_UPPER: u32 = 0x0046;

pub(super) unsafe fn wire_monitor_signals(
    window: *mut c_void,
    combo_rate: *mut c_void,
    state: &SharedState,
) {
    connect_cb(window, "destroy", on_window_destroy, std::ptr::null_mut());
    connect_draw_cb(window, "key-press-event", on_key_press, leak_state_ptr(state));
    connect_cb(combo_rate, "changed", on_rate_changed, leak_state_ptr(state));

    let (
        btn_pause,
        tab_buttons,
        da_cpu,
        da_cores,
        da_mem,
        da_io,
        search_entry,
        scope_buttons,
        sort_pairs,
        proc_btns,
        sig_buttons,
        nice_buttons,
    ) = {
        let st = state.borrow();
        (
            st.btn_pause,
            st.tab_buttons,
            st.da_cpu,
            st.da_cores,
            st.da_mem,
            st.da_io,
            st.search_entry,
            st.scope_buttons,
            [
                (st.col_hdr_name, ProcessSortColumn::Name),
                (st.col_hdr_pid, ProcessSortColumn::Pid),
                (st.col_hdr_cpu, ProcessSortColumn::Cpu),
                (st.col_hdr_mem, ProcessSortColumn::Memory),
                (st.col_hdr_threads, ProcessSortColumn::Threads),
            ],
            st.proc_rows.iter().map(|r| r.button).collect::<Vec<_>>(),
            [
                (st.btn_end_proc, SIGTERM),
                (st.btn_kill_proc, SIGKILL),
                (st.btn_pause_proc, 0),
            ],
            [
                (st.btn_nice_high, -5),
                (st.btn_nice_norm, 0),
                (st.btn_nice_low, 10),
            ],
        )
    };

    connect_cb(btn_pause, "clicked", on_pause_clicked, leak_state_ptr(state));
    connect_cb(search_entry, "changed", on_search_changed, leak_state_ptr(state));

    for (da, cb) in [
        (da_cpu, on_draw_cpu_graph as unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> gboolean),
        (da_cores, on_draw_cores_graph),
        (da_mem, on_draw_mem_graph),
        (da_io, on_draw_io_graph),
    ] {
        connect_draw_cb(da, "draw", cb, leak_state_ptr(state));
    }

    for (idx, btn) in tab_buttons.into_iter().enumerate() {
        let ctx = Box::into_raw(Box::new((Rc::clone(state), idx))) as *mut c_void;
        connect_cb(btn, "clicked", on_tab_clicked, ctx);
    }
    for (idx, btn) in scope_buttons.into_iter().enumerate() {
        let ctx = Box::into_raw(Box::new((Rc::clone(state), idx))) as *mut c_void;
        connect_cb(btn, "clicked", on_scope_clicked, ctx);
    }
    for (btn, col) in sort_pairs {
        let ctx = Box::into_raw(Box::new((Rc::clone(state), col))) as *mut c_void;
        connect_cb(btn, "clicked", on_sort_clicked, ctx);
    }
    for (row_idx, btn) in proc_btns.into_iter().take(PROC_POOL_SIZE).enumerate() {
        let ctx = Box::into_raw(Box::new((Rc::clone(state), row_idx))) as *mut c_void;
        connect_cb(btn, "clicked", on_proc_row_clicked, ctx);
    }
    for (btn, sig) in sig_buttons {
        let ctx = Box::into_raw(Box::new((Rc::clone(state), sig))) as *mut c_void;
        connect_cb(btn, "clicked", on_proc_signal_clicked, ctx);
    }
    for (btn, nice_val) in nice_buttons {
        let ctx = Box::into_raw(Box::new((Rc::clone(state), nice_val))) as *mut c_void;
        connect_cb(btn, "clicked", on_proc_nice_clicked, ctx);
    }

    register_live_theme_hook(on_live_theme_changed, leak_state_ptr(state));
}

pub(super) unsafe fn on_live_theme_changed(theme: &BesTheme, user_data: *mut c_void) {
    let state = borrow_state(user_data);
    apply_css_for_screen(&build_monitor_css(theme));
    let mut st = state.borrow_mut();
    st.theme = theme.clone();
    for da in [st.da_cpu, st.da_cores, st.da_mem, st.da_io] {
        gtk_widget_queue_draw(da);
    }
}

pub(super) unsafe extern "C" fn on_warmup_sample_tick(data: *mut c_void) -> gboolean {
    let state = borrow_state(data);
    let interval_ms = {
        let mut st = state.borrow_mut();
        st.latest = st.sampler.sample();
        refresh_ui_from_snapshot(&mut st);
        st.interval_ms
    };
    schedule_poll_timer(&state, interval_ms);
    0
}

unsafe fn schedule_poll_timer(state: &SharedState, interval_ms: u32) {
    let mut st = state.borrow_mut();
    if st.timer_id != 0 {
        g_source_remove(st.timer_id);
        st.timer_id = 0;
    }
    st.interval_ms = interval_ms;
    st.timer_id = g_timeout_add(interval_ms, Some(on_poll_tick), leak_state_ptr(state));
    update_status_right(&st);
}

unsafe extern "C" fn on_poll_tick(data: *mut c_void) -> gboolean {
    let state = borrow_state(data);
    let mut st = state.borrow_mut();
    if !st.paused {
        st.latest = st.sampler.sample();
        refresh_ui_from_snapshot(&mut st);
    }
    1
}

unsafe extern "C" fn on_tab_clicked(_btn: *mut c_void, data: *mut c_void) {
    let &(ref state, tab_idx) = &*(data as *const (SharedState, usize));
    let mut st = state.borrow_mut();
    st.active_tab = tab_idx.min(3);
    apply_active_tab(&mut st);
    refresh_ui_from_snapshot(&mut st);
}

unsafe extern "C" fn on_rate_changed(combo: *mut c_void, data: *mut c_void) {
    let state = borrow_state(data);
    let ms = match gtk_combo_box_get_active(combo) {
        0 => 500,
        2 => 2000,
        _ => 1000,
    };
    schedule_poll_timer(&state, ms);
}

unsafe extern "C" fn on_pause_clicked(_btn: *mut c_void, data: *mut c_void) {
    let state = borrow_state(data);
    let mut st = state.borrow_mut();
    toggle_pause(&mut st);
}

unsafe fn toggle_pause(st: &mut MonitorAppState) {
    st.paused = !st.paused;
    gtk_button_set_label(st.btn_pause, cstr(if st.paused { "Resume" } else { "Pause" }).as_ptr());
    set_css_class(st.btn_pause, "mon-btn-active", st.paused);
    set_css_class(st.btn_pause, "mon-btn", !st.paused);
    update_status_right(st);
}

unsafe extern "C" fn on_key_press(
    _widget: *mut c_void,
    event_ptr: *mut c_void,
    data: *mut c_void,
) -> gboolean {
    if event_ptr.is_null() {
        return 0;
    }
    let ev = &*(event_ptr as *const GdkEventKey);
    let ctrl = (ev.state & GDK_CONTROL_MASK) != 0;
    let state = borrow_state(data);
    let mut st = state.borrow_mut();

    if ctrl {
        let target_tab = match ev.keyval {
            GDK_KEY_1 => Some(0),
            GDK_KEY_2 => Some(1),
            GDK_KEY_3 => Some(2),
            GDK_KEY_4 => Some(3),
            GDK_KEY_F_LOWER | GDK_KEY_F_UPPER => {
                st.active_tab = 1;
                apply_active_tab(&mut st);
                refresh_ui_from_snapshot(&mut st);
                gtk_widget_grab_focus(st.search_entry);
                return 1;
            }
            _ => None,
        };
        if let Some(tab) = target_tab {
            st.active_tab = tab;
            apply_active_tab(&mut st);
            refresh_ui_from_snapshot(&mut st);
            return 1;
        }
    } else if ev.keyval == GDK_KEY_SPACE && gtk_widget_has_focus(st.search_entry) == 0 {
        toggle_pause(&mut st);
        return 1;
    } else if ev.keyval == GDK_KEY_ESCAPE {
        if !st.search_query.is_empty() {
            gtk_entry_set_text(st.search_entry, cstr("").as_ptr());
            st.search_query.clear();
            refresh_processes_ui(&mut st);
            return 1;
        }
        if st.selected_pid.is_some() {
            st.selected_pid = None;
            st.action_feedback.clear();
            refresh_processes_ui(&mut st);
            return 1;
        }
    }
    0
}

unsafe extern "C" fn on_search_changed(entry: *mut c_void, data: *mut c_void) {
    let state = borrow_state(data);
    let mut st = state.borrow_mut();
    st.search_query = read_entry(entry);
    refresh_processes_ui(&mut st);
}

unsafe extern "C" fn on_scope_clicked(_btn: *mut c_void, data: *mut c_void) {
    let &(ref state, idx) = &*(data as *const (SharedState, usize));
    let mut st = state.borrow_mut();
    st.scope = match idx {
        1 => ProcessScope::Mine,
        2 => ProcessScope::Active,
        _ => ProcessScope::All,
    };
    apply_scope_styles(&st);
    refresh_processes_ui(&mut st);
}

unsafe extern "C" fn on_sort_clicked(_btn: *mut c_void, data: *mut c_void) {
    let &(ref state, col) = &*(data as *const (SharedState, ProcessSortColumn));
    let mut st = state.borrow_mut();
    if st.sort_col == col {
        st.sort_desc = !st.sort_desc;
    } else {
        st.sort_col = col;
        st.sort_desc = !matches!(col, ProcessSortColumn::Name | ProcessSortColumn::Pid);
    }
    apply_sort_headers(&st);
    refresh_processes_ui(&mut st);
}

unsafe extern "C" fn on_proc_row_clicked(_btn: *mut c_void, data: *mut c_void) {
    let &(ref state, row_idx) = &*(data as *const (SharedState, usize));
    let mut st = state.borrow_mut();
    let pid = st.row_pids.get(row_idx).copied().unwrap_or(0);
    if pid > 0 {
        st.selected_pid = Some(pid);
        st.action_feedback.clear();
        refresh_processes_ui(&mut st);
    }
}

unsafe extern "C" fn on_proc_signal_clicked(_btn: *mut c_void, data: *mut c_void) {
    let &(ref state, sig_req) = &*(data as *const (SharedState, i32));
    let mut st = state.borrow_mut();
    let Some(pid) = st.selected_pid else {
        return;
    };
    let effective_sig = if sig_req == 0 {
        let is_paused = st
            .latest
            .processes
            .iter()
            .find(|p| p.pid == pid)
            .is_some_and(|p| p.state.starts_with('T') || p.state.starts_with('t'));
        if is_paused { SIGCONT } else { SIGSTOP }
    } else {
        sig_req
    };
    st.action_feedback = match send_process_signal(pid, effective_sig) {
        Ok(msg) | Err(msg) => msg,
    };
    st.latest = st.sampler.sample();
    refresh_ui_from_snapshot(&mut st);
}

unsafe extern "C" fn on_proc_nice_clicked(_btn: *mut c_void, data: *mut c_void) {
    let &(ref state, nice_val) = &*(data as *const (SharedState, i32));
    let mut st = state.borrow_mut();
    let Some(pid) = st.selected_pid else {
        return;
    };
    let renice_bin = st.sampler.backend_status().renice_path.clone();
    st.action_feedback = match set_process_nice(pid, nice_val, renice_bin.as_deref()) {
        Ok(msg) | Err(msg) => msg,
    };
    st.latest = st.sampler.sample();
    refresh_ui_from_snapshot(&mut st);
}
