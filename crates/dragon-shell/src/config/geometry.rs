//! Panel/dock dimension computation, desktop reserved margins, and slot/tray hit-testing.

use super::{
    BesTaskbarState, PanelDimensions, BES_MODE_DOCK, BES_MODE_FLOATING, BES_POS_BOTTOM,
    BES_POS_LEFT, BES_POS_RIGHT, BES_POS_TOP,
};

/// Returns the linear extent reserved between the Start button and pinned apps for the
/// morphing `[ ━━ • • • ]` workspace pills (shared by slot geometry & Cairo renderer).
pub fn workspace_pills_reserve(taskbar: &BesTaskbarState, num_workspaces: usize) -> f64 {
    if !taskbar.is_bar_mode() || num_workspaces < 2 {
        return 0.0;
    }
    let n = num_workspaces.clamp(2, 8);
    let s = taskbar.scale;
    let strip = 16.0 * s + 22.0 * s + ((n - 1) as f64) * 13.0 * s;
    strip + 12.0 * s
}

/// Returns reserved desktop edges `(top, bottom, left, right)` for placing desktop icons cleanly.
pub fn get_desktop_reserved_margins(taskbar: &BesTaskbarState) -> (i32, i32, i32, i32) {
    let margin = (8.0 * taskbar.scale + 0.5) as i32;
    let total_thick = if taskbar.auto_hide {
        6
    } else if taskbar.mode == BES_MODE_DOCK {
        taskbar.size_px + margin * 2
    } else if taskbar.mode == BES_MODE_FLOATING {
        taskbar.size_px + margin
    } else {
        taskbar.size_px
    };
    match taskbar.position {
        BES_POS_BOTTOM => (0, total_thick, 0, 0),
        BES_POS_TOP => (total_thick, 0, 0, 0),
        BES_POS_LEFT => (0, 0, total_thick, 0),
        BES_POS_RIGHT => (0, 0, 0, total_thick),
        _ => (0, total_thick, 0, 0),
    }
}

pub fn is_in_trash_region(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
    x: i32,
    y: i32,
) -> bool {
    let (_, bot_m, _, right_m) = get_desktop_reserved_margins(taskbar);
    let tx = desktop_w - right_m - 96 - 20;
    let ty = desktop_h - bot_m - 108;
    x >= tx - 12 && x <= tx + 96 + 12 && y >= ty - 12 && y <= ty + 100
}

pub fn compute_panel_dimensions(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
    pointer_on_panel: bool,
    menu_open: bool,
) -> PanelDimensions {
    compute_panel_dimensions_full(taskbar, desktop_w, desktop_h, pointer_on_panel, menu_open, 2, 0, false)
}

/// Computes Wayland panel surface `(pw, ph)` and painted bar bounds `(px, py, dw, dh)`.
/// When `mode == BES_MODE_FLOATING` and `docked == false`, the bar floats `8px` inside the
/// screen edge; when `docked == true` (any visible maximized window), it flattens edge-to-edge.
#[allow(clippy::too_many_arguments)]
pub fn compute_panel_dimensions_full(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
    pointer_on_panel: bool,
    menu_open: bool,
    pinned_count: usize,
    extra_windows: usize,
    docked: bool,
) -> PanelDimensions {
    let horiz = taskbar.position == BES_POS_BOTTOM || taskbar.position == BES_POS_TOP;
    let s = taskbar.scale;
    let bar = taskbar.size_px;
    let margin = (8.0 * s + 0.5) as i32;
    let hidden_strip = taskbar.auto_hide && !pointer_on_panel && !menu_open;

    if hidden_strip {
        let pw = if horiz { desktop_w } else { 6 };
        let ph = if horiz { 6 } else { desktop_h };
        return PanelDimensions { pw, ph, px: 0, py: 0, dw: pw, dh: ph };
    }

    if taskbar.mode == BES_MODE_DOCK {
        let thick = bar + margin * 2;
        let pw = if horiz { desktop_w } else { thick };
        let ph = if horiz { thick } else { desktop_h };
        let total_fixed_slots = (1 + pinned_count).clamp(1, 16) as i32;
        let slot = taskbar.icon_px + (12.0 * s) as i32;
        let pad = (16.0 * s) as i32;
        let sep_w = (12.0 * s) as i32;
        let base_len = pad * 2 + slot * total_fixed_slots + sep_w + (8.0 * s) as i32;
        let max_len = if horiz {
            (desktop_w - 48).max(base_len)
        } else {
            (desktop_h - 48).max(base_len)
        };
        let extra_len = if extra_windows > 0 {
            sep_w + (extra_windows as i32) * (slot + (4.0 * s) as i32)
        } else {
            0
        };
        let island_len = (base_len + extra_len).min(max_len);
        if horiz {
            PanelDimensions {
                pw,
                ph,
                px: (desktop_w - island_len) / 2,
                py: margin,
                dw: island_len,
                dh: bar,
            }
        } else {
            PanelDimensions {
                pw,
                ph,
                px: margin,
                py: (desktop_h - island_len) / 2,
                dw: bar,
                dh: island_len,
            }
        }
    } else if taskbar.mode == BES_MODE_FLOATING && !docked {
        match taskbar.position {
            BES_POS_BOTTOM => PanelDimensions {
                pw: desktop_w,
                ph: bar + margin,
                px: margin,
                py: 0,
                dw: (desktop_w - margin * 2).max(160),
                dh: bar,
            },
            BES_POS_TOP => PanelDimensions {
                pw: desktop_w,
                ph: bar + margin,
                px: margin,
                py: margin,
                dw: (desktop_w - margin * 2).max(160),
                dh: bar,
            },
            BES_POS_LEFT => PanelDimensions {
                pw: bar + margin,
                ph: desktop_h,
                px: margin,
                py: margin,
                dw: bar,
                dh: (desktop_h - margin * 2).max(160),
            },
            _ => PanelDimensions {
                pw: bar + margin,
                ph: desktop_h,
                px: 0,
                py: margin,
                dw: bar,
                dh: (desktop_h - margin * 2).max(160),
            },
        }
    } else {
        let pw = if horiz { desktop_w } else { bar };
        let ph = if horiz { bar } else { desktop_h };
        PanelDimensions { pw, ph, px: 0, py: 0, dw: pw, dh: ph }
    }
}

pub fn get_panel_slot_rect(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
    pointer_on_panel: bool,
    menu_open: bool,
    idx: usize,
) -> (f64, f64, f64, f64) {
    get_panel_slot_rect_full(taskbar, desktop_w, desktop_h, pointer_on_panel, menu_open, 2, 0, false, 4, idx)
}

#[allow(clippy::too_many_arguments)]
pub fn get_panel_slot_rect_full(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
    pointer_on_panel: bool,
    menu_open: bool,
    pinned_count: usize,
    extra_windows: usize,
    docked: bool,
    num_workspaces: usize,
    idx: usize,
) -> (f64, f64, f64, f64) {
    let dim = compute_panel_dimensions_full(
        taskbar,
        desktop_w,
        desktop_h,
        pointer_on_panel,
        menu_open,
        pinned_count,
        extra_windows,
        docked,
    );
    let horiz = taskbar.position == BES_POS_BOTTOM || taskbar.position == BES_POS_TOP;
    let s = taskbar.scale;
    let max_slot = ((if horiz { dim.dh } else { dim.dw }) as f64 - 4.0 * s).max(24.0);
    let slot = if taskbar.mode == BES_MODE_FLOATING {
        (taskbar.icon_px as f64 + 8.0 * s).min(max_slot)
    } else {
        (taskbar.icon_px as f64 + 10.0 * s).min(max_slot)
    };
    let pad = if taskbar.mode == BES_MODE_DOCK {
        14.0 * s
    } else {
        8.0 * s
    };
    let ws_reserve = workspace_pills_reserve(taskbar, num_workspaces);

    let offset = if idx == 0 {
        pad
    } else if taskbar.mode == BES_MODE_DOCK {
        pad + (idx as f64) * (slot + 4.0 * s) + 12.0 * s
    } else if ws_reserve > 0.0 {
        pad + slot + ws_reserve + ((idx - 1) as f64) * (slot + 4.0 * s)
    } else {
        pad + (idx as f64) * (slot + 4.0 * s) + 4.0 * s
    };

    if horiz {
        let rx = dim.px as f64 + offset;
        let ry = dim.py as f64 + (dim.dh as f64 - slot) * 0.5;
        (rx, ry, slot, slot)
    } else {
        let rx = dim.px as f64 + (dim.dw as f64 - slot) * 0.5;
        let ry = dim.py as f64 + offset;
        (rx, ry, slot, slot)
    }
}

pub fn hit_test_panel_slot(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
    pointer_on_panel: bool,
    menu_open: bool,
    x: i32,
    y: i32,
) -> i32 {
    hit_test_panel_slot_full(taskbar, desktop_w, desktop_h, pointer_on_panel, menu_open, 2, 0, false, 4, x, y)
}

#[allow(clippy::too_many_arguments)]
pub fn hit_test_panel_slot_full(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
    pointer_on_panel: bool,
    menu_open: bool,
    pinned_count: usize,
    extra_windows: usize,
    docked: bool,
    num_workspaces: usize,
    x: i32,
    y: i32,
) -> i32 {
    let total = (1 + pinned_count).min(16);
    for i in 0..total {
        let (rx, ry, rw, rh) = get_panel_slot_rect_full(
            taskbar,
            desktop_w,
            desktop_h,
            pointer_on_panel,
            menu_open,
            pinned_count,
            extra_windows,
            docked,
            num_workspaces,
            i,
        );
        if (x as f64) >= rx
            && (x as f64) <= rx + rw
            && (y as f64) >= ry
            && (y as f64) <= ry + rh
        {
            return i as i32;
        }
    }
    -1
}

/// Returns true when panel-local coordinates `(x, y)` hit the taskbar network status tray item.
pub fn is_in_panel_network_tray(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
    pointer_on_panel: bool,
    menu_open: bool,
    x: i32,
    y: i32,
) -> bool {
    if !taskbar.is_bar_mode() {
        return false;
    }
    let dim = compute_panel_dimensions(taskbar, desktop_w, desktop_h, pointer_on_panel, menu_open);
    let horiz = taskbar.position == BES_POS_BOTTOM || taskbar.position == BES_POS_TOP;
    let s = taskbar.scale;
    if horiz {
        let right = (dim.px + dim.dw) as f64;
        let x_start = (right - 295.0 * s).max(200.0 * s);
        let x_end = right - 165.0 * s;
        (x as f64) >= x_start && (x as f64) <= x_end && y >= dim.py && y <= dim.py + dim.dh
    } else {
        let cy = (dim.py + dim.dh) as f64 - 62.0 * s;
        x >= dim.px
            && x <= dim.px + dim.dw
            && (y as f64) >= cy - 16.0 * s
            && (y as f64) <= cy + 16.0 * s
    }
}

/// Returns true when desktop coordinates `(x, y)` hit the connection icon in the top-right
/// transparent status panel shown in Floating Dock mode.
pub fn is_in_dock_transparent_panel_network_tray(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    x: i32,
    y: i32,
) -> bool {
    if taskbar.mode != BES_MODE_DOCK {
        return false;
    }
    let (_, _, _, right_m) = get_desktop_reserved_margins(taskbar);
    let s_tray = taskbar.scale.clamp(1.0, 1.35);
    let pill_h = 34.0 * s_tray;
    let pill_y = 14.0;
    let pill_right = desktop_w as f64 - right_m as f64 - 18.0;
    let net_x_start = pill_right - 305.0 * s_tray;
    let net_x_end = pill_right - 175.0 * s_tray;
    (x as f64) >= net_x_start
        && (x as f64) <= net_x_end
        && (y as f64) >= pill_y - 2.0
        && (y as f64) <= pill_y + pill_h + 2.0
}

/// Returns true when panel-local coordinates `(x, y)` hit the taskbar Bluetooth tray icon
/// (only visible when Bluetooth radio is ON).
#[allow(clippy::too_many_arguments)]
pub fn is_in_panel_bluetooth_tray(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
    pointer_on_panel: bool,
    menu_open: bool,
    bt_on: bool,
    x: i32,
    y: i32,
) -> bool {
    if !bt_on || !taskbar.is_bar_mode() {
        return false;
    }
    let dim = compute_panel_dimensions(taskbar, desktop_w, desktop_h, pointer_on_panel, menu_open);
    let horiz = taskbar.position == BES_POS_BOTTOM || taskbar.position == BES_POS_TOP;
    let s = taskbar.scale;
    if horiz {
        let right = (dim.px + dim.dw) as f64;
        let x_start = (right - 332.0 * s).max(180.0 * s);
        let x_end = right - 296.0 * s;
        (x as f64) >= x_start && (x as f64) <= x_end && y >= dim.py && y <= dim.py + dim.dh
    } else {
        let cy = (dim.py + dim.dh) as f64 - 84.0 * s;
        x >= dim.px
            && x <= dim.px + dim.dw
            && (y as f64) >= cy - 14.0 * s
            && (y as f64) <= cy + 14.0 * s
    }
}

/// Returns true when desktop coordinates `(x, y)` hit the Bluetooth icon in the top-right
/// transparent status panel shown in Floating Dock mode (only visible when Bluetooth is ON).
pub fn is_in_dock_transparent_panel_bluetooth_tray(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    bt_on: bool,
    x: i32,
    y: i32,
) -> bool {
    if !bt_on || taskbar.mode != BES_MODE_DOCK {
        return false;
    }
    let (_, _, _, right_m) = get_desktop_reserved_margins(taskbar);
    let s_tray = taskbar.scale.clamp(1.0, 1.35);
    let pill_h = 34.0 * s_tray;
    let pill_y = 14.0;
    let pill_right = desktop_w as f64 - right_m as f64 - 18.0;
    let bt_x_start = pill_right - 342.0 * s_tray;
    let bt_x_end = pill_right - 306.0 * s_tray;
    (x as f64) >= bt_x_start
        && (x as f64) <= bt_x_end
        && (y as f64) >= pill_y - 2.0
        && (y as f64) <= pill_y + pill_h + 2.0
}
