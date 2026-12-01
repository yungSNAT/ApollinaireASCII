// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Orthogonal edge routing, label placement and canvas drawing for grid diagrams.

use super::{BoxItem, EndMark, GridEdge, Side, Stroke};
use crate::{Canvas, Result};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub(super) struct PlacedEdge {
    pub(super) points: Vec<(i32, i32)>,
    pub(super) from_border: (i32, i32),
    pub(super) to_border: (i32, i32),
    pub(super) from_is_junction: bool,
    pub(super) to_is_junction: bool,
    pub(super) from_step: (i32, i32),
    pub(super) to_step: (i32, i32),
    pub(super) tail: Option<EndMark>,
    pub(super) head: Option<EndMark>,
    pub(super) stroke: Stroke,
    pub(super) label: Vec<String>,
    pub(super) label_pos: Option<(i32, i32, usize)>,
}

pub(super) struct RouteEnv<'a> {
    pub(super) boxes: &'a [BoxItem],
    pub(super) enclosed_by: &'a [Vec<usize>],
    pub(super) hull: (i32, i32, i32, i32),
    pub(super) used_h: &'a [(i32, i32, i32)],
    pub(super) used_v: &'a [(i32, i32, i32)],
}

pub(super) struct DrawEnv {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) ox: i32,
    pub(super) oy: i32,
}

fn segment_cost(env: &RouteEnv<'_>, edge: &GridEdge, a: (i32, i32), b: (i32, i32)) -> u64 {
    let dist = (a.0.abs_diff(b.0) + a.1.abs_diff(b.1)) as u64;
    if dist == 0 {
        return 0;
    }
    let horizontal = a.1 == b.1;
    let dx = (b.0 - a.0).signum();
    let dy = (b.1 - a.1).signum();
    let mut cost = dist;

    let mut cur = a;
    loop {
        let mut cell_cost = 0u64;
        for (bi, box_item) in env.boxes.iter().enumerate() {
            if !box_item.rect.contains(cur.0, cur.1) {
                continue;
            }
            if !box_item.container {
                cell_cost += 100_000;
                continue;
            }
            let related = bi == edge.from
                || bi == edge.to
                || env.enclosed_by[edge.from].contains(&bi)
                || env.enclosed_by[edge.to].contains(&bi);
            if !related {
                cell_cost += 100_000;
                continue;
            }
            let r = box_item.rect;
            let on_top_or_bottom = cur.1 == r.y || cur.1 == r.bottom();
            let on_left_or_right = cur.0 == r.x || cur.0 == r.right();
            let on_title = !box_item.lines.is_empty()
                && cur.1 > r.y
                && cur.1 <= r.y + box_item.lines.len() as i32;
            if (on_top_or_bottom && on_left_or_right)
                || on_title
                || (on_top_or_bottom && horizontal)
                || (on_left_or_right && !horizontal)
            {
                cell_cost += 100_000;
            } else if on_top_or_bottom || on_left_or_right {
                cell_cost += 2;
            }
        }
        cost += cell_cost;
        if cur == b {
            break;
        }
        cur = (cur.0 + dx, cur.1 + dy);
    }

    if horizontal {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        for &(y, ux0, ux1) in env.used_h {
            if y == a.1 && x0 <= ux1 && ux0 <= x1 {
                cost += (x1.min(ux1) - x0.max(ux0) + 1) as u64 * 500;
            }
        }
        for &(vx, uy0, uy1) in env.used_v {
            if vx >= x0 && vx <= x1 && a.1 >= uy0 && a.1 <= uy1 {
                cost += 4;
            }
        }
    } else {
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        for &(x, uy0, uy1) in env.used_v {
            if x == a.0 && y0 <= uy1 && uy0 <= y1 {
                cost += (y1.min(uy1) - y0.max(uy0) + 1) as u64 * 500;
            }
        }
        for &(hy, ux0, ux1) in env.used_h {
            if hy >= y0 && hy <= y1 && a.0 >= ux0 && a.0 <= ux1 {
                cost += 4;
            }
        }
    }
    cost
}

fn trim_coords(coords: &mut Vec<i32>, limits: (i32, i32), span: (i32, i32), mid: i32) {
    if coords.len() > 72 {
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
    }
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
        if cost < 500 && best_direct.as_ref().is_none_or(|(best, _)| cost < *best) {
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

    for dir in 0..2 {
        let s = idx(sx, sy, dir);
        let init = if dir == from_dir { 0 } else { 20 };
        dist[s] = init;
        heap.push((Reverse(init), s));
    }

    while let Some((Reverse(cost), state)) = heap.pop() {
        if cost != dist[state] {
            continue;
        }
        let x = (state / 2) % w;
        let y = (state / 2) / w;
        let dir = state % 2;
        if (x, y) == (gx, gy) {
            continue;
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
                heap.push((Reverse(next_cost), ns));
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
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(points.len());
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
    out
}

pub(super) fn place_label(
    points: &[(i32, i32)],
    label: &[String],
    boxes: &[BoxItem],
) -> Option<(i32, i32, usize)> {
    if label.is_empty() {
        return None;
    }
    let label_w = label.iter().map(String::len).max().unwrap_or(1).max(1);
    let label_h = label.len() as i32;
    let mut best_seg = (0, points[0], points[1]);
    for pair in points.windows(2) {
        let len = (pair[0].0.abs_diff(pair[1].0) + pair[0].1.abs_diff(pair[1].1)) as usize;
        let horiz = usize::from(pair[0].1 == pair[1].1) * 4;
        let score = len + horiz;
        if score >= best_seg.0 {
            best_seg = (score, pair[0], pair[1]);
        }
    }
    let (_, a, b) = best_seg;
    let mx = (a.0 + b.0) / 2;
    let my = (a.1 + b.1) / 2;
    let base_x = mx - (label_w as i32) / 2;
    let offsets = if a.1 == b.1 {
        [-label_h, 1, -label_h - 1, 2]
    } else {
        [0, -1, 1, -2]
    };
    let ly = offsets
        .into_iter()
        .map(|dy| my + dy)
        .find(|&ly| {
            !boxes.iter().any(|box_item| {
                let r = box_item.rect;
                (ly..ly + label_h).any(|y| {
                    (base_x..base_x + label_w as i32).any(|x| {
                        r.contains(x, y)
                            && (!box_item.container
                                || y == r.y
                                || y == r.bottom()
                                || x == r.x
                                || x == r.right()
                                || (!box_item.lines.is_empty()
                                    && y <= r.y + box_item.lines.len() as i32))
                    })
                })
            })
        })
        .unwrap_or(my);
    Some((base_x, ly, label_w))
}

pub(super) fn draw_box(canvas: &mut Canvas, item: &BoxItem, ox: i32, oy: i32) -> Result<()> {
    let r = item.rect;
    let (x0, y0, x1, y1) = (r.x + ox, r.y + oy, r.right() + ox, r.bottom() + oy);
    if r.is_junction() {
        return canvas.set(x0, y0, b'o');
    }
    canvas.line((x0, y0), (x1, y0), b'-')?;
    canvas.line((x0, y1), (x1, y1), b'-')?;
    canvas.line((x0, y0), (x0, y1), b'|')?;
    canvas.line((x1, y0), (x1, y1), b'|')?;
    for (cx, cy) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
        canvas.set(cx, cy, b'+')?;
    }
    let inner_w = (x1 - x0 - 1).max(0) as usize;
    let inner_h = (y1 - y0 - 1).max(0) as usize;
    let start_y = if item.container {
        y0 + 1
    } else {
        y0 + 1 + (inner_h.saturating_sub(item.lines.len()) / 2) as i32
    };
    for (offset, line) in item.lines.iter().enumerate() {
        let text = &line[..line.len().min(inner_w)];
        let tx = x0 + 1 + ((inner_w - text.len()) / 2) as i32;
        canvas.text(tx, start_y + offset as i32, text)?;
    }
    Ok(())
}

fn end_char(mark: EndMark, dx: i32, dy: i32) -> u8 {
    match mark {
        EndMark::Arrow => match (dx, dy) {
            (1, _) => b'>',
            (-1, _) => b'<',
            (_, 1) => b'v',
            _ => b'^',
        },
        EndMark::Circle => b'o',
        EndMark::Cross => b'x',
    }
}

pub(super) fn draw_edges(canvas: &mut Canvas, edges: &[PlacedEdge], env: &DrawEnv) -> Result<()> {
    let mut layer = vec![b' '; env.width * env.height];
    let mut bends = Vec::new();
    let mut heads = Vec::new();
    let mut joins = Vec::new();
    let (ox, oy) = (env.ox, env.oy);

    for edge in edges {
        let pts: Vec<(i32, i32)> = edge.points.iter().map(|&(x, y)| (x + ox, y + oy)).collect();
        let fb = (edge.from_border.0 + ox, edge.from_border.1 + oy);
        let tb = (edge.to_border.0 + ox, edge.to_border.1 + oy);

        if let Some(mark) = edge.tail {
            heads.push((pts[0], end_char(mark, -edge.from_step.0, -edge.from_step.1)));
        } else if !edge.from_is_junction {
            joins.push(fb);
        }
        if let Some(mark) = edge.head {
            heads.push((
                pts[pts.len() - 1],
                end_char(mark, -edge.to_step.0, -edge.to_step.1),
            ));
        } else if !edge.to_is_junction {
            joins.push(tb);
        }

        for pair in pts.windows(2) {
            let dx = (pair[1].0 - pair[0].0).signum();
            let dy = (pair[1].1 - pair[0].1).signum();
            let stroke = match (dx == 0, edge.stroke) {
                (true, Stroke::Dotted) => b':',
                (true, _) => b'|',
                (false, Stroke::Dotted) => b'.',
                (false, Stroke::Thick) => b'=',
                (false, Stroke::Solid) => b'-',
            };
            let mut cur = pair[0];
            loop {
                let idx = cur.1 as usize * env.width + cur.0 as usize;
                if !matches!(layer[idx], b'|' | b':') {
                    layer[idx] = stroke;
                }
                if cur == pair[1] {
                    break;
                }
                cur = (cur.0 + dx, cur.1 + dy);
            }
        }
        if pts.len() > 2 {
            bends.extend_from_slice(&pts[1..pts.len() - 1]);
        }
        if edge.tail.is_none() && (pts[0].0 == pts[1].0) != (edge.from_step.0 == 0) {
            bends.push(pts[0]);
        }
        let last = pts.len() - 1;
        if edge.head.is_none() && (pts[last - 1].0 == pts[last].0) != (edge.to_step.0 == 0) {
            bends.push(pts[last]);
        }
    }

    for (x, y) in bends {
        layer[y as usize * env.width + x as usize] = b'+';
    }
    for (x, y) in joins {
        canvas.set(x, y, b'+')?;
    }
    for ((x, y), ch) in heads {
        layer[y as usize * env.width + x as usize] = ch;
    }

    for y in 0..env.height as i32 {
        for x in 0..env.width as i32 {
            let stroke = layer[y as usize * env.width + x as usize];
            if stroke != b' ' {
                let joined = if canvas.get(x, y) == Some(b' ') {
                    stroke
                } else {
                    b'+'
                };
                canvas.set(x, y, joined)?;
            }
        }
    }

    for edge in edges {
        if let Some((lx, ly, lw)) = edge.label_pos {
            for (row, line) in edge.label.iter().enumerate() {
                let tx = lx + ox + ((lw - line.len()) / 2) as i32;
                canvas.text(tx, ly + oy + row as i32, line)?;
            }
        }
    }
    Ok(())
}
