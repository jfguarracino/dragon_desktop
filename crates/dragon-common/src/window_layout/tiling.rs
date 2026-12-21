//! Window anchoring, viewport clamping, multi-window tiling grids, and drag-snap detection.

use super::geometry::{effective_anchor_gap, AnchorZone, StepDir, WmRect};

/// Computes target `(x, y, width, height)` for an [`AnchorZone`] inside `work` with `gap` spacing.
/// `AnchorZone::Maximize` always collapses `gap` to `0` so maximized windows sit flush edge-to-edge.
pub fn compute_anchor_rect(zone: AnchorZone, work: WmRect, gap: i32) -> WmRect {
    let g = effective_anchor_gap(zone, gap);
    let inner_x = work.x + g;
    let inner_y = work.y + g;
    let inner_w = (work.width - 2 * g).max(160);
    let inner_h = (work.height - 2 * g).max(120);

    let left_w = ((inner_w - g) / 2).max(120);
    let right_x = inner_x + left_w + g;
    let right_w = (inner_w - left_w - g).max(120);

    let top_h = ((inner_h - g) / 2).max(100);
    let bot_y = inner_y + top_h + g;
    let bot_h = (inner_h - top_h - g).max(100);

    match zone {
        AnchorZone::Left => WmRect { x: inner_x, y: inner_y, width: left_w, height: inner_h },
        AnchorZone::Right => WmRect { x: right_x, y: inner_y, width: right_w, height: inner_h },
        AnchorZone::Top => WmRect { x: inner_x, y: inner_y, width: inner_w, height: top_h },
        AnchorZone::Bottom => WmRect { x: inner_x, y: bot_y, width: inner_w, height: bot_h },
        AnchorZone::TopLeft => WmRect { x: inner_x, y: inner_y, width: left_w, height: top_h },
        AnchorZone::TopRight => WmRect { x: right_x, y: inner_y, width: right_w, height: top_h },
        AnchorZone::BottomLeft => WmRect { x: inner_x, y: bot_y, width: left_w, height: bot_h },
        AnchorZone::BottomRight => WmRect { x: right_x, y: bot_y, width: right_w, height: bot_h },
        AnchorZone::Maximize => WmRect { x: inner_x, y: inner_y, width: inner_w, height: inner_h },
    }
}

/// Computes the visible top-left `(vis_x, vis_y)` for a window whose committed visible
/// geometry has size `(geom_w, geom_h)` when placed into target slot `rect` within usable
/// output area `work`.
///
/// Guarantees:
/// - Right-anchored zones (`Right`, `TopRight`, `BottomRight`) and right-edge tile slots pin
///   the window's **right edge** to `rect.x + rect.width`, so windows whose minimum width
///   exceeds `rect.width` expand leftward instead of overflowing past the right edge of the
///   display (keeping top-right Minimize, Maximize, and Close buttons 100% accessible).
/// - Left/top/center/tiled slots still clamp `vis_x + geom_w <= work.x + work.width` whenever
///   the window fits within `work.width`, preventing titlebar button clipping.
/// - Bottom-anchored zones (`Bottom`, `BottomLeft`, `BottomRight`) and bottom-edge tile slots
///   pin the bottom edge to `rect.y + rect.height`, always clamped to `vis_y >= work.y` so the
///   window titlebar is never pushed above the top of the screen.
pub fn compute_clamped_window_pos(
    rect: WmRect,
    work: WmRect,
    zone: Option<AnchorZone>,
    geom_w: i32,
    geom_h: i32,
) -> (i32, i32) {
    let eff_w = if geom_w > 0 { geom_w } else { rect.width.max(1) };
    let eff_h = if geom_h > 0 { geom_h } else { rect.height.max(1) };
    let work_right = work.x + work.width;
    let work_bottom = work.y + work.height;
    let rect_right = (rect.x + rect.width).min(work_right);
    let rect_bottom = (rect.y + rect.height).min(work_bottom);

    let align_right = matches!(
        zone,
        Some(AnchorZone::Right | AnchorZone::TopRight | AnchorZone::BottomRight)
    ) || (zone.is_none() && rect.x > work.x && rect_right >= work_right - 36);

    let vis_x = if align_right {
        // Pin right edge flush so top-right Minimize/Maximize/Close buttons remain clickable.
        let x = rect_right - eff_w;
        if eff_w <= work.width {
            x.clamp(work.x, work_right - eff_w)
        } else {
            work_right - eff_w
        }
    } else {
        let x = rect.x.min(work_right - eff_w);
        if eff_w <= work.width {
            x.max(work.x)
        } else {
            work.x
        }
    };

    let align_bottom = matches!(
        zone,
        Some(AnchorZone::Bottom | AnchorZone::BottomLeft | AnchorZone::BottomRight)
    ) || (zone.is_none() && rect.y > work.y && rect_bottom >= work_bottom - 36);

    let vis_y = if align_bottom {
        (rect_bottom - eff_h).max(work.y)
    } else {
        rect.y.min(work_bottom - eff_h).max(work.y)
    };

    (vis_x, vis_y)
}

/// Computes multi-window non-overlapping tiling rectangles (`1..N` windows) in `work` with `gap`:
/// 1: maximize, 2: 50/50 split, 3: master-stack, 4: 2x2 grid, N >= 5: `ceil(sqrt(N))` column grid.
pub fn compute_tile_rects(count: usize, work: WmRect, gap: i32) -> Vec<WmRect> {
    if count == 0 {
        return Vec::new();
    }
    match count {
        1 => vec![compute_anchor_rect(AnchorZone::Maximize, work, gap)],
        2 => vec![
            compute_anchor_rect(AnchorZone::Left, work, gap),
            compute_anchor_rect(AnchorZone::Right, work, gap),
        ],
        3 => vec![
            compute_anchor_rect(AnchorZone::Left, work, gap),
            compute_anchor_rect(AnchorZone::TopRight, work, gap),
            compute_anchor_rect(AnchorZone::BottomRight, work, gap),
        ],
        4 => vec![
            compute_anchor_rect(AnchorZone::TopLeft, work, gap),
            compute_anchor_rect(AnchorZone::TopRight, work, gap),
            compute_anchor_rect(AnchorZone::BottomLeft, work, gap),
            compute_anchor_rect(AnchorZone::BottomRight, work, gap),
        ],
        n => {
            let g = gap.clamp(0, 32);
            let inner_x = work.x + g;
            let inner_y = work.y + g;
            let inner_w = (work.width - 2 * g).max(200);
            let inner_h = (work.height - 2 * g).max(160);

            let cols = (n as f64).sqrt().ceil() as usize;
            let base_rows = n / cols;
            let extra = n % cols;

            let mut out = Vec::with_capacity(n);
            let col_w_base = (inner_w - g * (cols as i32 - 1)) / (cols as i32);
            let mut cur_x = inner_x;

            for c in 0..cols {
                let cw = if c + 1 == cols {
                    inner_x + inner_w - cur_x
                } else {
                    col_w_base
                };
                // Place extra windows in later columns so the left master side stays spacious.
                let rows_in_col = base_rows + usize::from(c >= cols - extra);
                let row_h_base = (inner_h - g * (rows_in_col as i32 - 1)) / (rows_in_col as i32);
                let mut cur_y = inner_y;
                for r in 0..rows_in_col {
                    let rh = if r + 1 == rows_in_col {
                        inner_y + inner_h - cur_y
                    } else {
                        row_h_base
                    };
                    out.push(WmRect {
                        x: cur_x,
                        y: cur_y,
                        width: cw.max(120),
                        height: rh.max(100),
                    });
                    cur_y += rh + g;
                }
                cur_x += cw + g;
            }
            out
        }
    }
}

/// Detects mouse-drag snap/anchor zone near any screen or work-area side/corner.
pub fn detect_drag_snap_zone(
    px: f64,
    py: f64,
    out_x: i32,
    out_y: i32,
    out_w: i32,
    out_h: i32,
    work: WmRect,
) -> Option<AnchorZone> {
    if out_w <= 0 || out_h <= 0 {
        return None;
    }
    let ox2 = (out_x + out_w) as f64;
    let oy2 = (out_y + out_h) as f64;
    if px < out_x as f64 - 2.0 || px > ox2 + 2.0 || py < out_y as f64 - 2.0 || py > oy2 + 2.0 {
        return None;
    }

    let edge_thresh = 24.0;
    let corner_span_x = ((work.width as f64) * 0.22).clamp(90.0, 180.0);
    let corner_span_y = ((work.height as f64) * 0.22).clamp(80.0, 160.0);

    let wl = work.x as f64;
    let wr = (work.x + work.width) as f64;
    let wt = work.y as f64;
    let wb = (work.y + work.height) as f64;

    let near_left = px <= wl + edge_thresh;
    let near_right = px >= wr - edge_thresh;
    let near_top = py <= wt + edge_thresh;
    let near_bottom = py >= wb - edge_thresh;

    if !near_left && !near_right && !near_top && !near_bottom {
        return None;
    }

    let in_top_band = py <= wt + corner_span_y;
    let in_bottom_band = py >= wb - corner_span_y;
    let in_left_band = px <= wl + corner_span_x;
    let in_right_band = px >= wr - corner_span_x;

    if (near_left && in_top_band) || (near_top && in_left_band) {
        Some(AnchorZone::TopLeft)
    } else if (near_right && in_top_band) || (near_top && in_right_band) {
        Some(AnchorZone::TopRight)
    } else if (near_left && in_bottom_band) || (near_bottom && in_left_band) {
        Some(AnchorZone::BottomLeft)
    } else if (near_right && in_bottom_band) || (near_bottom && in_right_band) {
        Some(AnchorZone::BottomRight)
    } else if near_left {
        Some(AnchorZone::Left)
    } else if near_right {
        Some(AnchorZone::Right)
    } else if near_top {
        Some(AnchorZone::Maximize)
    } else {
        Some(AnchorZone::Bottom)
    }
}

/// Computes Windows-style sequential directional transitions (`Super+Arrows`) across
/// all 4 sides, all 4 corners, Maximize, and Floating (`None`).
pub fn step_anchor_zone(current: Option<AnchorZone>, dir: StepDir) -> Option<AnchorZone> {
    match (current, dir) {
        (Some(AnchorZone::TopRight), StepDir::Left) => Some(AnchorZone::TopLeft),
        (Some(AnchorZone::BottomRight), StepDir::Left) => Some(AnchorZone::BottomLeft),
        (_, StepDir::Left) => Some(AnchorZone::Left),

        (Some(AnchorZone::TopLeft), StepDir::Right) => Some(AnchorZone::TopRight),
        (Some(AnchorZone::BottomLeft), StepDir::Right) => Some(AnchorZone::BottomRight),
        (_, StepDir::Right) => Some(AnchorZone::Right),

        (Some(AnchorZone::Left), StepDir::Up) => Some(AnchorZone::TopLeft),
        (Some(AnchorZone::Right), StepDir::Up) => Some(AnchorZone::TopRight),
        (Some(AnchorZone::BottomLeft), StepDir::Up) => Some(AnchorZone::Left),
        (Some(AnchorZone::BottomRight), StepDir::Up) => Some(AnchorZone::Right),
        (Some(AnchorZone::Bottom), StepDir::Up) => None,
        (_, StepDir::Up) => Some(AnchorZone::Maximize),

        (Some(AnchorZone::Left), StepDir::Down) => Some(AnchorZone::BottomLeft),
        (Some(AnchorZone::Right), StepDir::Down) => Some(AnchorZone::BottomRight),
        (Some(AnchorZone::TopLeft), StepDir::Down) => Some(AnchorZone::Left),
        (Some(AnchorZone::TopRight), StepDir::Down) => Some(AnchorZone::Right),
        (Some(AnchorZone::Maximize), StepDir::Down) | (Some(AnchorZone::Top), StepDir::Down) => None,
        (_, StepDir::Down) => Some(AnchorZone::Bottom),
    }
}
