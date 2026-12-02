// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Orthogonal edge routing, label placement and canvas drawing for grid diagrams.

use super::{BoxIndex, BoxItem, GridEdge, Rect, Side};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap};

const MAX_ROUTE_COORDS: usize = 72;

pub(super) struct RouteEnv<'a> {
    pub(super) boxes: &'a [BoxItem],
    pub(super) box_index: &'a BoxIndex,
    pub(super) enclosed_by: &'a [Vec<usize>],
    pub(super) hull: (i32, i32, i32, i32),
    pub(super) used_h: &'a BTreeMap<i32, Vec<(i32, i32)>>,
    pub(super) used_v: &'a BTreeMap<i32, Vec<(i32, i32)>>,
    pub(super) crossing_cost: u64,
}

fn container_segment_cost(
    box_item: &BoxItem,
    horizontal: bool,
    fixed: i32,
    span: (i32, i32),
    overlap: u64,
) -> u64 {
    let r = box_item.rect;
    let lines = box_item.lines.len() as i32;
    let ty1 = r.y + lines;
    if horizontal {
        if fixed == r.y || fixed == r.bottom() || (lines > 0 && fixed > r.y && fixed <= ty1) {
            return overlap * 100_000;
        }
        let mut touches = 0u64;
        if span.0 <= r.x && r.x <= span.1 {
            touches += 1;
        }
        if r.right() != r.x && span.0 <= r.right() && r.right() <= span.1 {
            touches += 1;
        }
        return touches * 2;
    }
    if fixed == r.x || fixed == r.right() {
        return overlap * 100_000;
    }
    let title_hits = if lines > 0 && span.0 <= ty1 && span.1 > r.y {
        (span.1.min(ty1) - span.0.max(r.y + 1) + 1) as u64
    } else {
        0
    };
    let mut touches = 0u64;
    if span.0 <= r.y && r.y <= span.1 {
        touches += 1;
    }
    if r.bottom() != r.y
        && span.0 <= r.bottom()
        && r.bottom() <= span.1
        && !(lines > 0 && r.bottom() <= ty1)
    {
        touches += 1;
    }
    title_hits * 100_000 + touches * 2
}

pub(super) fn segment_cost(
    env: &RouteEnv<'_>,
    edge: &GridEdge,
    a: (i32, i32),
    b: (i32, i32),
) -> u64 {
    let dist = (a.0.abs_diff(b.0) + a.1.abs_diff(b.1)) as u64;
    if dist == 0 {
        return 0;
    }
    let horizontal = a.1 == b.1;
    let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
    let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
    let mut cost = dist;

    let box_ids = if horizontal {
        env.box_index.at_row(a.1)
    } else {
        env.box_index.at_col(a.0)
    };
    for &bi in box_ids {
        let box_item = &env.boxes[bi];
        let r = box_item.rect;
        if x1 < r.x || x0 > r.right() || y1 < r.y || y0 > r.bottom() {
            continue;
        }
        let (fixed, span) = if horizontal {
            (a.1, (x0.max(r.x), x1.min(r.right())))
        } else {
            (a.0, (y0.max(r.y), y1.min(r.bottom())))
        };
        let overlap = (span.1 - span.0 + 1) as u64;
        let related = box_item.container
            && (bi == edge.from
                || bi == edge.to
                || env.enclosed_by[edge.from].contains(&bi)
                || env.enclosed_by[edge.to].contains(&bi));
        if !related {
            cost += overlap * 100_000;
        } else {
            cost += container_segment_cost(box_item, horizontal, fixed, span, overlap);
        }
    }

    if horizontal {
        if let Some(spans) = env.used_h.get(&a.1) {
            for &(ux0, ux1) in spans {
                if x0 <= ux1 && ux0 <= x1 {
                    cost += (x1.min(ux1) - x0.max(ux0) + 1) as u64 * 500;
                }
            }
        }
        for (_, spans) in env.used_v.range(x0..=x1) {
            for &(uy0, uy1) in spans {
                if a.1 >= uy0 && a.1 <= uy1 {
                    cost += env.crossing_cost;
                }
            }
        }
    } else {
        if let Some(spans) = env.used_v.get(&a.0) {
            for &(uy0, uy1) in spans {
                if y0 <= uy1 && uy0 <= y1 {
                    cost += (y1.min(uy1) - y0.max(uy0) + 1) as u64 * 500;
                }
            }
        }
        for (_, spans) in env.used_h.range(y0..=y1) {
            for &(ux0, ux1) in spans {
                if a.0 >= ux0 && a.0 <= ux1 {
                    cost += env.crossing_cost;
                }
            }
        }
    }
    cost
}

fn trim_coords(coords: &mut Vec<i32>, limits: (i32, i32), span: (i32, i32), mid: i32) {
    if coords.len() <= MAX_ROUTE_COORDS {
        return;
    }
    let (lo, hi) = limits;
    let (a, b) = span;
    coords.retain(|&v| {
        v == lo
            || v == hi
            || v == a
            || v == b
            || v == mid
            || (v >= a.min(b) - 6 && v <= a.max(b) + 6)
    });
    if coords.len() <= MAX_ROUTE_COORDS {
        return;
    }
    let anchors = [lo, hi, a, b, mid];
    let mut kept: Vec<i32> = coords
        .iter()
        .copied()
        .filter(|v| anchors.contains(v))
        .collect();
    let step = coords.len().div_ceil(MAX_ROUTE_COORDS - kept.len());
    for (i, &v) in coords.iter().enumerate() {
        if i % step == 0 && !anchors.contains(&v) {
            kept.push(v);
        }
    }
    kept.sort_unstable();
    kept.dedup();
    *coords = kept;
}

pub(super) fn route_edge(
    env: &RouteEnv<'_>,
    edge: &GridEdge,
    sides: (Side, Side),
    start_pt: (i32, i32),
    end_pt: (i32, i32),
) -> Vec<(i32, i32)> {
    let from_dir = usize::from(matches!(sides.0, Side::Top | Side::Bottom));
    let to_dir = usize::from(matches!(sides.1, Side::Top | Side::Bottom));
    let mid_x = (start_pt.0 + end_pt.0) / 2;
    let mid_y = (start_pt.1 + end_pt.1) / 2;
    let base_dist = start_pt.0.abs_diff(end_pt.0) as u64 + start_pt.1.abs_diff(end_pt.1) as u64;
    let mut candidates: Vec<Vec<(i32, i32)>> = Vec::new();
    if start_pt.0 == end_pt.0 || start_pt.1 == end_pt.1 {
        candidates.push(vec![start_pt, end_pt]);
    } else {
        candidates.push(vec![
            start_pt,
            (mid_x, start_pt.1),
            (mid_x, end_pt.1),
            end_pt,
        ]);
        candidates.push(vec![
            start_pt,
            (start_pt.0, mid_y),
            (end_pt.0, mid_y),
            end_pt,
        ]);
        candidates.push(vec![start_pt, (end_pt.0, start_pt.1), end_pt]);
        candidates.push(vec![start_pt, (start_pt.0, end_pt.1), end_pt]);
    }

    let mut best_direct: Option<(u64, Vec<(i32, i32)>)> = None;
    for path in candidates {
        let mut cost = (path.len().saturating_sub(2) as u64) * 16;
        let first_dir = usize::from(path[0].0 == path[1].0);
        let last_dir = usize::from(path[path.len() - 2].0 == path[path.len() - 1].0);
        if first_dir != from_dir {
            cost += 20;
        }
        if last_dir != to_dir {
            cost += 20;
        }
        for pair in path.windows(2) {
            cost += segment_cost(env, edge, pair[0], pair[1]);
        }
        if cost.saturating_sub(base_dist) < 500
            && best_direct.as_ref().is_none_or(|(best, _)| cost < *best)
        {
            best_direct = Some((cost, path));
        }
    }
    if let Some((_, path)) = best_direct {
        return simplify(path);
    }

    let mut xs = vec![env.hull.0, env.hull.2, start_pt.0, end_pt.0, mid_x];
    let mut ys = vec![env.hull.1, env.hull.3, start_pt.1, end_pt.1, mid_y];
    for b in env.boxes {
        let r = b.rect;
        xs.extend([r.x - 2, r.x - 1, r.right() + 1, r.right() + 2]);
        ys.extend([r.y - 2, r.y - 1, r.bottom() + 1, r.bottom() + 2]);
    }
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    trim_coords(
        &mut xs,
        (env.hull.0, env.hull.2),
        (start_pt.0, end_pt.0),
        mid_x,
    );
    trim_coords(
        &mut ys,
        (env.hull.1, env.hull.3),
        (start_pt.1, end_pt.1),
        mid_y,
    );

    let w = xs.len();
    let h = ys.len();
    let sx = xs.binary_search(&start_pt.0).expect("start x");
    let sy = ys.binary_search(&start_pt.1).expect("start y");
    let gx = xs.binary_search(&end_pt.0).expect("goal x");
    let gy = ys.binary_search(&end_pt.1).expect("goal y");

    let states = w * h * 2;
    let mut dist = vec![u64::MAX; states];
    let mut prev = vec![usize::MAX; states];
    let mut heap = BinaryHeap::new();
    let idx = |x: usize, y: usize, dir: usize| (y * w + x) * 2 + dir;
    let heuristic =
        |pt: (i32, i32)| pt.0.abs_diff(end_pt.0) as u64 + pt.1.abs_diff(end_pt.1) as u64;
    let h_start = heuristic(start_pt);

    for dir in 0..2 {
        let s = idx(sx, sy, dir);
        let init = if dir == from_dir { 0 } else { 20 };
        dist[s] = init;
        heap.push((Reverse(init + h_start), Reverse(init), s));
    }

    while let Some((Reverse(_f), Reverse(cost), state)) = heap.pop() {
        if cost != dist[state] {
            continue;
        }
        let x = (state / 2) % w;
        let y = (state / 2) / w;
        let dir = state % 2;
        if (x, y) == (gx, gy) {
            break;
        }
        let cur_pt = (xs[x], ys[y]);
        let neighbors = [
            (x.checked_sub(1), Some(y), 0),
            ((x + 1 < w).then_some(x + 1), Some(y), 0),
            (Some(x), y.checked_sub(1), 1),
            (Some(x), (y + 1 < h).then_some(y + 1), 1),
        ];
        for (nx, ny, ndir) in neighbors {
            let (Some(nx), Some(ny)) = (nx, ny) else {
                continue;
            };
            let next_pt = (xs[nx], ys[ny]);
            let turn = if ndir == dir { 0 } else { 16 };
            let goal_turn = if (nx, ny) == (gx, gy) && ndir != to_dir {
                20
            } else {
                0
            };
            let step = segment_cost(env, edge, cur_pt, next_pt);
            let next_cost = cost + turn + goal_turn + step;
            let ns = idx(nx, ny, ndir);
            if next_cost < dist[ns] {
                dist[ns] = next_cost;
                prev[ns] = state;
                heap.push((
                    Reverse(next_cost + heuristic(next_pt)),
                    Reverse(next_cost),
                    ns,
                ));
            }
        }
    }

    let g0 = idx(gx, gy, 0);
    let g1 = idx(gx, gy, 1);
    let mut cur = if dist[g0] <= dist[g1] { g0 } else { g1 };
    let mut rev_pts = Vec::new();
    while cur != usize::MAX {
        let x = (cur / 2) % w;
        let y = (cur / 2) / w;
        rev_pts.push((xs[x], ys[y]));
        cur = prev[cur];
    }
    rev_pts.reverse();
    simplify(rev_pts)
}

fn simplify(mut points: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    points.dedup();
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(points.len().max(2));
    for pt in points {
        while out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            if (a.0 == b.0 && b.0 == pt.0) || (a.1 == b.1 && b.1 == pt.1) {
                out.pop();
            } else {
                break;
            }
        }
        out.push(pt);
    }
    if out.len() == 1 {
        out.push(out[0]);
    }
    out
}

pub(super) fn auto_sides(from: &Rect, to: &Rect, edge: &GridEdge) -> (Side, Side) {
    let x_overlap = from.x <= to.right() && to.x <= from.right();
    let y_overlap = from.y <= to.bottom() && to.y <= from.bottom();
    let default = if x_overlap && !y_overlap {
        if to.y > from.bottom() {
            (Side::Bottom, Side::Top)
        } else {
            (Side::Top, Side::Bottom)
        }
    } else if y_overlap && !x_overlap {
        if to.x > from.right() {
            (Side::Right, Side::Left)
        } else {
            (Side::Left, Side::Right)
        }
    } else {
        let (fcx, fcy) = from.center();
        let (tcx, tcy) = to.center();
        let (dx, dy) = (tcx - fcx, tcy - fcy);
        if dx.abs() >= dy.abs() {
            if dx >= 0 {
                (Side::Right, Side::Left)
            } else {
                (Side::Left, Side::Right)
            }
        } else if dy >= 0 {
            (Side::Bottom, Side::Top)
        } else {
            (Side::Top, Side::Bottom)
        }
    };
    (
        edge.from_side.unwrap_or(default.0),
        edge.to_side.unwrap_or(default.1),
    )
}

struct PortRef {
    other_coord: i32,
    edge_idx: usize,
    is_from: bool,
}

pub(super) fn distribute_ports(
    boxes: &[BoxItem],
    edges: &[GridEdge],
    sides: &[(Side, Side)],
) -> Vec<((i32, i32), (i32, i32))> {
    let mut ports = vec![((0, 0), (0, 0)); edges.len()];
    let mut groups: HashMap<(usize, u8), Vec<PortRef>> = HashMap::new();
    let side_key = |s: Side| match s {
        Side::Left => 0,
        Side::Right => 1,
        Side::Top => 2,
        Side::Bottom => 3,
    };
    for (idx, (edge, &(fs, ts))) in edges.iter().zip(sides).enumerate() {
        let fc = boxes[edge.from].rect.center();
        let tc = boxes[edge.to].rect.center();
        let key_coord = |side: Side, other: (i32, i32)| match side {
            Side::Left | Side::Right => other.1,
            Side::Top | Side::Bottom => other.0,
        };
        groups
            .entry((edge.from, side_key(fs)))
            .or_default()
            .push(PortRef {
                other_coord: key_coord(fs, tc),
                edge_idx: idx,
                is_from: true,
            });
        groups
            .entry((edge.to, side_key(ts)))
            .or_default()
            .push(PortRef {
                other_coord: key_coord(ts, fc),
                edge_idx: idx,
                is_from: false,
            });
    }

    for ((box_idx, sk), mut list) in groups {
        list.sort_by_key(|p| (p.other_coord, p.edge_idx, p.is_from));
        let rect = boxes[box_idx].rect;
        let side = [Side::Left, Side::Right, Side::Top, Side::Bottom][sk as usize];
        let count = list.len();
        for (rank, port) in list.iter().enumerate() {
            let pt = if rect.is_junction() {
                (rect.x, rect.y)
            } else {
                match side {
                    Side::Left | Side::Right => {
                        let x = if side == Side::Left {
                            rect.x
                        } else {
                            rect.right()
                        };
                        let span = (rect.h - 2).max(1) as usize;
                        let offset =
                            ((rank * 2 + 1) * span.saturating_sub(1) / (2 * count)).min(span - 1);
                        let y = rect.y + 1 + offset as i32;
                        (x, y)
                    }
                    Side::Top | Side::Bottom => {
                        let y = if side == Side::Top {
                            rect.y
                        } else {
                            rect.bottom()
                        };
                        let span = (rect.w - 2).max(1) as usize;
                        let offset =
                            ((rank * 2 + 1) * span.saturating_sub(1) / (2 * count)).min(span - 1);
                        let x = rect.x + 1 + offset as i32;
                        (x, y)
                    }
                }
            };
            if port.is_from {
                ports[port.edge_idx].0 = pt;
            } else {
                ports[port.edge_idx].1 = pt;
            }
        }
    }
    ports
}
