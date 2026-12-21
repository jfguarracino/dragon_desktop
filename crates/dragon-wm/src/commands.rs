//! WM command dispatch, Unix DGRAM IPC socket listener, and hardware/launcher helpers.

use crate::abi::{
    ACT_VOLUME_DOWN, ACT_VOLUME_MIC_MUTE, ACT_VOLUME_MUTE, ACT_VOLUME_UP, WL_EVENT_READABLE,
};
use crate::display_control;
use crate::redshift_filter;
use crate::state::{
    atomic_write_file, compositor_event_loop, log_wm, signal_desktop_shell, wm_mut, WmState,
};
use crate::switcher::{cancel_window_switcher, commit_window_switcher, step_window_switcher};
use crate::tiling::tile_all_windows;
use crate::views::{dsurf_title_str, is_lock_screen_active, resolve_active_window_for_command};
use crate::windows::{
    anchor_window, minimize_window, publish_taskbar_windows, restore_minimized_window,
    restore_window_floating, toggle_taskbar_window,
};
use crate::workspaces::{
    focus_workspace_window, move_window_to_workspace_silent, publish_workspace_state,
    switch_workspace, WorkspaceTarget,
};
use dragon_common::brightness::{
    find_best_backlight_in_dir, save_brightness_pct, step_backlight_pct_in_dir,
};
use dragon_common::color_temp::{BRIGHTNESS_MAX_PCT, BRIGHTNESS_MIN_PCT};
use dragon_common::process::spawn_detached;
use dragon_common::sys::{SIGUSR1, SIGUSR2};
use dragon_common::window_layout::{
    load_wm_config, parse_wm_command, save_wm_config, spotlight_trigger_path, wm_socket_path,
    AnchorZone, WmCommand, WorkspaceEventKind,
};
use std::ffi::{c_int, c_void};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixDatagram;
use std::path::Path;
use std::ptr;

/// Adjusts the highest-priority backlight controller under `backlight_dir` by `delta_pct`
/// (e.g. `+5` or `-5`), prioritizing `raw` (GPU KMS) > `platform` > `firmware` and clamping
/// the minimum brightness to at least 5% (or 1) so the display cannot be accidentally blanked.
pub fn adjust_backlight_in_dir(backlight_dir: &Path, delta_pct: i32) -> bool {
    step_backlight_pct_in_dir(backlight_dir, delta_pct).is_some()
}

/// Returns a POSIX shell command string that controls audio volume/mute via `bes-audio`
/// (which syncs `~/.config/besos/audio.toml` for the live panel tray across PipeWire,
/// WirePlumber, and direct ALSA), falling back cleanly to `wpctl`, `pactl`, and `amixer`.
pub fn volume_shell_command(act: usize) -> Option<&'static str> {
    match act {
        ACT_VOLUME_MUTE => Some(
            "(/usr/local/bin/bes-audio --toggle-mute >/dev/null 2>&1) \
             || wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle 2>/dev/null \
             || pactl set-sink-mute @DEFAULT_SINK@ toggle 2>/dev/null \
             || amixer -q sset Master toggle 2>/dev/null",
        ),
        ACT_VOLUME_DOWN => Some(
            "(/usr/local/bin/bes-audio --volume-step -5 >/dev/null 2>&1) \
             || wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%- 2>/dev/null \
             || pactl set-sink-volume @DEFAULT_SINK@ -5% 2>/dev/null \
             || amixer -q sset Master 5%- 2>/dev/null",
        ),
        ACT_VOLUME_UP => Some(
            "(/usr/local/bin/bes-audio --volume-step +5 >/dev/null 2>&1) \
             || wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%+ 2>/dev/null \
             || pactl set-sink-volume @DEFAULT_SINK@ +5% 2>/dev/null \
             || amixer -q sset Master 5%+ 2>/dev/null",
        ),
        ACT_VOLUME_MIC_MUTE => Some(
            "(/usr/local/bin/bes-audio --toggle-mic-mute >/dev/null 2>&1) \
             || wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle 2>/dev/null \
             || pactl set-source-mute @DEFAULT_SOURCE@ toggle 2>/dev/null \
             || amixer -q sset Capture toggle 2>/dev/null",
        ),
        _ => None,
    }
}

pub(crate) unsafe fn spawn_besos_app(candidates: &[&str], args: &[&str]) {
    for &cand in candidates {
        if !cand.contains('/') || Path::new(cand).exists() {
            spawn_detached(cand, args, None);
            return;
        }
    }
    if let Some(&last) = candidates.last() {
        spawn_detached(last, args, None);
    }
}

pub(crate) unsafe fn trigger_screenshot(
    st: &mut WmState,
    keyboard: *mut c_void,
    time: *const c_void,
    key: u32,
) {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".to_string());
    let prev_cwd = std::env::current_dir().ok();
    let pics = std::path::PathBuf::from(&home).join("Pictures");
    let _ = std::fs::create_dir_all(&pics);
    let _ = std::env::set_current_dir(&pics);
    if let Some(cb) = st.screenshooter_cb {
        cb(keyboard, time, key, st.screenshooter_data);
    } else {
        spawn_besos_app(&["/usr/bin/weston-screenshooter", "weston-screenshooter"], &[]);
    }
    if let Some(prev) = prev_cwd {
        let _ = std::env::set_current_dir(&prev);
    } else {
        let _ = std::env::set_current_dir(&home);
    }
}

pub(crate) unsafe fn trigger_brightness_step(st: &WmState, delta_pct: i32) {
    let bl_dir = Path::new("/sys/class/backlight");
    // 1. Direct hardware backlight sysfs (raw KMS > platform > firmware)
    if let Some((name, new_pct)) = step_backlight_pct_in_dir(bl_dir, delta_pct) {
        save_brightness_pct(new_pct);
        if redshift_filter::current_brightness_pct() < BRIGHTNESS_MAX_PCT {
            let _ = redshift_filter::apply_brightness_pct(BRIGHTNESS_MAX_PCT);
        }
        log_wm(st, &format!("Hardware backlight ({}) -> {}%", name, new_pct));
        return;
    }

    // 2. Hardware backlight via brightnessctl helper when sysfs needs elevated group/udev access
    if find_best_backlight_in_dir(bl_dir).is_some()
        && Path::new("/usr/bin/brightnessctl").exists()
    {
        let arg = if delta_pct >= 0 {
            format!("{}%+", delta_pct)
        } else {
            format!("{}%-", delta_pct.abs())
        };
        spawn_detached("/usr/bin/brightnessctl", &["-q", "set", &arg], None);
        return;
    }

    // 3. Universal compositor brightness fallback (DRM CRTC gamma -> GLES2 -> Pixman LUT)
    let cur = redshift_filter::current_brightness_pct();
    let next = (cur as i32 + delta_pct)
        .clamp(BRIGHTNESS_MIN_PCT as i32, BRIGHTNESS_MAX_PCT as i32) as u32;
    let mode = redshift_filter::apply_brightness_pct(next);
    save_brightness_pct(next);
    log_wm(st, &format!("Compositor screen brightness -> {}% ({})", next, mode));
}

pub(crate) unsafe fn trigger_volume_action(act: usize) {
    if let Some(cmd) = volume_shell_command(act) {
        spawn_detached("/bin/sh", &["-c", cmd], None);
    }
}

pub(crate) unsafe fn toggle_start_menu(st: &mut WmState) {
    if is_lock_screen_active(st) {
        return;
    }
    // Delegate directly to `weston-desktop-shell` (SIGUSR2) so toggling the Start Menu
    // performs the exact same action as clicking the taskbar/dock Start Menu button
    // (anchored rounded rollout menu in Taskbar mode, Launchpad overview in Dock mode).
    if signal_desktop_shell(st, SIGUSR2) {
        return;
    }
    spawn_besos_app(
        &["/usr/local/bin/bes-start-menu", "bes-start-menu"],
        &["--toggle"],
    );
}

/// Signals `dragon-shell` (`SIGUSR1` + monotonic sequence file) to toggle centered Dragon Spotlight.
pub(crate) unsafe fn trigger_spotlight(st: &mut WmState) {
    if is_lock_screen_active(st) {
        return;
    }
    st.spotlight_seq = st.spotlight_seq.wrapping_add(1).max(1);
    let seq_txt = format!("{}\n", st.spotlight_seq);
    let _ = atomic_write_file(&spotlight_trigger_path(), "tmp", seq_txt.as_bytes());
    let _ = signal_desktop_shell(st, SIGUSR1);
}

unsafe fn reanchor_visible_windows(st: &mut WmState) {
    let reanchor: Vec<(usize, AnchorZone)> = st
        .windows
        .values()
        .filter_map(|w| {
            if !w.is_minimized_or_hidden() && !w.hidden_for_workspace {
                w.anchor.map(|z| (w.dsurf, z))
            } else {
                None
            }
        })
        .collect();
    for (dsurf, zone) in reanchor {
        anchor_window(st, dsurf, zone);
    }
}

pub(crate) unsafe fn execute_command(st: &mut WmState, cmd: WmCommand, kbd_hint: *mut c_void) {
    match cmd {
        WmCommand::Anchor(zone) => {
            let dsurf = resolve_active_window_for_command(st, kbd_hint);
            if dsurf != 0 {
                anchor_window(st, dsurf, zone);
            }
        }
        WmCommand::Float => {
            let dsurf = resolve_active_window_for_command(st, kbd_hint);
            if dsurf != 0 {
                restore_window_floating(st, dsurf, true);
            }
        }
        WmCommand::TileAll => tile_all_windows(st),
        WmCommand::AutoTileOn => {
            st.cfg.auto_tile = true;
            let _ = save_wm_config(&st.cfg);
            tile_all_windows(st);
        }
        WmCommand::AutoTileOff => {
            st.cfg.auto_tile = false;
            let _ = save_wm_config(&st.cfg);
        }
        WmCommand::AutoTileToggle => {
            st.cfg.auto_tile = !st.cfg.auto_tile;
            let _ = save_wm_config(&st.cfg);
            if st.cfg.auto_tile {
                tile_all_windows(st);
            }
        }
        WmCommand::SetGap(px) => {
            st.cfg.tile_gap = px.clamp(0, 32);
            let _ = save_wm_config(&st.cfg);
            if st.cfg.auto_tile {
                tile_all_windows(st);
            } else {
                reanchor_visible_windows(st);
            }
        }
        WmCommand::SetSpotlight(enabled) => {
            st.cfg.spotlight_enabled = enabled;
            let _ = save_wm_config(&st.cfg);
        }
        WmCommand::ToggleSpotlightFeature => {
            st.cfg.spotlight_enabled = !st.cfg.spotlight_enabled;
            let _ = save_wm_config(&st.cfg);
        }
        WmCommand::TriggerSpotlight => trigger_spotlight(st),
        WmCommand::SetColorTemp(kelvin) => {
            let mode = redshift_filter::apply_color_temp(kelvin);
            log_wm(st, &format!("Redshift color temperature -> {}K ({})", kelvin, mode));
        }
        WmCommand::SetBrightness(pct) => {
            let mode = redshift_filter::apply_brightness_pct(pct);
            log_wm(st, &format!("Screen brightness -> {}% ({})", pct, mode));
        }
        WmCommand::StepBrightness(delta) => trigger_brightness_step(st, delta),
        WmCommand::MinimizeWindow(dsurf) => minimize_window(st, dsurf, kbd_hint),
        WmCommand::RestoreWindow(dsurf) | WmCommand::FocusWindow(dsurf) => {
            restore_minimized_window(st, dsurf, kbd_hint);
        }
        WmCommand::ToggleWindow(dsurf) => toggle_taskbar_window(st, dsurf, kbd_hint),
        WmCommand::CloseWindow(dsurf) => {
            if st.windows.contains_key(&dsurf)
                && dsurf_title_str(st, dsurf) != Some("BesOS Lock Screen")
            {
                if let Some(close_fn) = st.api.dsurf_close {
                    close_fn(dsurf as *mut c_void);
                }
            }
        }
        WmCommand::SwitchWorkspace(idx) => {
            switch_workspace(st, kbd_hint, WorkspaceTarget::Index(idx), None);
        }
        WmCommand::FocusWorkspaceWindow(ws, dsurf) => {
            focus_workspace_window(st, kbd_hint, ws, dsurf);
        }
        WmCommand::MoveWindowWorkspace(dsurf, ws) => {
            move_window_to_workspace_silent(st, kbd_hint, dsurf, ws);
        }
        WmCommand::ToggleWorkspaceOverview => {
            if st.switcher.active {
                cancel_window_switcher(st);
            }
            publish_workspace_state(
                st,
                WorkspaceEventKind::OverviewToggle,
                st.current_workspace,
                0,
                true,
            );
        }
        WmCommand::SwitcherStep(delta) => {
            if st.switcher.active {
                step_window_switcher(st, delta);
            }
        }
        WmCommand::SwitcherSelect(dsurf) => {
            if st.switcher.active {
                if let Some(pos) = st.switcher.ordered_dsurfs.iter().position(|&id| id == dsurf) {
                    st.switcher.selected_idx = pos;
                }
                commit_window_switcher(st);
            }
        }
        WmCommand::SwitcherCancel => {
            if st.switcher.active {
                cancel_window_switcher(st);
            }
        }
        WmCommand::RefreshDisplays => display_control::publish_live_displays(),
        WmCommand::ApplyDisplays => {
            let summary = display_control::apply_saved_display_plan();
            log_wm(st, &format!("Display apply -> {}", summary));
            reanchor_visible_windows(st);
            if st.cfg.auto_tile {
                tile_all_windows(st);
            }
            publish_taskbar_windows(st);
            let _ = signal_desktop_shell(st, SIGUSR1);
        }
        WmCommand::Reload => {
            st.cfg = load_wm_config();
            if st.cfg.auto_tile {
                tile_all_windows(st);
            }
        }
    }
}

unsafe extern "C" fn on_ipc_socket_readable(
    _fd: c_int,
    _mask: u32,
    _data: *mut c_void,
) -> c_int {
    let st = wm_mut();
    let mut cmds = Vec::new();
    if let Some(ref sock) = st.ipc_sock {
        let mut buf = [0u8; 256];
        loop {
            match sock.recv(&mut buf) {
                Ok(n) if n > 0 => {
                    if let Ok(text) = std::str::from_utf8(&buf[..n]) {
                        if let Some(cmd) = parse_wm_command(text) {
                            cmds.push(cmd);
                        }
                    }
                }
                _ => break,
            }
        }
    }
    for cmd in cmds {
        execute_command(st, cmd, ptr::null_mut());
    }
    0
}

pub(crate) unsafe fn setup_ipc_socket(st: &mut WmState) {
    let Some(add_fd) = st.api.wl_loop_add_fd else {
        return;
    };
    let ev_loop = compositor_event_loop(st);
    if ev_loop.is_null() {
        return;
    }
    let sock_path = wm_socket_path();
    if let Some(parent) = sock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::remove_file(&sock_path);
    if let Ok(sock) = UnixDatagram::bind(&sock_path) {
        let _ = sock.set_nonblocking(true);
        let fd = sock.as_raw_fd();
        add_fd(
            ev_loop,
            fd,
            WL_EVENT_READABLE,
            on_ipc_socket_readable,
            ptr::null_mut(),
        );
        st.ipc_sock = Some(sock);
        st.ipc_sock_path = Some(sock_path);
    }
}
