//! Unified Quick Settings Popover geometry, state, hit-testing, and slider math.

pub(crate) mod actions;
mod glyphs;
pub(crate) mod hook;
pub mod render;
#[cfg(test)]
mod tests;

use crate::config::{
    BesTaskbarState, PanelDimensions, BES_MODE_DOCK, BES_POS_BOTTOM, BES_POS_LEFT, BES_POS_TOP,
};
use crate::wl_call::BesShmBuf;
use std::ffi::c_void;

pub const QS_W: i32 = 356;
pub const QS_H: i32 = 336;
pub const QS_RADIUS: f64 = 16.0;

pub const QS_PAD_X: i32 = 16;
pub const QS_HDR_Y: i32 = 12;
pub const QS_HDR_H: i32 = 26;
pub const QS_GLASS_CHIP_W: i32 = 88;
pub const QS_GLASS_CHIP_X: i32 = QS_W - QS_PAD_X - QS_GLASS_CHIP_W;

pub const QS_GRID_Y: i32 = 48;
pub const QS_TILE_W: i32 = 156;
pub const QS_TILE_H: i32 = 54;
pub const QS_TILE_GAP: i32 = 12;

pub const QS_VOL_ROW_Y: i32 = 180;
pub const QS_BRIGHT_ROW_Y: i32 = 228;
pub const QS_SLIDER_ROW_H: i32 = 38;
pub const QS_MUTE_BTN_X: i32 = 16;
pub const QS_MUTE_BTN_W: i32 = 30;
pub const QS_SLIDER_X: i32 = 54;
pub const QS_SLIDER_W: i32 = 238;

pub const QS_FOOTER_Y: i32 = 282;
pub const QS_FOOTER_BTN_Y: i32 = 290;
pub const QS_FOOTER_BTN_SZ: i32 = 32;
pub const QS_POWER_BTN_X: i32 = QS_W - QS_PAD_X - QS_FOOTER_BTN_SZ;
pub const QS_LOCK_BTN_X: i32 = QS_POWER_BTN_X - 8 - QS_FOOTER_BTN_SZ;
pub const QS_SETTINGS_BTN_X: i32 = QS_LOCK_BTN_X - 8 - QS_FOOTER_BTN_SZ;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QsSlider {
    Volume,
    Brightness,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QsHit {
    None,
    ToggleGlass,
    ToggleWifi,
    ToggleBluetooth,
    ToggleNightLight,
    ToggleDarkMode,
    VolMute,
    VolSlider,
    BrightSlider,
    OpenSettings,
    LockScreen,
    PowerMenu,
}

pub(crate) struct QuickSettingsState {
    pub(crate) surface: *mut c_void,
    pub(crate) subsurface: *mut c_void,
    pub(crate) shm: [BesShmBuf; 2],
    pub(crate) buf_idx: usize,
    pub(crate) open: bool,
    pub(crate) tray_pill_hovered: bool,
    pub(crate) night_light_on: bool,
    pub(crate) brightness_pct: i32,
    pub(crate) hover: QsHit,
    pub(crate) dragging_slider: Option<QsSlider>,
    pub(crate) scroll_accum: i32,
    pub(crate) screen_origin: (i32, i32),
}

impl QuickSettingsState {
    pub(crate) const fn empty() -> Self {
        let null = std::ptr::null_mut();
        Self {
            surface: null,
            subsurface: null,
            shm: [BesShmBuf::empty(), BesShmBuf::empty()],
            buf_idx: 0,
            open: false,
            tray_pill_hovered: false,
            night_light_on: false,
            brightness_pct: 100,
            hover: QsHit::None,
            dragging_slider: None,
            scroll_accum: 0,
            screen_origin: (0, 0),
        }
    }
}

/// Computes logical screen `(x, y)` for the Quick Settings popover anchored `8px` from the
/// active panel edge (or top-right pill in Dock mode), clamped inside the desktop viewport.
pub fn compute_quick_settings_origin(
    taskbar: &BesTaskbarState,
    dim: PanelDimensions,
    desktop_w: i32,
    desktop_h: i32,
) -> (i32, i32) {
    let margin = 8;
    let (raw_x, raw_y) = if taskbar.mode == BES_MODE_DOCK {
        (desktop_w - QS_W - 18, 56)
    } else {
        match taskbar.position {
            BES_POS_BOTTOM => {
                let right_edge = (dim.px + dim.dw).min(desktop_w - margin);
                let top_edge = (desktop_h - dim.ph).max(0) + dim.py;
                (right_edge - QS_W, top_edge - QS_H - margin)
            }
            BES_POS_TOP => {
                let right_edge = (dim.px + dim.dw).min(desktop_w - margin);
                let bot_edge = dim.py + dim.dh;
                (right_edge - QS_W, bot_edge + margin)
            }
            BES_POS_LEFT => (dim.px + dim.dw + margin, desktop_h - QS_H - margin),
            _ => {
                let left_edge = (desktop_w - dim.pw).max(0) + dim.px;
                (left_edge - QS_W - margin, desktop_h - QS_H - margin)
            }
        }
    };
    let max_x = (desktop_w - QS_W - margin).max(margin);
    let max_y = (desktop_h - QS_H - margin).max(margin);
    (raw_x.clamp(margin, max_x), raw_y.clamp(margin, max_y))
}

/// Returns tile rectangle `(x, y, w, h)` for 2×2 grid index `0..4`.
#[inline]
pub const fn qs_tile_rect(index: usize) -> (i32, i32, i32, i32) {
    let col = (index % 2) as i32;
    let row = (index / 2) as i32;
    let x = QS_PAD_X + col * (QS_TILE_W + QS_TILE_GAP);
    let y = QS_GRID_Y + row * (QS_TILE_H + QS_TILE_GAP);
    (x, y, QS_TILE_W, QS_TILE_H)
}

/// Maps pointer X inside a slider track to a clamped percentage in `min_pct..=max_pct`.
pub fn slider_x_to_pct(x: i32, min_pct: i32, max_pct: i32) -> i32 {
    if QS_SLIDER_W <= 0 || max_pct <= min_pct {
        return min_pct;
    }
    let rel = ((x - QS_SLIDER_X) as f64 / (QS_SLIDER_W as f64)).clamp(0.0, 1.0);
    let val = min_pct as f64 + rel * (max_pct - min_pct) as f64;
    (val.round() as i32).clamp(min_pct, max_pct)
}

/// Performs hit-testing in Quick Settings local surface coordinates.
pub fn hit_test_quick_settings(x: i32, y: i32) -> QsHit {
    if !(0..=QS_W).contains(&x) || !(0..=QS_H).contains(&y) {
        return QsHit::None;
    }

    if (QS_GLASS_CHIP_X..=QS_GLASS_CHIP_X + QS_GLASS_CHIP_W).contains(&x)
        && (QS_HDR_Y..=QS_HDR_Y + QS_HDR_H).contains(&y)
    {
        return QsHit::ToggleGlass;
    }

    let tiles = [
        QsHit::ToggleWifi,
        QsHit::ToggleBluetooth,
        QsHit::ToggleNightLight,
        QsHit::ToggleDarkMode,
    ];
    for (idx, hit) in tiles.into_iter().enumerate() {
        let (tx, ty, tw, th) = qs_tile_rect(idx);
        if (tx..=tx + tw).contains(&x) && (ty..=ty + th).contains(&y) {
            return hit;
        }
    }

    if (QS_VOL_ROW_Y..=QS_VOL_ROW_Y + QS_SLIDER_ROW_H).contains(&y) {
        if (QS_MUTE_BTN_X..=QS_MUTE_BTN_X + QS_MUTE_BTN_W).contains(&x) {
            return QsHit::VolMute;
        }
        if (QS_SLIDER_X - 6..=QS_SLIDER_X + QS_SLIDER_W + 6).contains(&x) {
            return QsHit::VolSlider;
        }
    }

    if (QS_BRIGHT_ROW_Y..=QS_BRIGHT_ROW_Y + QS_SLIDER_ROW_H).contains(&y)
        && (QS_SLIDER_X - 6..=QS_SLIDER_X + QS_SLIDER_W + 6).contains(&x)
    {
        return QsHit::BrightSlider;
    }

    if (QS_FOOTER_BTN_Y..=QS_FOOTER_BTN_Y + QS_FOOTER_BTN_SZ).contains(&y) {
        if (QS_SETTINGS_BTN_X..=QS_SETTINGS_BTN_X + QS_FOOTER_BTN_SZ).contains(&x) {
            return QsHit::OpenSettings;
        }
        if (QS_LOCK_BTN_X..=QS_LOCK_BTN_X + QS_FOOTER_BTN_SZ).contains(&x) {
            return QsHit::LockScreen;
        }
        if (QS_POWER_BTN_X..=QS_POWER_BTN_X + QS_FOOTER_BTN_SZ).contains(&x) {
            return QsHit::PowerMenu;
        }
    }

    QsHit::None
}
