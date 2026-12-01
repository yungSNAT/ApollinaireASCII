// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Shared 2D grid, container, junction, orthogonal edge router and `--max-width` fitter for
//! block and architecture diagrams.

use super::graph::{check_max_width, wrap_lines};
use crate::{Canvas, Frame, MAX_HEIGHT, MAX_WIDTH, Result, dimensions};
use std::cmp::Reverse;

mod draw;
mod route;
mod scan;
#[cfg(test)]
mod tests;

use draw::{DrawEnv, LabelEnv, PlacedEdge, draw_box, draw_edges, place_label};
use route::{RouteEnv, auto_sides, distribute_ports, route_edge};
pub(super) use scan::{Cursor, MermaidScanner, decode_text};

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

    pub(super) fn center(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }

    fn encloses(self, inner: Self) -> bool {
        self.x <= inner.x
            && self.right() >= inner.right()
            && self.y <= inner.y
            && self.bottom() >= inner.bottom()
    }

    fn is_junction(self) -> bool {
        self.w == 1 && self.h == 1
    }
}

#[derive(Clone, Copy)]
pub(super) struct GridSpec {
    pub(super) gap_x: i32,
    pub(super) gap_y: i32,
    pub(super) pad_x: i32,
    pub(super) pad_y: i32,
}

impl GridSpec {
    pub(super) fn new(wrapped_edges: &[Vec<String>], visible_edges: bool) -> Self {
        let max_edge_w = wrapped_edges
            .iter()
            .flatten()
            .map(String::len)
            .max()
            .unwrap_or(0) as i32;
        Self {
            gap_x: if visible_edges {
                (max_edge_w + 2).max(3)
            } else {
                1
            },
            gap_y: if visible_edges { 3 } else { 1 },
            pad_x: if visible_edges { 3 } else { 2 },
            pad_y: if visible_edges { 3 } else { 2 },
        }
    }
}

pub(super) fn leaf_size(lines: &[String]) -> (i32, i32) {
    let inner_w = lines.iter().map(String::len).max().unwrap_or(0).max(1) as i32;
    let inner_h = lines.len().max(1) as i32;
    (inner_w + 4, inner_h + 2)
}

pub(super) fn container_bounds(
    grid_w: i32,
    grid_h: i32,
    header: &[String],
    spec: GridSpec,
) -> (i32, i32) {
    let header_w = header
        .iter()
        .map(String::len)
        .max()
        .map_or(0, |w| w as i32 + 4);
    let top_pad = if header.is_empty() {
        spec.pad_y
    } else {
        1 + header.len() as i32 + 1
    };
    let total_w = (grid_w.saturating_add(2 * spec.pad_x)).max(header_w).max(5);
    let total_h = (grid_h.saturating_add(top_pad).saturating_add(spec.pad_y)).max(top_pad + 1);
    (total_w, total_h)
}

pub(super) fn scope_padding(has_box: bool, header_len: usize, spec: GridSpec) -> (i32, i32) {
    if !has_box {
        return (0, 0);
    }
    let top_pad = if header_len == 0 {
        spec.pad_y
    } else {
        1 + header_len as i32 + 1
    };
    (spec.pad_x, top_pad)
}

pub(super) fn grid_origins(
    col_widths: &[i32],
    row_heights: &[i32],
    origin: (i32, i32),
    left_pad: i32,
    top_pad: i32,
    spec: GridSpec,
) -> (Vec<i32>, Vec<i32>) {
    let mut col_x = Vec::with_capacity(col_widths.len());
    let mut cx = origin.0.saturating_add(left_pad);
    for &cw in col_widths {
        col_x.push(cx);
        cx = cx.saturating_add(cw).saturating_add(spec.gap_x);
    }
    let mut row_y = Vec::with_capacity(row_heights.len());
    let mut ry = origin.1.saturating_add(top_pad);
    for &rh in row_heights {
        row_y.push(ry);
        ry = ry.saturating_add(rh).saturating_add(spec.gap_y);
    }
    (col_x, row_y)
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
    pub(super) title: Vec<String>,
    pub(super) boxes: Vec<BoxItem>,
    pub(super) edges: Vec<GridEdge>,
}

enum FitFail {
    TooWide(String),
    TooTall(String),
    Fatal(String),
}

impl FitFail {
    fn into_message(self) -> String {
        match self {
            Self::TooWide(msg) | Self::TooTall(msg) | Self::Fatal(msg) => msg,
        }
    }
}

/// Binary-search a line-wrapping width so `build` renders a scene within `max_width` columns.
pub(super) fn fit_width(
    kind: &str,
    max_width: Option<usize>,
    max_text: usize,
    build: impl Fn(Option<usize>) -> Result<GridScene>,
) -> Result<Frame> {
    let Some(limit) = max_width else {
        return build(None)?
            .render_within(None)
            .map_err(FitFail::into_message);
    };
    check_max_width(limit)?;
    match build(None)?.render_within(Some(limit)) {
        Ok(frame) => return Ok(frame),
        Err(FitFail::TooTall(err) | FitFail::Fatal(err)) => return Err(err),
        Err(FitFail::TooWide(_)) => {}
    }
    let mut lo = 1usize;
    let mut hi = max_text.max(1).min(limit.max(1));
    let mut best: Option<Frame> = None;
    let mut last_tall: Option<String> = None;
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        match build(Some(mid))?.render_within(Some(limit)) {
            Ok(frame) => {
                best = Some(frame);
                lo = mid + 1;
            }
            Err(FitFail::TooTall(err)) => {
                last_tall = Some(err);
                lo = mid + 1;
            }
            Err(FitFail::Fatal(err)) => return Err(err),
            Err(FitFail::TooWide(_)) => {
                if mid == 1 {
                    break;
                }
                hi = mid - 1;
            }
        }
    }
    best.ok_or_else(|| {
        last_tall.unwrap_or_else(|| format!("The {kind} cannot fit within {limit} columns"))
    })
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
    fn render_within(&self, width_limit: Option<usize>) -> std::result::Result<Frame, FitFail> {
        let (box_min_x, box_min_y, box_max_x, box_max_y) = if self.boxes.is_empty() {
            (0, 0, -1, -1)
        } else {
            let (mut min_x, mut min_y, mut max_x, mut max_y) =
                (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
            for b in &self.boxes {
                min_x = min_x.min(b.rect.x);
                min_y = min_y.min(b.rect.y);
                max_x = max_x.max(b.rect.right());
                max_y = max_y.max(b.rect.bottom());
            }
            (min_x, min_y, max_x, max_y)
        };
        let title_w = self.title.iter().map(String::len).max().unwrap_or(0) as i32;
        let title_h = if self.title.is_empty() {
            0
        } else {
            self.title.len() as i32 + 1
        };
        let pre_w = usize::try_from((box_max_x - box_min_x + 1).max(title_w)).unwrap_or(usize::MAX);
        let pre_h = usize::try_from(box_max_y - box_min_y + 1 + title_h).unwrap_or(usize::MAX);
        if pre_h == 0 || pre_h > MAX_HEIGHT {
            return Err(FitFail::TooTall(
                dimensions(pre_w.clamp(1, MAX_WIDTH), pre_h).unwrap_err(),
            ));
        }
        if let Some(limit) = width_limit {
            if pre_w > limit {
                return Err(FitFail::TooWide(String::new()));
            }
        } else if pre_w == 0 || pre_w > MAX_WIDTH {
            return Err(FitFail::Fatal(dimensions(pre_w, pre_h).unwrap_err()));
        }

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
                label_pos: None,
            });
        }

        let mut label_rects: Vec<Rect> = Vec::new();
        for edge in &mut placed {
            let lenv = LabelEnv {
                boxes: &self.boxes,
                used_h: &used_h,
                used_v: &used_v,
                placed: &label_rects,
            };
            edge.label_pos = place_label(&edge.points, &edge.label, &lenv);
            if let Some((lx, ly, lw)) = edge.label_pos {
                label_rects.push(Rect {
                    x: lx,
                    y: ly,
                    w: lw as i32,
                    h: edge.label.len() as i32,
                });
            }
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
        if !self.title.is_empty() {
            min_y -= title_h;
            let content_w = max_x - min_x + 1;
            if title_w > content_w {
                min_x -= (title_w - content_w) / 2;
                max_x = min_x + title_w - 1;
            }
        }

        let width = usize::try_from(max_x - min_x + 1).unwrap_or(usize::MAX);
        let height = usize::try_from(max_y - min_y + 1).unwrap_or(usize::MAX);
        if height > MAX_HEIGHT {
            return Err(FitFail::TooTall(
                dimensions(width.clamp(1, MAX_WIDTH), height).unwrap_err(),
            ));
        }
        if let Some(limit) = width_limit
            && width > limit
        {
            return Err(FitFail::TooWide(String::new()));
        }
        dimensions(width, height).map_err(FitFail::Fatal)?;

        let ox = -min_x;
        let oy = -min_y;
        let mut canvas = Canvas::new(width, height).map_err(FitFail::Fatal)?;
        for (row, line) in self.title.iter().enumerate() {
            let tx = ((width - line.len()) / 2) as i32;
            canvas.text(tx, row as i32, line).map_err(FitFail::Fatal)?;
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
            draw_box(&mut canvas, &self.boxes[idx], ox, oy).map_err(FitFail::Fatal)?;
        }
        let draw_env = DrawEnv {
            width,
            height,
            ox,
            oy,
        };
        draw_edges(&mut canvas, &placed, &draw_env).map_err(FitFail::Fatal)?;
        Ok(canvas.finish())
    }
}
