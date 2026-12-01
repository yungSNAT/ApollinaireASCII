// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Shared 2D grid, container, junction, orthogonal edge router and `--max-width` fitter for
//! block and architecture diagrams.

use super::graph::{check_max_width, wrap_lines};
use super::{case_sensitive_accessibility, decode};
use crate::{Canvas, Frame, Result, dimensions};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

#[derive(Default)]
pub(super) struct MermaidScanner {
    in_directive: bool,
    in_acc_descr: bool,
}

impl MermaidScanner {
    pub(super) fn next_line<'a>(&mut self, number: usize, raw: &'a str) -> Result<Option<&'a str>> {
        let mut line = raw.trim();
        if self.in_directive {
            if let Some(end) = line.find("}%%") {
                line = line[end + 3..].trim();
                self.in_directive = false;
            } else {
                return Ok(None);
            }
        }
        if self.in_acc_descr {
            let trimmed = decode(number, line)?;
            if trimmed.contains('}') {
                self.in_acc_descr = false;
            }
            return Ok(None);
        }
        if line.is_empty() {
            return Ok(None);
        }
        if line.starts_with("%%{") {
            if let Some(end) = line[3..].find("}%%") {
                line = line[end + 6..].trim();
            } else {
                self.in_directive = true;
                return Ok(None);
            }
        }
        line = strip_line_comment(line);
        if line.is_empty() {
            return Ok(None);
        }
        if let Some(multiline) = case_sensitive_accessibility(line) {
            if multiline {
                let open = line.find('{').expect("multiline brace");
                if !decode(number, &line[open + 1..])?.contains('}') {
                    self.in_acc_descr = true;
                }
            } else {
                let colon = line.find(':').expect("accessibility colon");
                let _ = decode(number, line[colon + 1..].trim())?;
            }
            return Ok(None);
        }
        Ok(Some(line))
    }
}

fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut quote = 0u8;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'%' && bytes.get(i + 1) == Some(&b'%') {
            return line[..i].trim_end();
        }
        i += 1;
    }
    line
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    pub(super) fn step(self) -> (i32, i32) {
        match self {
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
            Self::Top => (0, -1),
            Self::Bottom => (0, 1),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EndMark {
    Arrow,
    Circle,
    Cross,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stroke {
    Solid,
    Dotted,
    Thick,
}

#[derive(Clone, Copy)]
pub(super) struct Rect {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) w: i32,
    pub(super) h: i32,
}

impl Rect {
    pub(super) fn right(self) -> i32 {
        self.x + self.w - 1
    }

    pub(super) fn bottom(self) -> i32 {
        self.y + self.h - 1
    }

    pub(super) fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }

    fn encloses(self, inner: Self) -> bool {
        self.x <= inner.x
            && self.right() >= inner.right()
            && self.y <= inner.y
            && self.bottom() >= inner.bottom()
    }

    fn center(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }

    fn is_junction(self) -> bool {
        self.w == 1 && self.h == 1
    }
}

pub(super) struct BoxItem {
    pub(super) rect: Rect,
    pub(super) lines: Vec<String>,
    pub(super) container: bool,
}

pub(super) struct GridEdge {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) from_side: Option<Side>,
    pub(super) to_side: Option<Side>,
    pub(super) tail: Option<EndMark>,
    pub(super) head: Option<EndMark>,
    pub(super) stroke: Stroke,
    pub(super) label: Vec<String>,
}

pub(super) struct GridScene {
    pub(super) title: Option<String>,
    pub(super) boxes: Vec<BoxItem>,
    pub(super) edges: Vec<GridEdge>,
}

/// Binary-search a line-wrapping width so `build` produces a frame within `max_width` columns.
pub(super) fn fit_width(
    kind: &str,
    max_width: Option<usize>,
    max_text: usize,
    build: impl Fn(Option<usize>) -> Result<Frame>,
) -> Result<Frame> {
    let Some(limit) = max_width else {
        return build(None);
    };
    check_max_width(limit)?;
    if let Ok(frame) = build(None)
        && frame.width() <= limit
    {
        return Ok(frame);
    }
    let mut lo = 1usize;
    let mut hi = max_text.max(1).min(limit.max(1));
    let mut best: Option<Frame> = None;
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        match build(Some(mid)) {
            Ok(frame) if frame.width() <= limit => {
                best = Some(frame);
                lo = mid + 1;
            }
            _ => {
                if mid == 1 {
                    break;
                }
                hi = mid - 1;
            }
        }
    }
    best.ok_or_else(|| format!("The {kind} cannot fit within {limit} columns"))
}

/// Wrap raw text (splitting existing newlines first) to `wrap_width` columns.
pub(super) fn wrapped_lines(text: &str, wrap_width: Option<usize>) -> Vec<String> {
    let raw: Vec<&str> = if text.is_empty() {
        vec![""]
    } else {
        text.split('\n').collect()
    };
    let Some(width) = wrap_width else {
        return raw.into_iter().map(str::to_owned).collect();
    };
    raw.into_iter()
        .flat_map(|line| wrap_lines(line, width))
        .collect()
}

struct PlacedEdge {
    points: Vec<(i32, i32)>,
    from_border: (i32, i32),
    to_border: (i32, i32),
    from_is_junction: bool,
    to_is_junction: bool,
    from_step: (i32, i32),
    to_step: (i32, i32),
    tail: Option<EndMark>,
    head: Option<EndMark>,
    stroke: Stroke,
    label: Vec<String>,
    label_pos: Option<(i32, i32, usize)>,
}

impl GridScene {
    pub(super) fn render(&self) -> Result<Frame> {
        let mut enclosed_by = vec![Vec::new(); self.boxes.len()];
        for (i, inner) in self.boxes.iter().enumerate() {
            for (c, outer) in self.boxes.iter().enumerate() {
                if c != i && outer.container && outer.rect.encloses(inner.rect) {
                    enclosed_by[i].push(c);
                }
            }
        }

        let sides: Vec<(Side, Side)> = self
            .edges
            .iter()
            .map(|edge| auto_sides(&self.boxes[edge.from].rect, &self.boxes[edge.to].rect, edge))
            .collect();
        let ports = distribute_ports(&self.boxes, &self.edges, &sides);

        let (mut box_min_x, mut box_min_y, mut box_max_x, mut box_max_y) =
            (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for b in &self.boxes {
            box_min_x = box_min_x.min(b.rect.x);
            box_min_y = box_min_y.min(b.rect.y);
            box_max_x = box_max_x.max(b.rect.right());
            box_max_y = box_max_y.max(b.rect.bottom());
        }

        let mut used_h: Vec<(i32, i32, i32)> = Vec::new();
        let mut used_v: Vec<(i32, i32, i32)> = Vec::new();
        let mut placed = Vec::with_capacity(self.edges.len());

        for (index, edge) in self.edges.iter().enumerate() {
            let (from_side, to_side) = sides[index];
            let (from_border, to_border) = ports[index];
            let from_step = from_side.step();
            let to_step = to_side.step();
            let start_pt = (from_border.0 + from_step.0, from_border.1 + from_step.1);
            let end_pt = (to_border.0 + to_step.0, to_border.1 + to_step.1);

            let points = route_edge(
                &self.boxes,
                &enclosed_by,
                edge,
                (from_side, to_side),
                start_pt,
                end_pt,
                (box_min_x - 3, box_min_y - 3, box_max_x + 3, box_max_y + 3),
                &used_h,
                &used_v,
            );
            for pair in points.windows(2) {
                if pair[0].1 == pair[1].1 {
                    used_h.push((
                        pair[0].1,
                        pair[0].0.min(pair[1].0),
                        pair[0].0.max(pair[1].0),
                    ));
                } else {
                    used_v.push((
                        pair[0].0,
                        pair[0].1.min(pair[1].1),
                        pair[0].1.max(pair[1].1),
                    ));
                }
            }
            let label_pos = place_label(&points, &edge.label, &self.boxes);
            placed.push(PlacedEdge {
                points,
                from_border,
                to_border,
                from_is_junction: self.boxes[edge.from].rect.is_junction(),
                to_is_junction: self.boxes[edge.to].rect.is_junction(),
                from_step,
                to_step,
                tail: edge.tail,
                head: edge.head,
                stroke: edge.stroke,
                label: edge.label.clone(),
                label_pos,
            });
        }

        let (mut min_x, mut min_y, mut max_x, mut max_y) =
            (box_min_x, box_min_y, box_max_x, box_max_y);
        for edge in &placed {
            for &(x, y) in &edge.points {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            if let Some((lx, ly, lw)) = edge.label_pos {
                min_x = min_x.min(lx);
                min_y = min_y.min(ly);
                max_x = max_x.max(lx + lw as i32 - 1);
                max_y = max_y.max(ly + edge.label.len() as i32 - 1);
            }
        }
        let title_offset = if let Some(title) = &self.title {
            min_y -= 2;
            max_x = max_x.max(min_x + title.len() as i32 - 1);
            true
        } else {
            false
        };

        let width = usize::try_from(max_x - min_x + 1).unwrap_or(usize::MAX);
        let height = usize::try_from(max_y - min_y + 1).unwrap_or(usize::MAX);
        dimensions(width, height)?;

        let ox = -min_x;
        let oy = -min_y;
        let mut canvas = Canvas::new(width, height)?;
        if title_offset && let Some(title) = &self.title {
            let tx = ((width - title.len()) / 2) as i32;
            canvas.text(tx, 0, title)?;
        }

        let mut order: Vec<usize> = (0..self.boxes.len()).collect();
        order.sort_by_key(|&i| {
            (
                !self.boxes[i].container,
                Reverse(self.boxes[i].rect.w * self.boxes[i].rect.h),
                i,
            )
        });
        for idx in order {
            draw_box(&mut canvas, &self.boxes[idx], ox, oy)?;
        }
        draw_edges(&mut canvas, &placed, width, height, ox, oy)?;
        Ok(canvas.finish())
    }
}

fn auto_sides(from: &Rect, to: &Rect, edge: &GridEdge) -> (Side, Side) {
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

fn distribute_ports(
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

fn segment_cost(
    boxes: &[BoxItem],
    enclosed_by: &[Vec<usize>],
    edge: &GridEdge,
    a: (i32, i32),
    b: (i32, i32),
    used_h: &[(i32, i32, i32)],
    used_v: &[(i32, i32, i32)],
) -> u64 {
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
        for (bi, box_item) in boxes.iter().enumerate() {
            if !box_item.rect.contains(cur.0, cur.1) {
                continue;
            }
            if !box_item.container {
                cell_cost += 100_000;
                continue;
            }
            let related = bi == edge.from
                || bi == edge.to
                || enclosed_by[edge.from].contains(&bi)
                || enclosed_by[edge.to].contains(&bi);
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
        for &(y, ux0, ux1) in used_h {
            if y == a.1 && x0 <= ux1 && ux0 <= x1 {
                cost += (x1.min(ux1) - x0.max(ux0) + 1) as u64 * 500;
            }
        }
        for &(vx, uy0, uy1) in used_v {
            if vx >= x0 && vx <= x1 && a.1 >= uy0 && a.1 <= uy1 {
                cost += 4;
            }
        }
    } else {
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        for &(x, uy0, uy1) in used_v {
            if x == a.0 && y0 <= uy1 && uy0 <= y1 {
                cost += (y1.min(uy1) - y0.max(uy0) + 1) as u64 * 500;
            }
        }
        for &(hy, ux0, ux1) in used_h {
            if hy >= y0 && hy <= y1 && a.0 >= ux0 && a.0 <= ux1 {
                cost += 4;
            }
        }
    }
    cost
}

fn trim_coords(coords: &mut Vec<i32>, hull_lo: i32, hull_hi: i32, a: i32, b: i32, mid: i32) {
    if coords.len() > 72 {
        coords.retain(|&v| {
            v == hull_lo
                || v == hull_hi
                || v == a
                || v == b
                || v == mid
                || (v >= a.min(b) - 6 && v <= a.max(b) + 6)
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn route_edge(
    boxes: &[BoxItem],
    enclosed_by: &[Vec<usize>],
    edge: &GridEdge,
    sides: (Side, Side),
    start_pt: (i32, i32),
    end_pt: (i32, i32),
    hull: (i32, i32, i32, i32),
    used_h: &[(i32, i32, i32)],
    used_v: &[(i32, i32, i32)],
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
            cost += segment_cost(boxes, enclosed_by, edge, pair[0], pair[1], used_h, used_v);
        }
        if cost < 500 && best_direct.as_ref().is_none_or(|(best, _)| cost < *best) {
            best_direct = Some((cost, path));
        }
    }
    if let Some((_, path)) = best_direct {
        return simplify(path);
    }

    let mut xs = vec![hull.0, hull.2, start_pt.0, end_pt.0, mid_x];
    let mut ys = vec![hull.1, hull.3, start_pt.1, end_pt.1, mid_y];
    for b in boxes {
        let r = b.rect;
        xs.extend([r.x - 2, r.x - 1, r.right() + 1, r.right() + 2]);
        ys.extend([r.y - 2, r.y - 1, r.bottom() + 1, r.bottom() + 2]);
    }
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    trim_coords(&mut xs, hull.0, hull.2, start_pt.0, end_pt.0, mid_x);
    trim_coords(&mut ys, hull.1, hull.3, start_pt.1, end_pt.1, mid_y);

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
            let step = segment_cost(boxes, enclosed_by, edge, cur_pt, next_pt, used_h, used_v);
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

fn place_label(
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

fn draw_box(canvas: &mut Canvas, item: &BoxItem, ox: i32, oy: i32) -> Result<()> {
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

fn draw_edges(
    canvas: &mut Canvas,
    edges: &[PlacedEdge],
    width: usize,
    height: usize,
    ox: i32,
    oy: i32,
) -> Result<()> {
    let mut layer = vec![b' '; width * height];
    let mut bends = Vec::new();
    let mut heads = Vec::new();
    let mut joins = Vec::new();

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
                let idx = cur.1 as usize * width + cur.0 as usize;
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
        layer[y as usize * width + x as usize] = b'+';
    }
    for (x, y) in joins {
        canvas.set(x, y, b'+')?;
    }
    for ((x, y), ch) in heads {
        layer[y as usize * width + x as usize] = ch;
    }

    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let stroke = layer[y as usize * width + x as usize];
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
