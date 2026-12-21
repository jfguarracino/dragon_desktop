//! Grid placement and hit-testing for desktop icons.

use super::discovery::collect_desktop_items;
use super::{DesktopItem, DesktopItemKind, DESKTOP_ICON_W, DESKTOP_ROW_STEP};
use crate::config::{get_desktop_reserved_margins, BesTaskbarState};
use crate::desktop_drag::{slots_overlap, DesktopGrid, DesktopPositions};
use std::path::Path;

/// Computes the complete list of desktop items (built-ins + `~/Desktop` entries + Trash)
/// with non-overlapping screen coordinates respecting Taskbar/Dock reserved margins.
pub fn compute_desktop_items(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
    live_iso: bool,
    trash_full: bool,
    desktop_dir: &Path,
) -> Vec<DesktopItem> {
    compute_desktop_items_with_positions(
        taskbar,
        desktop_w,
        desktop_h,
        live_iso,
        trash_full,
        desktop_dir,
        &DesktopPositions::default(),
    )
}

/// Computes desktop items honoring saved per-icon coordinates from `positions`,
/// while keeping unpositioned items on clean unoccupied grid slots.
pub fn compute_desktop_items_with_positions(
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
    live_iso: bool,
    trash_full: bool,
    desktop_dir: &Path,
    positions: &DesktopPositions,
) -> Vec<DesktopItem> {
    let (_, bot_m, _, right_m) = get_desktop_reserved_margins(taskbar);
    let grid = DesktopGrid::from_viewport(taskbar, desktop_w, desktop_h);
    let default_trash_x =
        (desktop_w as f64 - right_m as f64 - DESKTOP_ICON_W - 20.0).max(grid.origin_x);
    let default_trash_y = (desktop_h as f64 - bot_m as f64 - DESKTOP_ROW_STEP).max(grid.origin_y);
    let max_slots = (grid.cols * grid.rows).max(1) as usize;

    let mut items = collect_desktop_items(live_iso, trash_full, desktop_dir, max_slots);

    // Two-pass placement: reserve user-positioned icons (and Trash) first, then fill
    // remaining items top-to-bottom, left-to-right on unoccupied cells.
    let mut placed = vec![false; items.len()];
    let mut occupied: Vec<(f64, f64)> = Vec::with_capacity(items.len());

    if let Some(trash_idx) = items.iter().position(|it| it.kind == DesktopItemKind::Trash) {
        let pos = if let Some((sx, sy)) = positions.get(&items[trash_idx].id) {
            grid.nearest_free_slot(sx, sy, &occupied)
        } else {
            (default_trash_x, default_trash_y)
        };
        items[trash_idx].x = pos.0;
        items[trash_idx].y = pos.1;
        occupied.push(pos);
        placed[trash_idx] = true;
    }

    for (idx, item) in items.iter_mut().enumerate() {
        if placed[idx] {
            continue;
        }
        if let Some((sx, sy)) = positions.get(&item.id) {
            let pos = grid.nearest_free_slot(sx, sy, &occupied);
            item.x = pos.0;
            item.y = pos.1;
            occupied.push(pos);
            placed[idx] = true;
        }
    }

    let mut col = 0i32;
    let mut row = 0i32;
    let total_cells = (grid.cols * grid.rows).max(1);
    for (idx, item) in items.iter_mut().enumerate() {
        if placed[idx] {
            continue;
        }
        let mut chosen = None;
        for _ in 0..total_cells {
            let cand = grid.cell_origin(col, row);
            row += 1;
            if row >= grid.rows {
                row = 0;
                col = (col + 1) % grid.cols;
            }
            if !occupied
                .iter()
                .any(|&(ox, oy)| slots_overlap(cand.0, cand.1, ox, oy))
            {
                chosen = Some(cand);
                break;
            }
        }
        let pos = chosen
            .unwrap_or_else(|| grid.nearest_free_slot(grid.origin_x, grid.origin_y, &occupied));
        item.x = pos.0;
        item.y = pos.1;
        occupied.push(pos);
        placed[idx] = true;
    }

    items
}

/// Returns the index in `items` containing desktop coordinates `(x, y)`, if any.
pub fn hit_test_desktop_items(items: &[DesktopItem], x: i32, y: i32) -> Option<usize> {
    items.iter().position(|it| it.contains_point(x, y))
}
