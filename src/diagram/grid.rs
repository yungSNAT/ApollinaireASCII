// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Shared 2D grid, container, junction, orthogonal edge router and `--max-width` fitter for
//! block and architecture diagrams.

use super::graph::{check_max_width, wrap_lines};
use super::{case_sensitive_accessibility, decode};
use crate::{Canvas, Frame, Result, dimensions};
use std::cmp::Reverse;
use std::collections::HashMap;

mod route;

use route::{DrawEnv, PlacedEdge, RouteEnv, draw_box, draw_edges, place_label, route_edge};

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

            let env = RouteEnv {
                boxes: &self.boxes,
                enclosed_by: &enclosed_by,
                hull: (box_min_x - 3, box_min_y - 3, box_max_x + 3, box_max_y + 3),
                used_h: &used_h,
                used_v: &used_v,
            };
            let points = route_edge(&env, edge, (from_side, to_side), start_pt, end_pt);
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
        let draw_env = DrawEnv {
            width,
            height,
            ox,
            oy,
        };
        draw_edges(&mut canvas, &placed, &draw_env)?;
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
