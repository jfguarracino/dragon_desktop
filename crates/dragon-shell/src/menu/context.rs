//! Generalized BesOS Dynamic Rollout Context Menu & cascading submenu geometry/types.

use dragon_common::menu_catalog::MenuAppEntry;
use std::path::PathBuf;

pub const CTX_MENU_W: i32 = 256;
pub const CTX_MENU_H: i32 = 110;
pub const CTX_PAD_X: i32 = 8;
pub const CTX_PAD_Y: i32 = 8;
pub const CTX_ROW_H: i32 = 44;
pub const CTX_ROW_GAP: i32 = 6;
pub const CTX_HIT_NONE: i32 = -1;
pub const CTX_HIT_APPEARANCE: i32 = 0;
pub const CTX_HIT_DISPLAY: i32 = 1;

pub const DYN_CTX_W: i32 = 248;
pub const DYN_SUB_W: i32 = 230;
pub const DYN_CTX_PAD_X: i32 = 6;
pub const DYN_CTX_PAD_Y: i32 = 6;
pub const DYN_CTX_ROW_H: i32 = 30;
pub const DYN_CTX_ROW_GAP: i32 = 2;
pub const DYN_CTX_SEP_H: i32 = 9;

/// Action performed when a dynamic context menu row is clicked or confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CtxAction {
    OpenDesktopItem(String),
    OpenWithSubmenu(PathBuf),
    OpenWithApp {
        command: String,
        args: Vec<String>,
        working_dir: Option<PathBuf>,
    },
    CutPath(PathBuf),
    CopyPath(PathBuf),
    PasteInto(PathBuf),
    DuplicatePath(PathBuf),
    MoveToTrash(PathBuf),
    OpenTrash,
    EmptyTrash,
    NewFolder(PathBuf),
    NewTextFile(PathBuf),
    OpenInTerminal(PathBuf),
    OpenInAronnax(PathBuf),
    FileProperties(PathBuf),
    OpenApp { command: String, args: Vec<String> },
    OpenTaskbarSettings,
    OpenAppearance,
    OpenDisplaySettings,
    OpenSystemMonitor,
    OpenStartMenu,
    PinOrUnpinMenuApp(MenuAppEntry),
    PinOrUnpinBuiltinApp {
        app_id: String,
        title: String,
        command: String,
        icon_stem: String,
    },
    UnpinTaskbarApp(String),
    CreateDesktopLauncher(MenuAppEntry),
    ToggleFavourite(MenuAppEntry),
    AppProperties(String),
    UninstallApp(String),
    ToggleWindow(usize),
    CloseWindow(usize),
}

/// Single row entry inside a BesOS rollout context menu or cascading submenu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtxMenuItem {
    pub label: String,
    pub icon_png: Option<String>,
    pub enabled: bool,
    pub separator_before: bool,
    pub has_submenu: bool,
    pub action: CtxAction,
}

impl CtxMenuItem {
    pub fn new(label: impl Into<String>, action: CtxAction) -> Self {
        Self {
            label: label.into(),
            icon_png: None,
            enabled: true,
            separator_before: false,
            has_submenu: false,
            action,
        }
    }

    pub fn with_icon(mut self, png: impl Into<String>) -> Self {
        self.icon_png = Some(png.into());
        self
    }

    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn with_sep(mut self) -> Self {
        self.separator_before = true;
        self
    }

    pub fn with_submenu(mut self) -> Self {
        self.has_submenu = true;
        self
    }
}

/// Computed pixel geometry for a dynamic context menu surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtxMenuLayout {
    pub width: i32,
    pub height: i32,
    /// `(row_y, row_h)` for each item index `0..items.len()`.
    pub row_rects: Vec<(i32, i32)>,
    /// Y coordinates of horizontal separator lines.
    pub separator_ys: Vec<i32>,
}

/// Computes surface dimensions and per-row Y offsets for `items`.
pub fn compute_ctx_menu_layout(items: &[CtxMenuItem], width: i32) -> CtxMenuLayout {
    let mut y = DYN_CTX_PAD_Y;
    let mut row_rects = Vec::with_capacity(items.len());
    let mut separator_ys = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        if item.separator_before && idx > 0 {
            separator_ys.push(y + DYN_CTX_SEP_H / 2);
            y += DYN_CTX_SEP_H;
        }
        row_rects.push((y, DYN_CTX_ROW_H));
        y += DYN_CTX_ROW_H + DYN_CTX_ROW_GAP;
    }
    let height = (y - DYN_CTX_ROW_GAP + DYN_CTX_PAD_Y).max(DYN_CTX_ROW_H + DYN_CTX_PAD_Y * 2);
    CtxMenuLayout {
        width,
        height,
        row_rects,
        separator_ys,
    }
}

/// Hit-tests surface-local `(x, y)` against a computed [`CtxMenuLayout`].
/// Returns item index `0..items.len()` if inside an enabled row, else `CTX_HIT_NONE` (`-1`).
pub fn hit_test_ctx_layout(layout: &CtxMenuLayout, items: &[CtxMenuItem], x: i32, y: i32) -> i32 {
    if !(DYN_CTX_PAD_X..=(layout.width - DYN_CTX_PAD_X)).contains(&x) {
        return CTX_HIT_NONE;
    }
    for (idx, &(ry, rh)) in layout.row_rects.iter().enumerate() {
        if y >= ry && y < ry + rh {
            if items.get(idx).map(|it| it.enabled).unwrap_or(false) {
                return idx as i32;
            }
            return CTX_HIT_NONE;
        }
    }
    CTX_HIT_NONE
}

#[allow(clippy::too_many_arguments)]
fn clamp_ctx_origin(
    click_x: i32,
    click_y: i32,
    menu_w: i32,
    menu_h: i32,
    desktop_w: i32,
    desktop_h: i32,
    margins: (i32, i32, i32, i32),
    edge_pad: i32,
) -> (i32, i32, bool) {
    let (top_m, bot_m, left_m, right_m) = margins;
    let min_x = (left_m + edge_pad).min((desktop_w - menu_w - edge_pad).max(edge_pad));
    let max_x = (desktop_w - right_m - menu_w - edge_pad).max(min_x);
    let min_y = (top_m + edge_pad).min((desktop_h - menu_h - edge_pad).max(edge_pad));
    let max_y = (desktop_h - bot_m - menu_h - edge_pad).max(min_y);

    let raw_x = if click_x + menu_w <= desktop_w - right_m - edge_pad {
        click_x
    } else {
        click_x - menu_w
    };
    let (raw_y, roll_upward) = if click_y + menu_h <= desktop_h - bot_m - edge_pad {
        (click_y, false)
    } else {
        (click_y - menu_h, true)
    };

    (raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y), roll_upward)
}

/// Computes clamped `(x, y, roll_upward)` origin for the desktop right-click rollout menu.
pub fn compute_desktop_ctx_menu_origin(
    click_x: i32,
    click_y: i32,
    desktop_w: i32,
    desktop_h: i32,
    margins: (i32, i32, i32, i32),
) -> (i32, i32, bool) {
    clamp_ctx_origin(click_x, click_y, CTX_MENU_W, CTX_MENU_H, desktop_w, desktop_h, margins, 8)
}

/// Performs hit testing against the Desktop Background Right-Click Rollout Menu.
pub fn hit_test_desktop_ctx_menu(x: i32, y: i32) -> i32 {
    if !(CTX_PAD_X..=(CTX_MENU_W - CTX_PAD_X)).contains(&x) {
        return CTX_HIT_NONE;
    }
    let row0_y = CTX_PAD_Y;
    if y >= row0_y && y < row0_y + CTX_ROW_H {
        return CTX_HIT_APPEARANCE;
    }
    let row1_y = CTX_PAD_Y + CTX_ROW_H + CTX_ROW_GAP;
    if y >= row1_y && y < row1_y + CTX_ROW_H {
        return CTX_HIT_DISPLAY;
    }
    CTX_HIT_NONE
}

/// Computes clamped `(x, y, roll_upward)` screen origin for a dynamic rollout context menu.
#[allow(clippy::too_many_arguments)]
pub fn compute_dynamic_ctx_origin(
    click_x: i32,
    click_y: i32,
    menu_w: i32,
    menu_h: i32,
    desktop_w: i32,
    desktop_h: i32,
    margins: (i32, i32, i32, i32),
) -> (i32, i32, bool) {
    clamp_ctx_origin(click_x, click_y, menu_w, menu_h, desktop_w, desktop_h, margins, 6)
}

/// Computes clamped `(x, y)` screen origin for a cascading submenu anchored beside `anchor_row_y`.
#[allow(clippy::too_many_arguments)]
pub fn compute_submenu_origin(
    parent_x: i32,
    parent_y: i32,
    parent_w: i32,
    anchor_row_y: i32,
    sub_w: i32,
    sub_h: i32,
    desktop_w: i32,
    desktop_h: i32,
) -> (i32, i32) {
    let sx = if parent_x + parent_w + sub_w <= desktop_w - 6 {
        parent_x + parent_w - 2
    } else {
        (parent_x - sub_w + 2).max(6)
    };
    let sy = (parent_y + anchor_row_y - DYN_CTX_PAD_Y)
        .clamp(6, (desktop_h - sub_h - 6).max(6));
    (sx, sy)
}
