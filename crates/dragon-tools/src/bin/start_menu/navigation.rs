//! Keyboard navigation, search filtering, and click/launch callbacks for `bes-start-menu`.

use std::ffi::{c_void, CStr};
use std::process::Command;

use dragon_ui::gtk_sys::*;
use dragon_ui::power_ui::{spawn_lock_screen, spawn_power_window};
use dragon_common::menu_catalog::{MenuAppEntry, MenuCategory};

use crate::content::rebuild_content_pane;
use crate::state::{
    cleanup_pid_file, quit_launcher, step_entry_grid_selection, try_with_launcher_mut,
    with_launcher, LauncherFocusPane, LauncherState,
};

const GDK_KEY_TAB: u32 = 0xff09;
const GDK_KEY_ISO_LEFT_TAB: u32 = 0xfe20;
const GDK_KEY_RETURN: u32 = 0xff0d;
const GDK_KEY_KP_ENTER: u32 = 0xff8d;
const GDK_KEY_HOME: u32 = 0xff50;
const GDK_KEY_LEFT: u32 = 0xff51;
const GDK_KEY_UP: u32 = 0xff52;
const GDK_KEY_RIGHT: u32 = 0xff53;
const GDK_KEY_DOWN: u32 = 0xff54;
const GDK_KEY_END: u32 = 0xff57;
const GDK_KEY_KP_HOME: u32 = 0xff95;
const GDK_KEY_KP_LEFT: u32 = 0xff96;
const GDK_KEY_KP_UP: u32 = 0xff97;
const GDK_KEY_KP_RIGHT: u32 = 0xff98;
const GDK_KEY_KP_DOWN: u32 = 0xff99;
const GDK_KEY_KP_END: u32 = 0xff9c;

pub unsafe fn update_kbd_selection_styles(state: &LauncherState) {
    let cat_idx = MenuCategory::ALL
        .iter()
        .position(|&c| c == state.selected_cat)
        .unwrap_or(0);
    for (i, &btn) in state.cat_buttons.iter().enumerate() {
        set_css_class(
            btn,
            "kbd-selected",
            state.focus_pane == LauncherFocusPane::Categories && i == cat_idx,
        );
    }
    for (i, &btn) in state.entry_buttons.iter().enumerate() {
        set_css_class(
            btn,
            "kbd-selected",
            state.focus_pane == LauncherFocusPane::Entries && i == state.selected_entry_idx,
        );
    }
    set_css_class(
        state.store_button,
        "kbd-selected",
        state.focus_pane == LauncherFocusPane::Entries && state.entry_buttons.is_empty(),
    );
    set_css_class(
        state.btn_lock,
        "kbd-selected",
        state.focus_pane == LauncherFocusPane::Lock,
    );
    set_css_class(
        state.btn_power,
        "kbd-selected",
        state.focus_pane == LauncherFocusPane::Power,
    );

    if state.focus_pane == LauncherFocusPane::Entries
        && !state.content_scrolled.is_null()
        && !state.current_entries.is_empty()
    {
        let vadj = gtk_scrolled_window_get_vadjustment(state.content_scrolled);
        if !vadj.is_null() {
            let cols = state.entry_cols.max(1);
            let total_rows = state.current_entries.len().div_ceil(cols).max(1);
            let cur_row = state.selected_entry_idx / cols;
            let upper = gtk_adjustment_get_upper(vadj);
            let page = gtk_adjustment_get_page_size(vadj);
            if upper > page && total_rows > 1 {
                let frac = cur_row as f64 / (total_rows - 1) as f64;
                gtk_adjustment_set_value(vadj, (frac * (upper - page)).clamp(0.0, upper - page));
            }
        }
    }
}

unsafe fn select_category_index(state: &mut LauncherState, idx: usize, keep_cat_focus: bool) {
    let Some(cat) = MenuCategory::from_index(idx) else {
        return;
    };
    state.selected_cat = cat;
    state.selected_entry_idx = 0;
    if !keep_cat_focus {
        state.focus_pane = LauncherFocusPane::Entries;
    }
    if !state.search_query.is_empty() {
        state.search_query.clear();
        if !state.search_entry.is_null() {
            state.updating_search = true;
            gtk_entry_set_text(state.search_entry, c"".as_ptr());
            state.updating_search = false;
        }
    }
    for (i, &b) in state.cat_buttons.iter().enumerate() {
        set_css_class(b, "cat-btn-active", i == idx);
    }
    rebuild_content_pane(state);
}

unsafe fn spawn_app_entry(item: &MenuAppEntry, lbl_status: *mut c_void) {
    let mut cmd = Command::new(&item.command);
    if !item.args.is_empty() {
        cmd.args(&item.args);
    }
    match cmd.spawn() {
        Ok(_) => quit_launcher(),
        Err(e) => {
            if !lbl_status.is_null() {
                let msg = format!("Failed {}: {}", item.title, e);
                gtk_label_set_text(lbl_status, cstr(&msg).as_ptr());
            }
        }
    }
}

unsafe fn activate_selected_entry(state: &LauncherState) {
    if state.current_entries.is_empty() {
        if !state.store_button.is_null() {
            let _ = Command::new("/usr/local/bin/bes-store").spawn();
            quit_launcher();
        }
        return;
    }
    let idx = state
        .selected_entry_idx
        .min(state.current_entries.len() - 1);
    if let Some(item) = state.current_entries.get(idx) {
        spawn_app_entry(item, state.lbl_status);
    }
}

pub unsafe extern "C" fn on_launcher_key_press(
    _w: *mut c_void,
    event: *mut c_void,
    _data: *mut c_void,
) -> gboolean {
    if event.is_null() {
        return 0;
    }
    let ev = &*(event as *const GdkEventKey);
    if ev.keyval == GDK_KEY_ESCAPE {
        quit_launcher();
        return 1;
    }

    try_with_launcher_mut(|state| {
        let cat_count = MenuCategory::ALL.len();
        let cur_cat_idx = MenuCategory::ALL
            .iter()
            .position(|&c| c == state.selected_cat)
            .unwrap_or(0);

        match ev.keyval {
            GDK_KEY_UP | GDK_KEY_KP_UP => {
                match state.focus_pane {
                    LauncherFocusPane::Entries => {
                        if let Some(next) = step_entry_grid_selection(
                            state.selected_entry_idx,
                            state.current_entries.len(),
                            state.entry_cols,
                            0,
                            -1,
                        ) {
                            state.selected_entry_idx = next;
                            update_kbd_selection_styles(state);
                        }
                    }
                    LauncherFocusPane::Categories => {
                        if cur_cat_idx > 0 {
                            select_category_index(state, cur_cat_idx - 1, true);
                        }
                    }
                    LauncherFocusPane::Lock | LauncherFocusPane::Power => {
                        state.focus_pane = LauncherFocusPane::Categories;
                        update_kbd_selection_styles(state);
                    }
                }
                1
            }
            GDK_KEY_DOWN | GDK_KEY_KP_DOWN => {
                match state.focus_pane {
                    LauncherFocusPane::Entries => {
                        if let Some(next) = step_entry_grid_selection(
                            state.selected_entry_idx,
                            state.current_entries.len(),
                            state.entry_cols,
                            0,
                            1,
                        ) {
                            state.selected_entry_idx = next;
                            update_kbd_selection_styles(state);
                        }
                    }
                    LauncherFocusPane::Categories => {
                        if cur_cat_idx + 1 < cat_count {
                            select_category_index(state, cur_cat_idx + 1, true);
                        } else {
                            state.focus_pane = LauncherFocusPane::Power;
                            update_kbd_selection_styles(state);
                        }
                    }
                    LauncherFocusPane::Lock | LauncherFocusPane::Power => {}
                }
                1
            }
            GDK_KEY_LEFT | GDK_KEY_KP_LEFT => match state.focus_pane {
                LauncherFocusPane::Entries => {
                    if let Some(next) = step_entry_grid_selection(
                        state.selected_entry_idx,
                        state.current_entries.len(),
                        state.entry_cols,
                        -1,
                        0,
                    ) {
                        state.selected_entry_idx = next;
                        update_kbd_selection_styles(state);
                        1
                    } else if state.search_query.is_empty() {
                        state.focus_pane = LauncherFocusPane::Categories;
                        update_kbd_selection_styles(state);
                        1
                    } else {
                        0
                    }
                }
                LauncherFocusPane::Power => {
                    state.focus_pane = LauncherFocusPane::Lock;
                    update_kbd_selection_styles(state);
                    1
                }
                LauncherFocusPane::Categories | LauncherFocusPane::Lock => 1,
            },
            GDK_KEY_RIGHT | GDK_KEY_KP_RIGHT => match state.focus_pane {
                LauncherFocusPane::Categories | LauncherFocusPane::Power => {
                    state.focus_pane = LauncherFocusPane::Entries;
                    update_kbd_selection_styles(state);
                    1
                }
                LauncherFocusPane::Lock => {
                    state.focus_pane = LauncherFocusPane::Power;
                    update_kbd_selection_styles(state);
                    1
                }
                LauncherFocusPane::Entries if state.entry_cols > 1 => {
                    if let Some(next) = step_entry_grid_selection(
                        state.selected_entry_idx,
                        state.current_entries.len(),
                        state.entry_cols,
                        1,
                        0,
                    ) {
                        state.selected_entry_idx = next;
                        update_kbd_selection_styles(state);
                        1
                    } else {
                        0
                    }
                }
                LauncherFocusPane::Entries => 0,
            },
            GDK_KEY_HOME | GDK_KEY_KP_HOME => {
                if state.focus_pane == LauncherFocusPane::Categories {
                    select_category_index(state, 0, true);
                    1
                } else if state.focus_pane == LauncherFocusPane::Entries
                    && state.search_query.is_empty()
                {
                    state.selected_entry_idx = 0;
                    update_kbd_selection_styles(state);
                    1
                } else {
                    0
                }
            }
            GDK_KEY_END | GDK_KEY_KP_END => {
                if state.focus_pane == LauncherFocusPane::Categories && cat_count > 0 {
                    select_category_index(state, cat_count - 1, true);
                    1
                } else if state.focus_pane == LauncherFocusPane::Entries
                    && state.search_query.is_empty()
                    && !state.current_entries.is_empty()
                {
                    state.selected_entry_idx = state.current_entries.len() - 1;
                    update_kbd_selection_styles(state);
                    1
                } else {
                    0
                }
            }
            GDK_KEY_TAB | GDK_KEY_ISO_LEFT_TAB => {
                state.focus_pane = match state.focus_pane {
                    LauncherFocusPane::Entries => LauncherFocusPane::Categories,
                    LauncherFocusPane::Categories => LauncherFocusPane::Lock,
                    LauncherFocusPane::Lock => LauncherFocusPane::Power,
                    LauncherFocusPane::Power => LauncherFocusPane::Entries,
                };
                update_kbd_selection_styles(state);
                1
            }
            GDK_KEY_RETURN | GDK_KEY_KP_ENTER => {
                match state.focus_pane {
                    LauncherFocusPane::Entries => activate_selected_entry(state),
                    LauncherFocusPane::Categories => {
                        state.focus_pane = LauncherFocusPane::Entries;
                        update_kbd_selection_styles(state);
                    }
                    LauncherFocusPane::Lock => {
                        let _ = spawn_lock_screen();
                        quit_launcher();
                    }
                    LauncherFocusPane::Power => {
                        let _ = spawn_power_window();
                        quit_launcher();
                    }
                }
                1
            }
            _ => {
                if (0x20..=0x7e).contains(&ev.keyval)
                    && state.focus_pane != LauncherFocusPane::Entries
                {
                    state.focus_pane = LauncherFocusPane::Entries;
                    update_kbd_selection_styles(state);
                    if !state.search_entry.is_null() {
                        gtk_widget_grab_focus(state.search_entry);
                    }
                }
                0
            }
        }
    })
    .unwrap_or(0)
}

pub unsafe extern "C" fn on_search_activate(_entry: *mut c_void, _data: *mut c_void) {
    with_launcher(|state| activate_selected_entry(state));
}

pub unsafe extern "C" fn on_entry_clicked(_btn: *mut c_void, data: *mut c_void) {
    let idx = data as usize;
    with_launcher(|state| {
        if let Some(item) = state.current_entries.get(idx) {
            spawn_app_entry(item, state.lbl_status);
        }
    });
}

pub unsafe extern "C" fn on_open_bes_store_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let _ = Command::new("/usr/local/bin/bes-store").spawn();
    quit_launcher();
}

pub unsafe extern "C" fn on_category_clicked(_btn: *mut c_void, data: *mut c_void) {
    try_with_launcher_mut(|state| select_category_index(state, data as usize, false));
}

pub unsafe extern "C" fn on_search_changed(entry: *mut c_void, _data: *mut c_void) {
    try_with_launcher_mut(|state| {
        if state.updating_search {
            return;
        }
        let raw = gtk_entry_get_text(entry);
        state.search_query = if raw.is_null() {
            String::new()
        } else {
            CStr::from_ptr(raw).to_string_lossy().trim().to_string()
        };
        state.focus_pane = LauncherFocusPane::Entries;
        state.selected_entry_idx = 0;
        rebuild_content_pane(state);
    });
}

pub unsafe extern "C" fn on_lock_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let _ = spawn_lock_screen();
    quit_launcher();
}

pub unsafe extern "C" fn on_power_clicked(_btn: *mut c_void, _data: *mut c_void) {
    let _ = spawn_power_window();
    quit_launcher();
}

pub unsafe extern "C" fn on_close_clicked(_btn: *mut c_void, _data: *mut c_void) {
    quit_launcher();
}

pub unsafe extern "C" fn on_launcher_destroy(w: *mut c_void, data: *mut c_void) {
    cleanup_pid_file();
    on_window_destroy(w, data);
}
