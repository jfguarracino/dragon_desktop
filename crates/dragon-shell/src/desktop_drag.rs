//! Desktop icon drag-and-drop state machine, grid snapping, position persistence,
//! folder drop moves, and arrow-key icon navigation.

mod fs_drop;
mod positions;
#[cfg(test)]
mod tests;

pub use fs_drop::{
    apply_external_desktop_drop, encode_file_uri, move_path_into_dir, parse_file_uri_list,
    ExternalDropTarget,
};
pub use positions::{
    desktop_positions_mtime, desktop_positions_path, load_desktop_positions,
    load_desktop_positions_from, save_desktop_positions, save_desktop_positions_to, slots_overlap,
    DesktopGrid, DesktopPositions,
};

use crate::config::BesTaskbarState;
use crate::desktop_items::{DesktopItem, DesktopItemKind};
use crate::xdg_kbd::MenuKeyAction;
use std::path::PathBuf;
use std::time::Instant;

/// Pointer displacement (in logical pixels) required once the trackpad tap-timeout window
/// (`DESKTOP_DRAG_HOLD_MS`) has elapsed before a press turns into a drag.
pub const DESKTOP_DRAG_THRESHOLD_PX: f64 = 20.0;
/// Larger displacement that immediately starts a drag regardless of press duration.
/// Absorbs trackpad `tap-and-drag` finger-2 landing micro-motion during a double-tap
/// (`< 180 ms`, matching libinput's tap timeout) without cancelling Tap 1 or grabbing DnD.
pub const DESKTOP_DRAG_IMMEDIATE_PX: f64 = 36.0;
/// Hold-duration guard (ms) matching libinput's `DEFAULT_TAP_TIMEOUT_PERIOD`.
pub const DESKTOP_DRAG_HOLD_MS: u128 = 180;

/// Active pointer drag state for a desktop icon on the wallpaper surface.
#[derive(Debug, Clone, PartialEq)]
pub struct DesktopDragState {
    pub item_id: String,
    pub orig_x: f64,
    pub orig_y: f64,
    pub start_x: f64,
    pub start_y: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub ghost_x: f64,
    pub ghost_y: f64,
    pub cur_x: f64,
    pub cur_y: f64,
    pub press_at: Instant,
    pub dragging: bool,
    pub hover_target_id: Option<String>,
    pub hover_is_trash: bool,
}

/// Outcome returned when the user releases the left button after pressing a desktop icon.
#[derive(Debug, Clone, PartialEq)]
pub enum DesktopDropAction {
    /// Pointer stayed within the click threshold (treat as normal click/double-click).
    None,
    MoveToTrash {
        item_id: String,
        path: PathBuf,
    },
    MoveIntoFolder {
        item_id: String,
        src: PathBuf,
        dest_dir: PathBuf,
    },
    MoveToPosition {
        item_id: String,
        x: f64,
        y: f64,
    },
    Cancel,
}

pub fn begin_desktop_drag(item: &DesktopItem, px: i32, py: i32) -> DesktopDragState {
    begin_desktop_drag_at(item, px, py, Instant::now())
}

pub fn begin_desktop_drag_at(
    item: &DesktopItem,
    px: i32,
    py: i32,
    now: Instant,
) -> DesktopDragState {
    let fx = px as f64;
    let fy = py as f64;
    DesktopDragState {
        item_id: item.id.clone(),
        orig_x: item.x,
        orig_y: item.y,
        start_x: fx,
        start_y: fy,
        offset_x: (fx - item.x).clamp(0.0, item.w),
        offset_y: (fy - item.y).clamp(0.0, item.h),
        ghost_x: item.x,
        ghost_y: item.y,
        cur_x: fx,
        cur_y: fy,
        press_at: now,
        dragging: false,
        hover_target_id: None,
        hover_is_trash: false,
    }
}

/// Updates drag state from pointer motion. Returns `true` when the desktop should be repainted.
pub fn update_desktop_drag(
    drag: &mut DesktopDragState,
    items: &[DesktopItem],
    px: i32,
    py: i32,
) -> bool {
    update_desktop_drag_at(drag, items, px, py, Instant::now())
}

/// Testable variant updating drag state using an explicit monotonic timestamp `now`.
pub fn update_desktop_drag_at(
    drag: &mut DesktopDragState,
    items: &[DesktopItem],
    px: i32,
    py: i32,
    now: Instant,
) -> bool {
    let fx = px as f64;
    let fy = py as f64;
    drag.cur_x = fx;
    drag.cur_y = fy;

    if !drag.dragging {
        let dist = ((fx - drag.start_x).powi(2) + (fy - drag.start_y).powi(2)).sqrt();
        let held_ms = now.saturating_duration_since(drag.press_at).as_millis();
        let crossed = dist >= DESKTOP_DRAG_IMMEDIATE_PX
            || (dist >= DESKTOP_DRAG_THRESHOLD_PX && held_ms >= DESKTOP_DRAG_HOLD_MS);
        if !crossed {
            return false;
        }
        drag.dragging = true;
    }

    let next_gx = fx - drag.offset_x;
    let next_gy = fy - drag.offset_y;
    let moved = (next_gx - drag.ghost_x).abs() >= 1.0 || (next_gy - drag.ghost_y).abs() >= 1.0;
    drag.ghost_x = next_gx;
    drag.ghost_y = next_gy;

    let (next_target, next_is_trash) = find_drop_target(drag, items, px, py);
    let target_changed =
        next_target != drag.hover_target_id || next_is_trash != drag.hover_is_trash;
    drag.hover_target_id = next_target;
    drag.hover_is_trash = next_is_trash;

    moved || target_changed
}

fn find_drop_target(
    drag: &DesktopDragState,
    items: &[DesktopItem],
    px: i32,
    py: i32,
) -> (Option<String>, bool) {
    let Some(src_item) = items.iter().find(|it| it.id == drag.item_id) else {
        return (None, false);
    };
    let Some(src_path) = src_item.backing_path() else {
        return (None, false);
    };

    for target in items {
        if target.id == drag.item_id {
            continue;
        }
        let expanded = px as f64 >= target.x - 10.0
            && px as f64 <= target.x + target.w + 10.0
            && py as f64 >= target.y - 8.0
            && py as f64 <= target.y + target.h + 8.0;
        if !expanded {
            continue;
        }
        match &target.kind {
            DesktopItemKind::Trash => return (Some(target.id.clone()), true),
            DesktopItemKind::Directory { path } if path != src_path => {
                return (Some(target.id.clone()), false);
            }
            _ => {}
        }
    }
    (None, false)
}

pub fn finish_desktop_drag(
    mut drag: DesktopDragState,
    items: &[DesktopItem],
    taskbar: &BesTaskbarState,
    desktop_w: i32,
    desktop_h: i32,
) -> DesktopDropAction {
    if !drag.dragging {
        return DesktopDropAction::None;
    }

    let (target_id, is_trash) = find_drop_target(
        &drag,
        items,
        drag.cur_x.round() as i32,
        drag.cur_y.round() as i32,
    );
    drag.hover_target_id = target_id;
    drag.hover_is_trash = is_trash;

    let Some(src_item) = items.iter().find(|it| it.id == drag.item_id) else {
        return DesktopDropAction::Cancel;
    };

    if let Some(ref tid) = drag.hover_target_id {
        if drag.hover_is_trash {
            if let Some(path) = src_item.backing_path() {
                return DesktopDropAction::MoveToTrash {
                    item_id: drag.item_id,
                    path: path.to_path_buf(),
                };
            }
        } else if let Some(target) = items.iter().find(|it| &it.id == tid) {
            if let (Some(src), DesktopItemKind::Directory { path: dest_dir }) =
                (src_item.backing_path(), &target.kind)
            {
                if src != dest_dir.as_path() {
                    return DesktopDropAction::MoveIntoFolder {
                        item_id: drag.item_id,
                        src: src.to_path_buf(),
                        dest_dir: dest_dir.clone(),
                    };
                }
            }
        }
    }

    let grid = DesktopGrid::from_viewport(taskbar, desktop_w, desktop_h);
    let occupied: Vec<(f64, f64)> = items
        .iter()
        .filter(|it| it.id != drag.item_id)
        .map(|it| (it.x, it.y))
        .collect();
    let (nx, ny) = grid.nearest_free_slot(drag.ghost_x, drag.ghost_y, &occupied);
    DesktopDropAction::MoveToPosition {
        item_id: drag.item_id,
        x: nx,
        y: ny,
    }
}

/// Moves keyboard selection from `current_id` to the nearest desktop icon in the arrow direction.
pub fn step_desktop_selection(
    items: &[DesktopItem],
    current_id: &str,
    action: MenuKeyAction,
) -> Option<String> {
    let cur = items.iter().find(|it| it.id == current_id)?;
    let cx = cur.x + cur.w * 0.5;
    let cy = cur.y + cur.h * 0.5;
    let mut best: Option<(f64, &str)> = None;
    for cand in items {
        if cand.id == current_id {
            continue;
        }
        let dx = (cand.x + cand.w * 0.5) - cx;
        let dy = (cand.y + cand.h * 0.5) - cy;
        let (primary, ortho) = match action {
            MenuKeyAction::MoveRight if dx > 12.0 => (dx, dy.abs()),
            MenuKeyAction::MoveLeft if dx < -12.0 => (-dx, dy.abs()),
            MenuKeyAction::MoveDown if dy > 12.0 => (dy, dx.abs()),
            MenuKeyAction::MoveUp if dy < -12.0 => (-dy, dx.abs()),
            _ => continue,
        };
        let score = primary + ortho * 2.2;
        if best.map(|(b, _)| score < b).unwrap_or(true) {
            best = Some((score, cand.id.as_str()));
        }
    }
    best.map(|(_, id)| id.to_string())
}
