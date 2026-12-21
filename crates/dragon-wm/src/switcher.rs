//! MRU `Alt+Tab` / `Super+Tab` window switcher (with live keyboard grab) and
//! immediate non-grab `Alt+Escape` window cycling.

use crate::abi::{
    WestonKeyboardGrab, WestonKeyboardGrabInterface, KEY_DOWN, KEY_END, KEY_ENTER, KEY_ESC,
    KEY_HOME, KEY_KPENTER, KEY_LEFT, KEY_LEFTALT, KEY_LEFTMETA, KEY_RIGHT, KEY_RIGHTALT,
    KEY_RIGHTMETA, KEY_SPACE, KEY_TAB, KEY_UP, MODIFIER_ALT, MODIFIER_SHIFT, MODIFIER_SUPER,
};
use crate::state::{
    atomic_write_file, damage_compositor, signal_desktop_shell, wm_mut, TrackedWindow, WmState,
};
use crate::views::{
    capture_normal_layer_from_view, dsurf_has_parent, ensure_normal_layer_captured,
    is_auxiliary_chrome_window, raise_and_focus_window, refresh_tracked_view,
    resolve_active_window_for_command, resolve_window_display_meta, seat_modifier_state,
};
use crate::windows::{activate_or_restore_window, publish_taskbar_windows};
use dragon_common::sys::SIGUSR1;
use dragon_common::window_layout::{
    serialize_switcher_state, switcher_state_path, WindowSwitcherEntry, WindowSwitcherSnapshot,
};
use std::ffi::c_void;
use std::ptr;

/// Orders candidate windows in a workspace for the `Alt+Tab` switcher in Most-Recently-Used
/// (MRU) order: currently focused window first (index `0`), then descending by focus `seq`
/// (with `created_seq` tie-break), keeping minimized windows accessible at the end of MRU.
pub fn order_switcher_windows_mru(
    candidates: &[(usize, u64, u64, bool)], // (dsurf_id, focus_seq, created_seq, minimized)
    current_active: usize,
) -> Vec<usize> {
    let mut list = candidates.to_vec();
    list.sort_by(|a, b| {
        let a_cur = a.0 == current_active && !a.3;
        let b_cur = b.0 == current_active && !b.3;
        b_cur
            .cmp(&a_cur)
            .then_with(|| a.3.cmp(&b.3))
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.0.cmp(&b.0))
    });
    list.into_iter().map(|(id, _, _, _)| id).collect()
}

/// Wraps a switcher selection step (`+1`, `-1`, etc.) cleanly around `0..len`.
pub fn step_switcher_index(current: usize, len: usize, delta: i32) -> usize {
    if len == 0 {
        return 0;
    }
    let cur = (current % len) as isize;
    let n = len as isize;
    ((cur + (delta as isize % n) + n) % n) as usize
}

/// Deterministic forward/backward window cycling helper for `Alt+Tab` / `Alt+Shift+Tab`.
pub fn cycle_window_id(ordered_ids: &[usize], current: usize, forward: bool) -> Option<usize> {
    let n = ordered_ids.len();
    if n == 0 {
        return None;
    }
    if n == 1 {
        return Some(ordered_ids[0]);
    }
    if let Some(pos) = ordered_ids.iter().position(|&id| id == current) {
        let next = if forward {
            (pos + 1) % n
        } else {
            (pos + n - 1) % n
        };
        Some(ordered_ids[next])
    } else if forward {
        Some(ordered_ids[0])
    } else {
        Some(ordered_ids[n - 1])
    }
}

unsafe fn is_switcher_candidate(st: &WmState, dsurf: usize, w: &TrackedWindow) -> bool {
    if w.workspace != st.current_workspace || w.hidden_for_workspace {
        return false;
    }
    if is_auxiliary_chrome_window(st, dsurf) || dsurf_has_parent(st, dsurf) {
        return false;
    }
    if w.is_minimized_or_hidden() {
        return true;
    }
    let Some(get_surf) = st.api.dsurf_get_surface else {
        return false;
    };
    let surf = get_surf(dsurf as *mut c_void);
    if surf.is_null() {
        return false;
    }
    let mapped = st.api.surf_is_mapped.is_some_and(|f| f(surf) != 0);
    let content = st.api.surf_has_content.is_some_and(|f| f(surf) != 0);
    (mapped && content) || w.first_mapped
}

unsafe fn collect_workspace_switcher_windows(
    st: &WmState,
    kbd_hint: *mut c_void,
) -> (Vec<usize>, usize) {
    let current = resolve_active_window_for_command(st, kbd_hint);
    let mut candidates: Vec<(usize, u64, u64, bool)> = Vec::new();
    for (&dsurf, w) in &st.windows {
        if is_switcher_candidate(st, dsurf, w) {
            candidates.push((dsurf, w.seq, w.created_seq, w.is_minimized_or_hidden()));
        }
    }
    (order_switcher_windows_mru(&candidates, current), current)
}

unsafe fn preview_switcher_window(st: &mut WmState, dsurf: usize) {
    let is_min_or_hidden = st
        .windows
        .get(&dsurf)
        .is_none_or(|w| w.is_minimized_or_hidden() || w.hidden_for_workspace);
    if is_min_or_hidden {
        return;
    }
    if let Some(win) = refresh_tracked_view(st, dsurf) {
        if st.normal_layer_entry == 0 && win.view != 0 {
            capture_normal_layer_from_view(st, win.view);
        }
        if win.view != 0 && st.normal_layer_entry != 0 {
            if let Some(move_layer) = st.api.view_move_to_layer {
                move_layer(win.view as *mut c_void, st.normal_layer_entry as *mut c_void);
            }
        }
        damage_compositor(st);
    }
}

pub(crate) unsafe fn publish_switcher_state(st: &mut WmState, notify_shell: bool) {
    let mut items: Vec<WindowSwitcherEntry> = Vec::with_capacity(st.switcher.ordered_dsurfs.len());
    if st.switcher.active {
        for &dsurf in &st.switcher.ordered_dsurfs {
            let Some(w) = st.windows.get(&dsurf) else {
                continue;
            };
            let (app_id, title, icon_stem) = resolve_window_display_meta(st, dsurf);
            items.push(WindowSwitcherEntry {
                dsurf_id: dsurf,
                minimized: w.is_minimized_or_hidden(),
                icon_stem,
                app_id,
                title,
            });
        }
    }
    st.switcher.seq = st.switcher.seq.wrapping_add(1);
    let snap = WindowSwitcherSnapshot {
        active: st.switcher.active && !items.is_empty(),
        seq: st.switcher.seq,
        workspace: st.switcher.workspace,
        selected_index: if items.is_empty() {
            0
        } else {
            st.switcher.selected_idx.min(items.len() - 1)
        },
        windows: items,
    };
    let payload = serialize_switcher_state(&snap);
    if !notify_shell && payload == st.switcher.last_published {
        return;
    }
    st.switcher.last_published = payload.clone();
    let path = switcher_state_path();
    let _ = atomic_write_file(&path, "tsv.tmp", payload.as_bytes());
    if notify_shell {
        let _ = signal_desktop_shell(st, SIGUSR1);
    }
}

unsafe fn end_switcher_grab(st: &mut WmState) {
    if !st.switcher_grab.keyboard.is_null() {
        let kbd = st.switcher_grab.keyboard;
        st.switcher_grab.keyboard = ptr::null_mut();
        if let Some(end_grab) = st.api.kbd_end_grab {
            end_grab(kbd);
        }
    }
}

unsafe fn set_switcher_selection(st: &mut WmState, new_idx: usize) {
    if !st.switcher.active || st.switcher.ordered_dsurfs.is_empty() {
        return;
    }
    let idx = new_idx.min(st.switcher.ordered_dsurfs.len() - 1);
    st.switcher.selected_idx = idx;
    let dsurf = st.switcher.ordered_dsurfs[idx];
    preview_switcher_window(st, dsurf);
    publish_switcher_state(st, true);
}

pub(crate) unsafe fn step_window_switcher(st: &mut WmState, delta: i32) {
    if !st.switcher.active || st.switcher.ordered_dsurfs.is_empty() {
        return;
    }
    let next = step_switcher_index(
        st.switcher.selected_idx,
        st.switcher.ordered_dsurfs.len(),
        delta,
    );
    set_switcher_selection(st, next);
}

unsafe fn reset_switcher_state(st: &mut WmState) {
    st.switcher.active = false;
    st.switcher.ordered_dsurfs.clear();
    st.switcher.selected_idx = 0;
    st.switcher.trigger_mod = 0;
    st.switcher.ignore_initial_key = 0;
    end_switcher_grab(st);
    publish_switcher_state(st, true);
}

pub(crate) unsafe fn commit_window_switcher(st: &mut WmState) {
    let kbd = st.switcher_grab.keyboard;
    let target = st
        .switcher
        .ordered_dsurfs
        .get(st.switcher.selected_idx)
        .copied()
        .unwrap_or(0);
    reset_switcher_state(st);
    if target != 0 && st.windows.contains_key(&target) {
        activate_or_restore_window(st, target, kbd);
    }
}

pub(crate) unsafe fn cancel_window_switcher(st: &mut WmState) {
    let kbd = st.switcher_grab.keyboard;
    let orig = st.switcher.original_dsurf;
    reset_switcher_state(st);
    if orig != 0 && st.windows.contains_key(&orig) {
        let can_restore = st
            .windows
            .get(&orig)
            .is_some_and(|w| w.workspace == st.current_workspace && !w.is_minimized_or_hidden());
        if can_restore {
            raise_and_focus_window(st, orig, kbd);
            publish_taskbar_windows(st);
        }
    }
}

unsafe extern "C" fn switcher_grab_key(
    grab: *mut WestonKeyboardGrab,
    _time: *const c_void,
    key: u32,
    state: u32,
) {
    let st = wm_mut();
    if !st.switcher.active {
        end_switcher_grab(st);
        return;
    }
    let kbd = (*grab).keyboard;
    let mods = seat_modifier_state(st, kbd);
    if state != 0 {
        // libweston's `notify_key` reloads `keyboard->grab` right after running the
        // opening keybinding and dispatches that same initial `KEY_TAB` press into
        // our newly installed grab — absorb that duplicate press once.
        if st.switcher.ignore_initial_key != 0 && key == st.switcher.ignore_initial_key {
            st.switcher.ignore_initial_key = 0;
            return;
        }
        st.switcher.ignore_initial_key = 0;
        match key {
            KEY_TAB => {
                let delta = if (mods & MODIFIER_SHIFT) != 0 { -1 } else { 1 };
                step_window_switcher(st, delta);
            }
            KEY_RIGHT | KEY_DOWN => step_window_switcher(st, 1),
            KEY_LEFT | KEY_UP => step_window_switcher(st, -1),
            KEY_HOME => set_switcher_selection(st, 0),
            KEY_END => {
                let last = st.switcher.ordered_dsurfs.len().saturating_sub(1);
                set_switcher_selection(st, last);
            }
            KEY_ESC => cancel_window_switcher(st),
            KEY_ENTER | KEY_KPENTER | KEY_SPACE => commit_window_switcher(st),
            _ => {}
        }
    } else {
        let mod_key_released = (st.switcher.trigger_mod == MODIFIER_ALT
            && (key == KEY_LEFTALT || key == KEY_RIGHTALT))
            || (st.switcher.trigger_mod == MODIFIER_SUPER
                && (key == KEY_LEFTMETA || key == KEY_RIGHTMETA));
        if mod_key_released && (mods & st.switcher.trigger_mod) == 0 {
            commit_window_switcher(st);
        }
    }
}

unsafe extern "C" fn switcher_grab_modifiers(
    grab: *mut WestonKeyboardGrab,
    _serial: u32,
    _mods_depressed: u32,
    _mods_latched: u32,
    _mods_locked: u32,
    _group: u32,
) {
    let st = wm_mut();
    if !st.switcher.active {
        end_switcher_grab(st);
        return;
    }
    let mods = seat_modifier_state(st, (*grab).keyboard);
    if st.switcher.trigger_mod != 0 && (mods & st.switcher.trigger_mod) == 0 {
        commit_window_switcher(st);
    }
}

unsafe extern "C" fn switcher_grab_cancel(_grab: *mut WestonKeyboardGrab) {
    let st = wm_mut();
    if st.switcher.active {
        cancel_window_switcher(st);
    }
}

static SWITCHER_KBD_GRAB_IFACE: WestonKeyboardGrabInterface = WestonKeyboardGrabInterface {
    key: Some(switcher_grab_key),
    modifiers: Some(switcher_grab_modifiers),
    cancel: Some(switcher_grab_cancel),
};

pub(crate) unsafe fn cycle_windows(st: &mut WmState, kbd_hint: *mut c_void, forward: bool) {
    if st.switcher.active {
        step_window_switcher(st, if forward { 1 } else { -1 });
        return;
    }

    let (ordered, current) = collect_workspace_switcher_windows(st, kbd_hint);
    if ordered.is_empty() {
        return;
    }
    if ordered.len() == 1 {
        activate_or_restore_window(st, ordered[0], kbd_hint);
        return;
    }

    let initial_idx = step_switcher_index(0, ordered.len(), if forward { 1 } else { -1 });
    let mods = seat_modifier_state(st, kbd_hint);
    let trigger_mod = if (mods & MODIFIER_ALT) != 0 {
        MODIFIER_ALT
    } else if (mods & MODIFIER_SUPER) != 0 {
        MODIFIER_SUPER
    } else {
        0
    };

    ensure_normal_layer_captured(st, &ordered);

    if trigger_mod != 0 && !kbd_hint.is_null() {
        if let Some(start_grab) = st.api.kbd_start_grab {
            st.switcher.active = true;
            st.switcher.trigger_mod = trigger_mod;
            st.switcher.ignore_initial_key = KEY_TAB;
            st.switcher.workspace = st.current_workspace;
            st.switcher.ordered_dsurfs = ordered;
            st.switcher.selected_idx = initial_idx;
            st.switcher.original_dsurf = current;
            st.switcher_grab.interface = &SWITCHER_KBD_GRAB_IFACE;
            st.switcher_grab.keyboard = ptr::null_mut();
            start_grab(kbd_hint, &mut st.switcher_grab as *mut WestonKeyboardGrab);
            if let Some(set_kbd_focus) = st.api.kbd_set_focus {
                set_kbd_focus(kbd_hint, ptr::null_mut());
            }
            let preview_id = st.switcher.ordered_dsurfs[initial_idx];
            preview_switcher_window(st, preview_id);
            publish_switcher_state(st, true);
            return;
        }
    }

    // Immediate non-grab fallback when invoked without a held modifier
    activate_or_restore_window(st, ordered[initial_idx], kbd_hint);
}

/// Immediately cycles focus to the next/previous window on the current workspace
/// without entering the `Alt+Tab` keyboard grab (used by VM-safe `Alt+Escape` /
/// `Alt+Shift+Escape`, avoiding collision with `KEY_ESC` cancelling the HUD grab).
pub(crate) unsafe fn cycle_windows_immediate(
    st: &mut WmState,
    kbd_hint: *mut c_void,
    forward: bool,
) {
    let current = resolve_active_window_for_command(st, kbd_hint);
    let mut candidates: Vec<(usize, u64)> = st
        .windows
        .iter()
        .filter(|(&dsurf, w)| is_switcher_candidate(st, dsurf, w))
        .map(|(&dsurf, w)| (dsurf, w.created_seq))
        .collect();
    if candidates.is_empty() {
        return;
    }
    candidates.sort_by_key(|&(dsurf, created_seq)| (created_seq, dsurf));
    let ids: Vec<usize> = candidates.into_iter().map(|(dsurf, _)| dsurf).collect();

    ensure_normal_layer_captured(st, &ids);

    if let Some(target) = cycle_window_id(&ids, current, forward) {
        activate_or_restore_window(st, target, kbd_hint);
    }
}
