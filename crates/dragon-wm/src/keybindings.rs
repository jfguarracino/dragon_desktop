//! Universal BesOS keyboard shortcut registration, desktop-shell conflict suppression,
//! and action dispatch.

use crate::abi::{
    ACT_ANCHOR_BL, ACT_ANCHOR_BOTTOM, ACT_ANCHOR_BR, ACT_ANCHOR_LEFT, ACT_ANCHOR_RIGHT,
    ACT_ANCHOR_TL, ACT_ANCHOR_TOP, ACT_ANCHOR_TR, ACT_AUTO_TOGGLE, ACT_BRIGHTNESS_DOWN,
    ACT_BRIGHTNESS_UP, ACT_CLOSE_WINDOW, ACT_CYCLE_IMMEDIATE_NEXT, ACT_CYCLE_IMMEDIATE_PREV,
    ACT_CYCLE_NEXT, ACT_CYCLE_PREV, ACT_DISPLAY_SETTINGS, ACT_FLOAT, ACT_LAUNCH_FILES,
    ACT_LAUNCH_TERMINAL, ACT_LOCK_SCREEN, ACT_MINIMIZE_WINDOW, ACT_MOVE_WS_NEXT, ACT_MOVE_WS_PREV,
    ACT_POWER_MENU, ACT_SCREENSHOT, ACT_SHOW_DESKTOP, ACT_STEP_DOWN, ACT_STEP_LEFT, ACT_STEP_RIGHT,
    ACT_STEP_UP, ACT_SYSTEM_MONITOR, ACT_TILE_ALL, ACT_TOGGLE_MAXIMIZE, ACT_TOGGLE_SPOTLIGHT,
    ACT_TOGGLE_START_MENU, ACT_VOLUME_DOWN, ACT_VOLUME_MIC_MUTE, ACT_VOLUME_MUTE, ACT_VOLUME_UP,
    ACT_WS_1, ACT_WS_2, ACT_WS_3, ACT_WS_4, ACT_WS_NEXT, ACT_WS_OVERVIEW_CLOSE,
    ACT_WS_OVERVIEW_TOGGLE, ACT_WS_PREV, KEY_0, KEY_1, KEY_2, KEY_3, KEY_4, KEY_BACKSPACE,
    KEY_BRIGHTNESSDOWN, KEY_BRIGHTNESSUP, KEY_COFFEE, KEY_D, KEY_DELETE, KEY_DOWN, KEY_E, KEY_ESC,
    KEY_F1, KEY_F10, KEY_F2, KEY_F3, KEY_F4, KEY_F5, KEY_F6, KEY_F9, KEY_FILE, KEY_G, KEY_KPDOT,
    KEY_L, KEY_LEFT, KEY_M, KEY_MICMUTE, KEY_MUTE, KEY_P, KEY_PRINT, KEY_Q, KEY_RIGHT, KEY_SPACE,
    KEY_SWITCHVIDEOMODE, KEY_SYSRQ, KEY_T, KEY_TAB, KEY_UP, KEY_VOLUMEDOWN, KEY_VOLUMEUP,
    MODIFIER_ALT, MODIFIER_CTRL, MODIFIER_SHIFT, MODIFIER_SUPER,
};
use crate::commands::{
    execute_command, setup_ipc_socket, spawn_besos_app, toggle_start_menu,
    trigger_brightness_step, trigger_screenshot, trigger_spotlight, trigger_volume_action,
};
use crate::state::{
    log_wm, wm_mut, WmState, INSTALLING_OWN_BINDINGS, KEYBINDINGS_INSTALLED,
};
use crate::switcher::{cycle_windows, cycle_windows_immediate};
use crate::views::{is_lock_screen_active, resolve_active_window_for_command};
use crate::windows::{
    anchor_window, close_active_window, minimize_active_window, restore_window_floating,
    toggle_maximize_active, toggle_show_desktop,
};
use crate::workspaces::{
    move_active_window_to_workspace, publish_workspace_state, switch_workspace, WorkspaceTarget,
};
use dragon_common::window_layout::{
    step_anchor_zone, AnchorZone, StepDir, WmCommand, WorkspaceEventKind,
};
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::Ordering;

/// Returns `true` for Weston `desktop-shell.so` default keybindings that conflict with BesOS
/// compositor shortcuts and must be suppressed so only BesOS's unified handler executes.
pub fn is_besos_overridden_binding(key: u32, modifier: u32) -> bool {
    const MOD_SUPER_SHIFT: u32 = MODIFIER_SUPER | MODIFIER_SHIFT;
    const MOD_ALT_SHIFT: u32 = MODIFIER_ALT | MODIFIER_SHIFT;
    matches!(
        (key, modifier),
        (KEY_LEFT | KEY_RIGHT | KEY_UP | KEY_DOWN, MODIFIER_SUPER)
            | (
                KEY_TAB,
                MODIFIER_SUPER | MODIFIER_ALT | MOD_SUPER_SHIFT | MOD_ALT_SHIFT
            )
            | (KEY_M, MODIFIER_SUPER)
            | (KEY_BRIGHTNESSDOWN | KEY_BRIGHTNESSUP, 0)
    )
}

unsafe extern "C" fn on_super_modifier_tap(
    _keyboard: *mut c_void,
    _modifier: u32,
    _data: *mut c_void,
) {
    toggle_start_menu(wm_mut());
}

unsafe extern "C" fn on_key_binding(
    keyboard: *mut c_void,
    time: *const c_void,
    key: u32,
    data: *mut c_void,
) {
    let st = wm_mut();
    let act = data as usize;
    match act {
        ACT_BRIGHTNESS_DOWN => {
            trigger_brightness_step(st, -5);
            return;
        }
        ACT_BRIGHTNESS_UP => {
            trigger_brightness_step(st, 5);
            return;
        }
        ACT_VOLUME_MUTE | ACT_VOLUME_DOWN | ACT_VOLUME_UP | ACT_VOLUME_MIC_MUTE => {
            trigger_volume_action(act);
            return;
        }
        _ => {}
    }

    // Security boundary: while BesOS Lock Screen is active, block all launcher/WM shortcuts.
    if is_lock_screen_active(st) {
        return;
    }

    match act {
        ACT_LAUNCH_FILES => spawn_besos_app(&["/usr/local/bin/aronnax", "aronnax"], &[]),
        ACT_LAUNCH_TERMINAL => spawn_besos_app(
            &[
                "/usr/local/bin/bes-terminal",
                "bes-terminal",
                "/usr/bin/weston-terminal",
                "weston-terminal",
            ],
            &[],
        ),
        ACT_LOCK_SCREEN => spawn_besos_app(
            &["/usr/local/bin/bes-session-lock", "bes-session-lock"],
            &[],
        ),
        ACT_SYSTEM_MONITOR => spawn_besos_app(
            &[
                "/usr/local/bin/bes-system-monitor",
                "bes-system-monitor",
                "/usr/local/bin/bes-hardware",
                "bes-hardware",
            ],
            &[],
        ),
        ACT_POWER_MENU => spawn_besos_app(
            &["/usr/local/bin/bes-power", "bes-power"],
            &["--toggle"],
        ),
        ACT_SCREENSHOT => trigger_screenshot(st, keyboard, time, key),
        ACT_SHOW_DESKTOP => toggle_show_desktop(st, keyboard),
        ACT_TOGGLE_START_MENU => toggle_start_menu(st),
        ACT_TOGGLE_SPOTLIGHT => trigger_spotlight(st),
        ACT_DISPLAY_SETTINGS => spawn_besos_app(
            &[
                "/usr/local/bin/dragon-display",
                "/usr/local/bin/bes-display",
                "dragon-display",
                "bes-display",
            ],
            &["--display-settings"],
        ),
        ACT_CYCLE_NEXT => cycle_windows(st, keyboard, true),
        ACT_CYCLE_PREV => cycle_windows(st, keyboard, false),
        ACT_CYCLE_IMMEDIATE_NEXT => cycle_windows_immediate(st, keyboard, true),
        ACT_CYCLE_IMMEDIATE_PREV => cycle_windows_immediate(st, keyboard, false),
        ACT_CLOSE_WINDOW => close_active_window(st, keyboard),
        ACT_TOGGLE_MAXIMIZE => toggle_maximize_active(st, keyboard),
        ACT_MINIMIZE_WINDOW => minimize_active_window(st, keyboard),
        ACT_WS_PREV => switch_workspace(st, keyboard, WorkspaceTarget::Previous, None),
        ACT_WS_NEXT => switch_workspace(st, keyboard, WorkspaceTarget::Next, None),
        ACT_WS_OVERVIEW_TOGGLE => {
            publish_workspace_state(
                st,
                WorkspaceEventKind::OverviewToggle,
                st.current_workspace,
                0,
                true,
            );
        }
        ACT_WS_OVERVIEW_CLOSE => {
            publish_workspace_state(
                st,
                WorkspaceEventKind::OverviewClose,
                st.current_workspace,
                0,
                true,
            );
        }
        ACT_WS_1 => switch_workspace(st, keyboard, WorkspaceTarget::Index(0), None),
        ACT_WS_2 => switch_workspace(st, keyboard, WorkspaceTarget::Index(1), None),
        ACT_WS_3 => switch_workspace(st, keyboard, WorkspaceTarget::Index(2), None),
        ACT_WS_4 => switch_workspace(st, keyboard, WorkspaceTarget::Index(3), None),
        ACT_MOVE_WS_PREV => move_active_window_to_workspace(st, keyboard, WorkspaceTarget::Previous),
        ACT_MOVE_WS_NEXT => move_active_window_to_workspace(st, keyboard, WorkspaceTarget::Next),
        ACT_STEP_LEFT | ACT_STEP_RIGHT | ACT_STEP_UP | ACT_STEP_DOWN => {
            let dsurf = resolve_active_window_for_command(st, keyboard);
            if dsurf == 0 {
                return;
            }
            let dir = match act {
                ACT_STEP_LEFT => StepDir::Left,
                ACT_STEP_RIGHT => StepDir::Right,
                ACT_STEP_UP => StepDir::Up,
                _ => StepDir::Down,
            };
            let current = st.windows.get(&dsurf).and_then(|w| w.anchor);
            if let Some(target_zone) = step_anchor_zone(current, dir) {
                anchor_window(st, dsurf, target_zone);
            } else {
                restore_window_floating(st, dsurf, true);
            }
        }
        ACT_ANCHOR_LEFT => execute_command(st, WmCommand::Anchor(AnchorZone::Left), keyboard),
        ACT_ANCHOR_RIGHT => execute_command(st, WmCommand::Anchor(AnchorZone::Right), keyboard),
        ACT_ANCHOR_TOP => execute_command(st, WmCommand::Anchor(AnchorZone::Top), keyboard),
        ACT_ANCHOR_BOTTOM => execute_command(st, WmCommand::Anchor(AnchorZone::Bottom), keyboard),
        ACT_ANCHOR_TL => execute_command(st, WmCommand::Anchor(AnchorZone::TopLeft), keyboard),
        ACT_ANCHOR_TR => execute_command(st, WmCommand::Anchor(AnchorZone::TopRight), keyboard),
        ACT_ANCHOR_BL => execute_command(st, WmCommand::Anchor(AnchorZone::BottomLeft), keyboard),
        ACT_ANCHOR_BR => execute_command(st, WmCommand::Anchor(AnchorZone::BottomRight), keyboard),
        ACT_FLOAT => execute_command(st, WmCommand::Float, keyboard),
        ACT_TILE_ALL => execute_command(st, WmCommand::TileAll, keyboard),
        ACT_AUTO_TOGGLE => execute_command(st, WmCommand::AutoTileToggle, keyboard),
        _ => {}
    }
}

const KEY_BINDING_TABLE: &[(u32, u32, usize)] = &[
    // App launchers & system controls (matches layout/shortcuts.ron)
    // Includes standard VM-safe non-Super aliases for nested/third-party VMs
    (KEY_SPACE, MODIFIER_SUPER, ACT_TOGGLE_SPOTLIGHT),
    (KEY_ESC, MODIFIER_CTRL, ACT_TOGGLE_START_MENU),
    (KEY_F1, MODIFIER_ALT, ACT_TOGGLE_START_MENU),
    (KEY_E, MODIFIER_SUPER, ACT_LAUNCH_FILES),
    (KEY_E, MODIFIER_CTRL | MODIFIER_ALT, ACT_LAUNCH_FILES),
    (KEY_FILE, 0, ACT_LAUNCH_FILES),
    (KEY_T, MODIFIER_SUPER, ACT_LAUNCH_TERMINAL),
    (KEY_T, MODIFIER_CTRL | MODIFIER_ALT, ACT_LAUNCH_TERMINAL),
    (KEY_L, MODIFIER_SUPER, ACT_LOCK_SCREEN),
    (KEY_L, MODIFIER_CTRL | MODIFIER_ALT, ACT_LOCK_SCREEN),
    (KEY_COFFEE, 0, ACT_LOCK_SCREEN),
    (KEY_D, MODIFIER_SUPER, ACT_SHOW_DESKTOP),
    (KEY_D, MODIFIER_CTRL | MODIFIER_ALT, ACT_SHOW_DESKTOP),
    (KEY_ESC, MODIFIER_CTRL | MODIFIER_SHIFT, ACT_SYSTEM_MONITOR),
    (KEY_DELETE, MODIFIER_CTRL | MODIFIER_ALT, ACT_POWER_MENU),
    (KEY_KPDOT, MODIFIER_CTRL | MODIFIER_ALT, ACT_POWER_MENU),
    (KEY_SYSRQ, 0, ACT_SCREENSHOT),
    (KEY_PRINT, 0, ACT_SCREENSHOT),
    (KEY_P, MODIFIER_SUPER, ACT_DISPLAY_SETTINGS),
    (KEY_SWITCHVIDEOMODE, 0, ACT_DISPLAY_SETTINGS),
    // Window switching, minimizing & closing
    (KEY_TAB, MODIFIER_ALT, ACT_CYCLE_NEXT),
    (KEY_TAB, MODIFIER_ALT | MODIFIER_SHIFT, ACT_CYCLE_PREV),
    (KEY_TAB, MODIFIER_CTRL | MODIFIER_ALT, ACT_CYCLE_NEXT),
    (KEY_TAB, MODIFIER_CTRL | MODIFIER_ALT | MODIFIER_SHIFT, ACT_CYCLE_PREV),
    (KEY_TAB, MODIFIER_SUPER, ACT_CYCLE_NEXT),
    (KEY_TAB, MODIFIER_SUPER | MODIFIER_SHIFT, ACT_CYCLE_PREV),
    (KEY_ESC, MODIFIER_ALT, ACT_CYCLE_IMMEDIATE_NEXT),
    (KEY_ESC, MODIFIER_ALT | MODIFIER_SHIFT, ACT_CYCLE_IMMEDIATE_PREV),
    (KEY_F4, MODIFIER_ALT, ACT_CLOSE_WINDOW),
    (KEY_Q, MODIFIER_SUPER, ACT_CLOSE_WINDOW),
    (KEY_M, MODIFIER_SUPER, ACT_TOGGLE_MAXIMIZE),
    (KEY_F10, MODIFIER_ALT, ACT_TOGGLE_MAXIMIZE),
    (KEY_F9, MODIFIER_ALT, ACT_MINIMIZE_WINDOW),
    // 4 Virtual Desktop Workspaces (Desktop 1..4) & Workspace Miniatures Overview
    (KEY_LEFT, MODIFIER_CTRL | MODIFIER_ALT, ACT_WS_PREV),
    (KEY_RIGHT, MODIFIER_CTRL | MODIFIER_ALT, ACT_WS_NEXT),
    (KEY_UP, MODIFIER_CTRL | MODIFIER_ALT, ACT_WS_OVERVIEW_TOGGLE),
    (KEY_DOWN, MODIFIER_CTRL | MODIFIER_ALT, ACT_WS_OVERVIEW_CLOSE),
    (KEY_1, MODIFIER_CTRL | MODIFIER_ALT, ACT_WS_1),
    (KEY_2, MODIFIER_CTRL | MODIFIER_ALT, ACT_WS_2),
    (KEY_3, MODIFIER_CTRL | MODIFIER_ALT, ACT_WS_3),
    (KEY_4, MODIFIER_CTRL | MODIFIER_ALT, ACT_WS_4),
    (KEY_LEFT, MODIFIER_SUPER | MODIFIER_SHIFT, ACT_MOVE_WS_PREV),
    (KEY_RIGHT, MODIFIER_SUPER | MODIFIER_SHIFT, ACT_MOVE_WS_NEXT),
    // Window anchoring, snapping & tiling
    (KEY_LEFT, MODIFIER_SUPER, ACT_STEP_LEFT),
    (KEY_RIGHT, MODIFIER_SUPER, ACT_STEP_RIGHT),
    (KEY_UP, MODIFIER_SUPER, ACT_STEP_UP),
    (KEY_DOWN, MODIFIER_SUPER, ACT_STEP_DOWN),
    (KEY_LEFT, MODIFIER_SUPER | MODIFIER_ALT, ACT_ANCHOR_LEFT),
    (KEY_RIGHT, MODIFIER_SUPER | MODIFIER_ALT, ACT_ANCHOR_RIGHT),
    (KEY_UP, MODIFIER_SUPER | MODIFIER_ALT, ACT_ANCHOR_TOP),
    (KEY_DOWN, MODIFIER_SUPER | MODIFIER_ALT, ACT_ANCHOR_BOTTOM),
    (KEY_1, MODIFIER_SUPER | MODIFIER_ALT, ACT_ANCHOR_TL),
    (KEY_2, MODIFIER_SUPER | MODIFIER_ALT, ACT_ANCHOR_TR),
    (KEY_3, MODIFIER_SUPER | MODIFIER_ALT, ACT_ANCHOR_BL),
    (KEY_4, MODIFIER_SUPER | MODIFIER_ALT, ACT_ANCHOR_BR),
    (KEY_0, MODIFIER_SUPER | MODIFIER_ALT, ACT_FLOAT),
    (KEY_BACKSPACE, MODIFIER_SUPER, ACT_FLOAT),
    (KEY_G, MODIFIER_SUPER, ACT_TILE_ALL),
    (KEY_T, MODIFIER_SUPER | MODIFIER_SHIFT, ACT_AUTO_TOGGLE),
    // Universal laptop hardware brightness, fallback Super+F5/F6 brightness & audio keys
    (KEY_BRIGHTNESSDOWN, 0, ACT_BRIGHTNESS_DOWN),
    (KEY_BRIGHTNESSUP, 0, ACT_BRIGHTNESS_UP),
    (KEY_BRIGHTNESSDOWN, MODIFIER_SHIFT, ACT_BRIGHTNESS_DOWN),
    (KEY_BRIGHTNESSUP, MODIFIER_SHIFT, ACT_BRIGHTNESS_UP),
    (KEY_F5, MODIFIER_SUPER, ACT_BRIGHTNESS_DOWN),
    (KEY_F6, MODIFIER_SUPER, ACT_BRIGHTNESS_UP),
    (KEY_MUTE, 0, ACT_VOLUME_MUTE),
    (KEY_VOLUMEDOWN, 0, ACT_VOLUME_DOWN),
    (KEY_VOLUMEUP, 0, ACT_VOLUME_UP),
    (KEY_MICMUTE, 0, ACT_VOLUME_MIC_MUTE),
    (KEY_MUTE, MODIFIER_SHIFT, ACT_VOLUME_MUTE),
    (KEY_VOLUMEDOWN, MODIFIER_SHIFT, ACT_VOLUME_DOWN),
    (KEY_VOLUMEUP, MODIFIER_SHIFT, ACT_VOLUME_UP),
    (KEY_MICMUTE, MODIFIER_SHIFT, ACT_VOLUME_MIC_MUTE),
    (KEY_F1, MODIFIER_SUPER, ACT_VOLUME_MUTE),
    (KEY_F2, MODIFIER_SUPER, ACT_VOLUME_DOWN),
    (KEY_F3, MODIFIER_SUPER, ACT_VOLUME_UP),
    (KEY_F4, MODIFIER_SUPER, ACT_VOLUME_MIC_MUTE),
];

pub(crate) unsafe fn install_keybindings_and_ipc(st: &mut WmState, compositor: *mut c_void) {
    if KEYBINDINGS_INSTALLED.swap(true, Ordering::AcqRel) {
        return;
    }
    INSTALLING_OWN_BINDINGS.store(true, Ordering::Release);
    if let Some(add_mod) = st.api.add_modifier_binding {
        add_mod(
            compositor,
            MODIFIER_SUPER,
            on_super_modifier_tap,
            ptr::null_mut(),
        );
    }
    if let Some(add_key) = st.api.add_key_binding {
        for &(key, mods, act) in KEY_BINDING_TABLE {
            add_key(compositor, key, mods, on_key_binding, act as *mut c_void);
        }
    }
    INSTALLING_OWN_BINDINGS.store(false, Ordering::Release);

    setup_ipc_socket(st);
    log_wm(st, "BesOS WM & universal keyboard shortcuts initialized (Super/Super+Space/Ctrl+Esc/Alt+F1, Super+E/T/L/D/Q/M/Arrows/G, Ctrl+Alt+E/T/L/D/Tab/Arrows/Del, Alt+Tab/Esc/F4/F9/F10, Ctrl+Shift+Esc, Print, Media/Brightness)");
}
