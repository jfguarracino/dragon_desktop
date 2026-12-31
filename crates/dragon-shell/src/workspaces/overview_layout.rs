//! Interactive 2×2 Workspace Miniatures Overview layout, hit-testing, drag-and-drop & keyboard nav.

use crate::xdg_kbd::MenuKeyAction;
use dragon_common::window_layout::WorkspaceWindowSnapshot;

pub const WS_OV_ANIM_MS: u64 = 160;
pub const OVERVIEW_DRAG_THRESHOLD_PX: f64 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkspaceCardRect {
    pub workspace: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub thumb_x: f64,
    pub thumb_y: f64,
    pub thumb_w: f64,
    pub thumb_h: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiniWindowRect {
    pub dsurf_id: usize,
    pub workspace: usize,
    pub minimized: bool,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverviewHit {
    Backdrop,
    Workspace(usize),
    Window { workspace: usize, dsurf_id: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverviewKeyOutcome {
    NoOp,
    Select(usize),
    Activate(usize),
    Close,
}

/// Active pointer drag state for moving an open or minimized window between workspaces
/// inside the 2×2 Workspace Miniatures Overview (`Ctrl+Alt+Up`).
#[derive(Clone, Debug, PartialEq)]
pub struct OverviewDragState {
    pub dsurf_id: usize,
    pub source_workspace: usize,
    pub minimized: bool,
    pub start_x: f64,
    pub start_y: f64,
    pub cur_x: f64,
    pub cur_y: f64,
    pub grab_offset_x: f64,
    pub grab_offset_y: f64,
    pub ghost_w: f64,
    pub ghost_h: f64,
    pub dragging: bool,
    pub target_workspace: Option<usize>,
}

/// Resolution of a mouse-up event when an overview window press/drag finishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverviewDropOutcome {
    ClickWindow {
        workspace: usize,
        dsurf_id: usize,
    },
    MoveWindow {
        dsurf_id: usize,
        from_workspace: usize,
        to_workspace: usize,
    },
    Cancel,
}

/// Computes responsive 2×2 workspace miniature card rectangles centered in `(screen_w, screen_h)`.
pub fn compute_overview_layout(
    screen_w: i32,
    screen_h: i32,
    out_w: i32,
    out_h: i32,
    num_workspaces: usize,
) -> Vec<WorkspaceCardRect> {
    let count = num_workspaces.clamp(1, 4);
    let sw = screen_w.max(640) as f64;
    let sh = screen_h.max(480) as f64;
    let aspect = (out_w.max(320) as f64) / (out_h.max(240) as f64);

    let cols = if count <= 1 { 1 } else { 2 };
    let rows = count.div_ceil(cols);

    let header_h = 84.0;
    let bottom_pad = 38.0;
    let side_pad = (sw * 0.055).clamp(36.0, 96.0);
    let gap_x = 26.0;
    let gap_y = 22.0;
    let card_pad = 8.0;
    let footer_h = 34.0;

    let avail_w = (sw - side_pad * 2.0 - gap_x * (cols as f64 - 1.0)).max(240.0);
    let avail_h = (sh - header_h - bottom_pad - gap_y * (rows as f64 - 1.0)).max(200.0);

    let max_card_w = (avail_w / cols as f64).min(540.0);
    let max_card_h = (avail_h / rows as f64).min(360.0);

    let max_thumb_w = (max_card_w - card_pad * 2.0).max(160.0);
    let max_thumb_h = (max_card_h - card_pad * 2.0 - footer_h).max(100.0);

    let (thumb_w, thumb_h) = if max_thumb_w / aspect <= max_thumb_h {
        (max_thumb_w, max_thumb_w / aspect)
    } else {
        (max_thumb_h * aspect, max_thumb_h)
    };

    let card_w = thumb_w + card_pad * 2.0;
    let card_h = thumb_h + card_pad * 2.0 + footer_h;

    let total_grid_w = card_w * cols as f64 + gap_x * (cols as f64 - 1.0);
    let total_grid_h = card_h * rows as f64 + gap_y * (rows as f64 - 1.0);
    let start_x = (sw - total_grid_w) * 0.5;
    let start_y = header_h + ((sh - header_h - bottom_pad) - total_grid_h).max(0.0) * 0.5;

    let mut cards = Vec::with_capacity(count);
    for idx in 0..count {
        let c = idx % cols;
        let r = idx / cols;
        let x = start_x + c as f64 * (card_w + gap_x);
        let y = start_y + r as f64 * (card_h + gap_y);
        cards.push(WorkspaceCardRect {
            workspace: idx,
            x,
            y,
            w: card_w,
            h: card_h,
            thumb_x: x + card_pad,
            thumb_y: y + card_pad,
            thumb_w,
            thumb_h,
        });
    }
    cards
}

/// Computes scaled miniature rectangles for every window belonging to `card.workspace`.
pub fn compute_window_miniature_rects(
    card: &WorkspaceCardRect,
    windows: &[WorkspaceWindowSnapshot],
    out_w: i32,
    out_h: i32,
) -> Vec<MiniWindowRect> {
    let ow = out_w.max(320) as f64;
    let oh = out_h.max(240) as f64;
    let sx = card.thumb_w / ow;
    let sy = card.thumb_h / oh;

    let mut rects = Vec::new();
    let mut minimized_list: Vec<&WorkspaceWindowSnapshot> = Vec::new();

    for w in windows {
        if w.workspace != card.workspace {
            continue;
        }
        if w.minimized {
            minimized_list.push(w);
            continue;
        }
        let mw = (w.width as f64 * sx).clamp(52.0, card.thumb_w - 8.0);
        let mh = (w.height as f64 * sy).clamp(36.0, card.thumb_h - 18.0);
        let mx = (card.thumb_x + w.x as f64 * sx).clamp(
            card.thumb_x + 4.0,
            (card.thumb_x + card.thumb_w - mw - 4.0).max(card.thumb_x + 4.0),
        );
        let my = (card.thumb_y + w.y as f64 * sy).clamp(
            card.thumb_y + 4.0,
            (card.thumb_y + card.thumb_h - mh - 14.0).max(card.thumb_y + 4.0),
        );
        rects.push(MiniWindowRect {
            dsurf_id: w.dsurf_id,
            workspace: w.workspace,
            minimized: false,
            x: mx,
            y: my,
            w: mw,
            h: mh,
        });
    }

    if !minimized_list.is_empty() {
        let chip_h = 22.0;
        let chip_gap = 6.0;
        let max_chips = minimized_list.len().min(5);
        let chip_w =
            ((card.thumb_w - 16.0 - chip_gap * (max_chips as f64 - 1.0)) / max_chips as f64)
                .clamp(54.0, 148.0);
        let chip_y = card.thumb_y + card.thumb_h - chip_h - 14.0;
        let mut cx = card.thumb_x + 8.0;
        for w in minimized_list.into_iter().take(max_chips) {
            rects.push(MiniWindowRect {
                dsurf_id: w.dsurf_id,
                workspace: w.workspace,
                minimized: true,
                x: cx,
                y: chip_y,
                w: chip_w,
                h: chip_h,
            });
            cx += chip_w + chip_gap;
        }
    }

    rects
}

/// Returns the topmost [`MiniWindowRect`] under cursor `(mx, my)`, if any.
pub fn find_window_miniature_at(
    cards: &[WorkspaceCardRect],
    windows: &[WorkspaceWindowSnapshot],
    out_w: i32,
    out_h: i32,
    mx: f64,
    my: f64,
) -> Option<MiniWindowRect> {
    for card in cards {
        if mx >= card.x && mx <= card.x + card.w && my >= card.y && my <= card.y + card.h {
            let minis = compute_window_miniature_rects(card, windows, out_w, out_h);
            for m in minis.into_iter().rev() {
                if mx >= m.x && mx <= m.x + m.w && my >= m.y && my <= m.y + m.h {
                    return Some(m);
                }
            }
            return None;
        }
    }
    None
}

/// Returns the workspace index whose card contains `(mx, my)`, if any.
pub fn hit_test_workspace_card(cards: &[WorkspaceCardRect], mx: f64, my: f64) -> Option<usize> {
    cards
        .iter()
        .find(|c| mx >= c.x && mx <= c.x + c.w && my >= c.y && my <= c.y + c.h)
        .map(|c| c.workspace)
}

/// Initializes a potential drag gesture when the user presses down on a window miniature.
pub fn begin_overview_drag(mini: MiniWindowRect, mx: f64, my: f64) -> OverviewDragState {
    OverviewDragState {
        dsurf_id: mini.dsurf_id,
        source_workspace: mini.workspace,
        minimized: mini.minimized,
        start_x: mx,
        start_y: my,
        cur_x: mx,
        cur_y: my,
        grab_offset_x: (mx - mini.x).clamp(8.0, (mini.w - 8.0).max(8.0)),
        grab_offset_y: (my - mini.y).clamp(6.0, (mini.h - 6.0).max(6.0)),
        ghost_w: mini.w,
        ghost_h: mini.h,
        dragging: false,
        target_workspace: Some(mini.workspace),
    }
}

/// Computes the clamped `(x, y, w, h)` drag ghost rectangle while proportionally scaling
/// `grab_offset_x` / `grab_offset_y` so large or maximized windows stay locked directly under
/// the mouse cursor instead of detaching by 100–200px.
pub fn compute_drag_ghost_rect(
    d: &OverviewDragState,
    screen_w: i32,
    screen_h: i32,
) -> (f64, f64, f64, f64) {
    let gw = d.ghost_w.clamp(84.0, 260.0);
    let gh = if d.minimized {
        d.ghost_h.clamp(28.0, 44.0)
    } else {
        d.ghost_h.clamp(56.0, 180.0)
    };
    let sx = gw / d.ghost_w.max(1.0);
    let sy = gh / d.ghost_h.max(1.0);
    let eff_ox = (d.grab_offset_x * sx).clamp(12.0, (gw - 12.0).max(12.0));
    let eff_oy = (d.grab_offset_y * sy).clamp(8.0, (gh - 8.0).max(8.0));
    let gx = (d.cur_x - eff_ox).clamp(6.0, (screen_w as f64 - gw - 6.0).max(6.0));
    let gy = (d.cur_y - eff_oy).clamp(6.0, (screen_h as f64 - gh - 6.0).max(6.0));
    (gx, gy, gw, gh)
}

/// Resolves the drop-target workspace for an active drag at `(mx, my)`:
/// checks an exact cursor hit first, then falls back to the workspace card with the largest
/// intersection with the drag ghost (>= 20% of ghost area) so drops near the gap between cards
/// smoothly land on the intended desktop instead of spuriously cancelling.
pub fn resolve_drop_target_workspace(
    drag: &OverviewDragState,
    cards: &[WorkspaceCardRect],
    mx: f64,
    my: f64,
) -> Option<usize> {
    if let Some(exact) = hit_test_workspace_card(cards, mx, my) {
        return Some(exact);
    }
    let mut probe = drag.clone();
    probe.cur_x = mx;
    probe.cur_y = my;
    let max_x = cards
        .iter()
        .map(|c| (c.x + c.w).ceil() as i32)
        .max()
        .unwrap_or(1280)
        + 64;
    let max_y = cards
        .iter()
        .map(|c| (c.y + c.h).ceil() as i32)
        .max()
        .unwrap_or(800)
        + 64;
    let (gx, gy, gw, gh) = compute_drag_ghost_rect(&probe, max_x, max_y);
    let min_area = gw * gh * 0.20;
    let mut best: Option<(usize, f64)> = None;
    for card in cards {
        let ix = (gx + gw).min(card.x + card.w) - gx.max(card.x);
        let iy = (gy + gh).min(card.y + card.h) - gy.max(card.y);
        if ix > 0.0 && iy > 0.0 {
            let area = ix * iy;
            if area >= min_area && best.is_none_or(|(_, ba)| area > ba) {
                best = Some((card.workspace, area));
            }
        }
    }
    best.map(|(ws, _)| ws)
}

/// Updates an in-flight overview window drag as the pointer moves.
/// Returns `true` when the overview needs a redraw.
pub fn update_overview_drag(
    drag: &mut OverviewDragState,
    cards: &[WorkspaceCardRect],
    mx: f64,
    my: f64,
) -> bool {
    let was_dragging = drag.dragging;
    drag.cur_x = mx;
    drag.cur_y = my;
    if !drag.dragging && (mx - drag.start_x).hypot(my - drag.start_y) >= OVERVIEW_DRAG_THRESHOLD_PX
    {
        drag.dragging = true;
    }
    drag.target_workspace = resolve_drop_target_workspace(drag, cards, mx, my);
    drag.dragging || was_dragging
}

/// Resolves mouse button release after pressing/dragging a window miniature.
pub fn finish_overview_drag(
    drag: OverviewDragState,
    cards: &[WorkspaceCardRect],
    mx: f64,
    my: f64,
) -> OverviewDropOutcome {
    if !drag.dragging {
        return OverviewDropOutcome::ClickWindow {
            workspace: drag.source_workspace,
            dsurf_id: drag.dsurf_id,
        };
    }
    match resolve_drop_target_workspace(&drag, cards, mx, my) {
        Some(target_ws) if target_ws != drag.source_workspace => OverviewDropOutcome::MoveWindow {
            dsurf_id: drag.dsurf_id,
            from_workspace: drag.source_workspace,
            to_workspace: target_ws,
        },
        _ => OverviewDropOutcome::Cancel,
    }
}

/// Hit-tests cursor coordinates `(mx, my)` against the Workspace Overview layout and miniatures.
pub fn hit_test_overview(
    cards: &[WorkspaceCardRect],
    windows: &[WorkspaceWindowSnapshot],
    out_w: i32,
    out_h: i32,
    mx: f64,
    my: f64,
) -> OverviewHit {
    for card in cards {
        if mx >= card.x && mx <= card.x + card.w && my >= card.y && my <= card.y + card.h {
            let minis = compute_window_miniature_rects(card, windows, out_w, out_h);
            for m in minis.iter().rev() {
                if mx >= m.x && mx <= m.x + m.w && my >= m.y && my <= m.y + m.h {
                    return OverviewHit::Window {
                        workspace: card.workspace,
                        dsurf_id: m.dsurf_id,
                    };
                }
            }
            return OverviewHit::Workspace(card.workspace);
        }
    }
    OverviewHit::Backdrop
}

/// Applies keyboard navigation inside the 2×2 Workspace Miniatures Overview.
pub fn step_overview_selection(
    selected: usize,
    action: MenuKeyAction,
    num_workspaces: usize,
) -> OverviewKeyOutcome {
    let count = num_workspaces.clamp(1, 4);
    let cur = selected.min(count - 1);
    match action {
        MenuKeyAction::CloseMenu => OverviewKeyOutcome::Close,
        MenuKeyAction::Confirm | MenuKeyAction::InputChar(' ') => {
            OverviewKeyOutcome::Activate(cur)
        }
        MenuKeyAction::InputChar(c @ '1'..='4') => {
            let idx = (c as usize) - ('1' as usize);
            if idx < count {
                OverviewKeyOutcome::Activate(idx)
            } else {
                OverviewKeyOutcome::NoOp
            }
        }
        MenuKeyAction::MoveLeft => {
            OverviewKeyOutcome::Select(if cur > 0 { cur - 1 } else { count - 1 })
        }
        MenuKeyAction::MoveRight | MenuKeyAction::TabSwitch => {
            OverviewKeyOutcome::Select((cur + 1) % count)
        }
        MenuKeyAction::MoveUp => OverviewKeyOutcome::Select(if cur >= 2 { cur - 2 } else { cur }),
        MenuKeyAction::MoveDown => {
            OverviewKeyOutcome::Select(if cur + 2 < count { cur + 2 } else { cur })
        }
        MenuKeyAction::Home => OverviewKeyOutcome::Select(0),
        MenuKeyAction::End => OverviewKeyOutcome::Select(count - 1),
        _ => OverviewKeyOutcome::NoOp,
    }
}
