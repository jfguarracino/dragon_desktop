//! Adaptive, Minimum-Size-Aware Non-Overlapping Window Tiling Solver (`tiling_solver.rs`).
//!
//! Computes tiled slot rectangles for `1..N` windows within a desktop work area while
//! respecting each window's real XDG-toplevel or observed minimum `(width, height)`:
//! - When all windows fit the default balanced topology (50/50 split, 3-up Master-Stack,
//!   4-up 2×2 grid, or `ceil(sqrt(N))` column grid), produces the exact symmetric BesOS grid.
//! - When one or more windows have larger minimum widths/heights (e.g. Bes Store, Appearance,
//!   Firefox, GIMP), automatically shifts column/row dividers via water-filling or switches
//!   to a non-overlapping topology (such as top/bottom stack or 3-column strip) so tiled
//!   windows arrange cleanly without overlapping each other.

use crate::window_layout::{compute_anchor_rect, compute_clamped_window_pos, AnchorZone, WmRect};

/// Minimum window dimensions `(min_w, min_h)` reported by `xdg_toplevel.set_min_size`
/// or observed when a client clamps its committed geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowMinSize {
    pub min_w: i32,
    pub min_h: i32,
}

impl WindowMinSize {
    pub const fn new(min_w: i32, min_h: i32) -> Self {
        Self { min_w, min_h }
    }

    pub const fn unconstrained() -> Self {
        Self {
            min_w: 120,
            min_h: 96,
        }
    }

    fn effective(self) -> (i32, i32) {
        (self.min_w.max(120), self.min_h.max(96))
    }
}

/// Allocates `k = mins.len()` contiguous 1D `(start, span)` segments within `[origin, origin + total]`
/// separated by `gap` pixels, using water-filling so equal shares are preserved whenever possible
/// while honoring larger `mins[i]` constraints without overlap.
pub fn allocate_1d_spans(origin: i32, total: i32, mins: &[i32], gap: i32) -> Vec<(i32, i32)> {
    let k = mins.len();
    if k == 0 {
        return Vec::new();
    }
    if k == 1 {
        return vec![(origin, total.max(1))];
    }

    let g = gap.clamp(0, 32);
    let total_gap = g * (k as i32 - 1);
    let avail = (total - total_gap).max(k as i32);

    let mut spans = vec![0i32; k];
    let min_sum: i64 = mins.iter().map(|&m| i64::from(m.max(1))).sum();

    if min_sum <= i64::from(avail) {
        let mut locked = vec![false; k];
        let mut locked_sum = 0i32;
        let mut unlocked_cnt = k;

        loop {
            if unlocked_cnt == 0 {
                break;
            }
            let fair = (avail - locked_sum) / (unlocked_cnt as i32);
            let mut newly_locked = false;
            for i in 0..k {
                if !locked[i] && mins[i].max(1) > fair {
                    locked[i] = true;
                    spans[i] = mins[i].max(1);
                    locked_sum += spans[i];
                    unlocked_cnt -= 1;
                    newly_locked = true;
                }
            }
            if !newly_locked {
                break;
            }
        }

        if unlocked_cnt > 0 {
            let rem_space = (avail - locked_sum).max(0);
            let base = rem_space / (unlocked_cnt as i32);
            let rem = rem_space - base * (unlocked_cnt as i32);
            let mut last_unlocked = 0usize;
            for i in 0..k {
                if !locked[i] {
                    spans[i] = base.max(1);
                    last_unlocked = i;
                }
            }
            if rem > 0 {
                spans[last_unlocked] += rem;
            }
        }
    } else {
        // Cannot satisfy every minimum simultaneously: allocate proportionally to mins so
        // the overlap evaluator accurately scores this candidate against alternatives.
        let mut assigned = 0i32;
        for i in 0..k {
            let s = if i + 1 == k {
                (avail - assigned).max(1)
            } else {
                let share = ((i64::from(avail) * i64::from(mins[i].max(1))) / min_sum.max(1)) as i32;
                share.max(1)
            };
            spans[i] = s;
            assigned += s;
        }
    }

    let mut out = Vec::with_capacity(k);
    let mut cur = origin;
    for (i, &sp) in spans.iter().enumerate() {
        let final_sp = if i + 1 == k {
            (origin + total - cur).max(1)
        } else {
            sp.max(1)
        };
        out.push((cur, final_sp));
        cur += final_sp + g;
    }
    out
}

/// Computes pixel overlap area between two rectangles (`0` if disjoint or touching at edges).
pub fn rect_overlap_area(a: WmRect, b: WmRect) -> i64 {
    let ix0 = a.x.max(b.x);
    let iy0 = a.y.max(b.y);
    let ix1 = (a.x + a.width).min(b.x + b.width);
    let iy1 = (a.y + a.height).min(b.y + b.height);
    let iw = i64::from((ix1 - ix0).max(0));
    let ih = i64::from((iy1 - iy0).max(0));
    iw * ih
}

/// Returns `true` if any two rectangles in `rects` overlap by at least 1 square pixel.
pub fn rects_have_overlap(rects: &[WmRect]) -> bool {
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            if rect_overlap_area(rects[i], rects[j]) > 0 {
                return true;
            }
        }
    }
    false
}

/// Simulates actual screen placement given client minimum sizes and returns total pairwise
/// overlap area + off-work-area overflow penalty (`0` = guaranteed overlap-free fit).
fn score_layout(slots: &[WmRect], mins: &[WindowMinSize], work: WmRect) -> i64 {
    let n = slots.len();
    let mut actual = Vec::with_capacity(n);
    let mut overflow_penalty = 0i64;
    let work_r = work.x + work.width;
    let work_b = work.y + work.height;

    for i in 0..n {
        let (mw, mh) = mins[i].effective();
        let eff_w = slots[i].width.max(mw);
        let eff_h = slots[i].height.max(mh);
        let (vx, vy) = compute_clamped_window_pos(slots[i], work, None, eff_w, eff_h);
        if eff_w > slots[i].width {
            overflow_penalty += i64::from(eff_w - slots[i].width) * i64::from(eff_h);
        }
        if eff_h > slots[i].height {
            overflow_penalty += i64::from(eff_h - slots[i].height) * i64::from(eff_w);
        }
        if vx < work.x || vy < work.y || vx + eff_w > work_r || vy + eff_h > work_b {
            overflow_penalty += 1_000_000;
        }
        actual.push(WmRect {
            x: vx,
            y: vy,
            width: eff_w,
            height: eff_h,
        });
    }

    let mut overlap = 0i64;
    for i in 0..n {
        for j in (i + 1)..n {
            overlap += rect_overlap_area(actual[i], actual[j]);
        }
    }
    overlap * 4 + overflow_penalty
}

/// Builds either a column-major (`column_major = true`) or row-major (`false`) banded tiling layout.
fn build_banded_layout(
    band_counts: &[usize],
    column_major: bool,
    mins: &[WindowMinSize],
    work: WmRect,
    gap: i32,
) -> Vec<WmRect> {
    let g = gap.clamp(0, 32);
    let inner_x = work.x + g;
    let inner_y = work.y + g;
    let inner_w = (work.width - 2 * g).max(160);
    let inner_h = (work.height - 2 * g).max(120);

    let (outer_orig, outer_tot, inner_orig, inner_tot) = if column_major {
        (inner_x, inner_w, inner_y, inner_h)
    } else {
        (inner_y, inner_h, inner_x, inner_w)
    };

    let mut outer_mins = Vec::with_capacity(band_counts.len());
    let mut idx = 0usize;
    for &cnt in band_counts {
        let mut m = if column_major { 120i32 } else { 96i32 };
        for _ in 0..cnt {
            let (mw, mh) = mins[idx].effective();
            m = m.max(if column_major { mw } else { mh });
            idx += 1;
        }
        outer_mins.push(m);
    }

    let outer_spans = allocate_1d_spans(outer_orig, outer_tot, &outer_mins, g);
    let mut out = Vec::with_capacity(mins.len());
    idx = 0;
    for (&cnt, &(o_pos, o_span)) in band_counts.iter().zip(outer_spans.iter()) {
        let cell_mins: Vec<i32> = (0..cnt)
            .map(|k| {
                let (mw, mh) = mins[idx + k].effective();
                if column_major { mh } else { mw }
            })
            .collect();
        for (i_pos, i_span) in allocate_1d_spans(inner_orig, inner_tot, &cell_mins, g) {
            let (x, y, width, height) = if column_major {
                (o_pos, i_pos, o_span, i_span)
            } else {
                (i_pos, o_pos, i_span, o_span)
            };
            out.push(WmRect { x, y, width, height });
        }
        idx += cnt;
    }
    out
}

fn build_column_layout(c: &[usize], mins: &[WindowMinSize], work: WmRect, gap: i32) -> Vec<WmRect> {
    build_banded_layout(c, true, mins, work, gap)
}

fn build_row_layout(r: &[usize], mins: &[WindowMinSize], work: WmRect, gap: i32) -> Vec<WmRect> {
    build_banded_layout(r, false, mins, work, gap)
}

fn balanced_band_counts(n: usize, bands: usize) -> Vec<usize> {
    let b = bands.clamp(1, n);
    let base = n / b;
    let extra = n % b;
    // Place extra windows in later bands so the first/master column or row stays spacious.
    (0..b).map(|i| base + usize::from(i >= b - extra)).collect()
}

/// Computes non-overlapping, minimum-size-aware tiling rectangles for `min_sizes.len()` windows.
pub fn compute_adaptive_tile_rects(
    min_sizes: &[WindowMinSize],
    work: WmRect,
    gap: i32,
) -> Vec<WmRect> {
    let n = min_sizes.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![compute_anchor_rect(AnchorZone::Maximize, work, gap)];
    }

    let mut candidates: Vec<Vec<WmRect>> = Vec::new();
    match n {
        2 => {
            candidates.push(build_column_layout(&[1, 1], min_sizes, work, gap));
            candidates.push(build_row_layout(&[1, 1], min_sizes, work, gap));
        }
        3 => {
            candidates.push(build_column_layout(&[1, 2], min_sizes, work, gap));
            candidates.push(build_column_layout(&[2, 1], min_sizes, work, gap));
            candidates.push(build_row_layout(&[1, 2], min_sizes, work, gap));
            candidates.push(build_row_layout(&[2, 1], min_sizes, work, gap));
            candidates.push(build_column_layout(&[1, 1, 1], min_sizes, work, gap));
            candidates.push(build_row_layout(&[1, 1, 1], min_sizes, work, gap));
        }
        4 => {
            // Canonical 2×2 (column-major ordering [TL, BL, TR, BR] mapped to [TL, TR, BL, BR]
            // by using row-major [2, 2] first, then column-major [2, 2] for independent row heights).
            candidates.push(build_row_layout(&[2, 2], min_sizes, work, gap));
            candidates.push(build_column_layout(&[2, 2], min_sizes, work, gap));
            candidates.push(build_column_layout(&[1, 3], min_sizes, work, gap));
            candidates.push(build_column_layout(&[3, 1], min_sizes, work, gap));
            candidates.push(build_row_layout(&[1, 3], min_sizes, work, gap));
            candidates.push(build_row_layout(&[3, 1], min_sizes, work, gap));
            candidates.push(build_column_layout(&[1, 1, 1, 1], min_sizes, work, gap));
            candidates.push(build_row_layout(&[1, 1, 1, 1], min_sizes, work, gap));
        }
        _ => {
            let pref = (n as f64).sqrt().ceil() as usize;
            let mut order = Vec::with_capacity(n);
            order.push(pref.clamp(1, n));
            for delta in 1..=n {
                if pref > delta {
                    order.push(pref - delta);
                }
                if pref + delta <= n {
                    order.push(pref + delta);
                }
            }
            for bands in order {
                let counts = balanced_band_counts(n, bands);
                candidates.push(build_column_layout(&counts, min_sizes, work, gap));
                candidates.push(build_row_layout(&counts, min_sizes, work, gap));
            }
        }
    }

    let mut best_rect = candidates[0].clone();
    let mut best_score = score_layout(&best_rect, min_sizes, work);
    if best_score == 0 {
        return best_rect;
    }

    for cand in candidates.into_iter().skip(1) {
        let sc = score_layout(&cand, min_sizes, work);
        if sc == 0 {
            return cand;
        }
        if sc < best_score {
            best_score = sc;
            best_rect = cand;
        }
    }
    best_rect
}

/// Computes an anchored rectangle for `zone` that yields space to an opposite-side anchored
/// window when that neighbor's committed geometry extends past the midpoint (preventing overlap
/// during manual `Left` + `Right` or `Top` + `Bottom` snapping).
pub fn compute_paired_anchor_rect(
    zone: AnchorZone,
    work: WmRect,
    gap: i32,
    opposite_occupied_edge: Option<i32>,
    own_min: WindowMinSize,
) -> WmRect {
    let base = compute_anchor_rect(zone, work, gap);
    let Some(opp_edge) = opposite_occupied_edge else {
        return base;
    };
    let g = gap.clamp(0, 32);
    let (mw, mh) = own_min.effective();
    let work_r = work.x + work.width - g;
    let work_b = work.y + work.height - g;

    match zone {
        AnchorZone::Right => {
            let start_x = opp_edge.max(work.x + g);
            let avail_w = work_r - start_x;
            if start_x > base.x && avail_w >= mw {
                WmRect { x: start_x, y: base.y, width: avail_w, height: base.height }
            } else {
                base
            }
        }
        AnchorZone::Left => {
            let end_x = opp_edge.min(work_r);
            let avail_w = end_x - base.x;
            if end_x < base.x + base.width && avail_w >= mw {
                WmRect { x: base.x, y: base.y, width: avail_w, height: base.height }
            } else {
                base
            }
        }
        AnchorZone::Bottom => {
            let start_y = opp_edge.max(work.y + g);
            let avail_h = work_b - start_y;
            if start_y > base.y && avail_h >= mh {
                WmRect { x: base.x, y: start_y, width: base.width, height: avail_h }
            } else {
                base
            }
        }
        AnchorZone::Top => {
            let end_y = opp_edge.min(work_b);
            let avail_h = end_y - base.y;
            if end_y < base.y + base.height && avail_h >= mh {
                WmRect { x: base.x, y: base.y, width: base.width, height: avail_h }
            } else {
                base
            }
        }
        _ => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK_1280: WmRect = WmRect {
        x: 0,
        y: 0,
        width: 1280,
        height: 752,
    };

    #[test]
    fn test_unconstrained_adaptive_tiles_match_symmetric_non_overlapping_grids() {
        for n in 1..=9 {
            let mins = vec![WindowMinSize::unconstrained(); n];
            let rects = compute_adaptive_tile_rects(&mins, WORK_1280, 6);
            assert_eq!(rects.len(), n);
            assert!(!rects_have_overlap(&rects), "overlap for n={n}: {rects:?}");
            assert_eq!(score_layout(&rects, &mins, WORK_1280), 0);
        }
        // 2-window default is side-by-side 50/50
        let r2 = compute_adaptive_tile_rects(&[WindowMinSize::unconstrained(); 2], WORK_1280, 6);
        assert_eq!(r2[0].x, 6);
        assert_eq!(r2[0].width, 631);
        assert_eq!(r2[1].x, 643);
        assert_eq!(r2[1].width, 631);
    }

    #[test]
    fn test_two_wide_windows_switch_to_stacked_rows_with_zero_overlap() {
        let mins = [WindowMinSize::new(720, 300), WindowMinSize::new(720, 300)];
        let rects = compute_adaptive_tile_rects(&mins, WORK_1280, 6);
        assert_eq!(rects.len(), 2);
        assert_eq!(score_layout(&rects, &mins, WORK_1280), 0);
        // Must stack vertically since 720 + 6 + 720 > 1268
        assert_eq!(rects[0].x, rects[1].x);
        assert!(rects[0].y + rects[0].height <= rects[1].y);
    }

    #[test]
    fn test_tall_window_in_three_and_four_window_grids_waterfills_without_overlap() {
        // Reproduces real-world Bes Store (min_h=450) alongside Terminal & Editor on 1280x752
        let mins3 = [
            WindowMinSize::new(300, 180),
            WindowMinSize::new(300, 180),
            WindowMinSize::new(500, 450),
        ];
        let r3 = compute_adaptive_tile_rects(&mins3, WORK_1280, 6);
        assert_eq!(score_layout(&r3, &mins3, WORK_1280), 0, "r3={r3:?}");
        assert!(!rects_have_overlap(&r3));
        assert!(r3[2].height >= 450);

        let mins4 = [
            WindowMinSize::new(300, 180),
            WindowMinSize::new(300, 180),
            WindowMinSize::new(500, 450),
            WindowMinSize::new(300, 180),
        ];
        let r4 = compute_adaptive_tile_rects(&mins4, WORK_1280, 6);
        assert_eq!(score_layout(&r4, &mins4, WORK_1280), 0, "r4={r4:?}");
        assert!(!rects_have_overlap(&r4));
        assert!(r4[2].height >= 450);
    }

    #[test]
    fn test_three_tall_windows_switch_to_three_columns_with_zero_overlap() {
        let mins = [
            WindowMinSize::new(380, 460),
            WindowMinSize::new(380, 460),
            WindowMinSize::new(380, 460),
        ];
        let r3 = compute_adaptive_tile_rects(&mins, WORK_1280, 6);
        assert_eq!(score_layout(&r3, &mins, WORK_1280), 0, "r3={r3:?}");
        assert!(!rects_have_overlap(&r3));
        assert_eq!(r3[0].y, r3[1].y);
        assert_eq!(r3[1].y, r3[2].y);
    }

    #[test]
    fn test_paired_anchor_yields_to_wide_left_neighbor_without_overlap() {
        // Left-anchored window expanded to x=760; right-anchored terminal (min_w=320) fits in 760..1280.
        let right = compute_paired_anchor_rect(
            AnchorZone::Right,
            WORK_1280,
            0,
            Some(760),
            WindowMinSize::new(320, 200),
        );
        assert_eq!(right.x, 760);
        assert_eq!(right.width, 520);
    }
}
