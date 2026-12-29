// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Shared 2D grid, container, junction, orthogonal edge router and `--max-width` fitter for
//! block and architecture diagrams.

use super::graph::{check_max_width, wrap_lines};
use crate::{Canvas, Frame, MAX_HEIGHT, MAX_WIDTH, Result, dimensions};
use std::cmp::Reverse;

mod draw;
#[cfg(test)]
mod endpoint_tests;
mod route;
mod scan;
mod spec;
#[cfg(test)]
mod tests;

use draw::{DrawEnv, LabelEnv, PlacedEdge, draw_box, draw_edges, place_label};
use route::{RouteEnv, auto_sides, distribute_ports, route_edge};
pub(super) use scan::{Cursor, MermaidScanner, decode_text, decode_text_span};
pub(super) use spec::*;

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

fn clamp_i32(v: i64) -> i32 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

impl Rect {
    pub(super) fn right(self) -> i32 {
        clamp_i32(i64::from(self.x) + i64::from(self.w) - 1)
    }

    pub(super) fn bottom(self) -> i32 {
        clamp_i32(i64::from(self.y) + i64::from(self.h) - 1)
    }

    pub(super) fn center(self) -> (i32, i32) {
        (
            clamp_i32(i64::from(self.x) + i64::from(self.w) / 2),
            clamp_i32(i64::from(self.y) + i64::from(self.h) / 2),
        )
    }

    fn encloses(self, inner: Self) -> bool {
        i64::from(self.x) <= i64::from(inner.x)
            && i64::from(self.x) + i64::from(self.w) >= i64::from(inner.x) + i64::from(inner.w)
            && i64::from(self.y) <= i64::from(inner.y)
            && i64::from(self.y) + i64::from(self.h) >= i64::from(inner.y) + i64::from(inner.h)
    }

    fn is_junction(self) -> bool {
        self.w == 1 && self.h == 1
    }
}

#[derive(Clone)]
pub(super) struct BoxItem {
    pub(super) rect: Rect,
    pub(super) lines: Vec<String>,
    pub(super) container: bool,
}

#[derive(Clone)]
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

#[derive(Clone)]
pub(super) struct GridScene {
    pub(super) title: Vec<String>,
    pub(super) boxes: Vec<BoxItem>,
    pub(super) edges: Vec<GridEdge>,
}

enum FitFail {
    /// A label covers a box or another label.
    Crowded,
    TooWide(String),
    TooTall(String),
    Fatal(String),
}

impl FitFail {
    fn into_message(self) -> String {
        match self {
            Self::TooWide(msg) | Self::TooTall(msg) | Self::Fatal(msg) => msg,
            Self::Crowded => {
                "The labels of the links do not fit between the boxes; use shorter labels".into()
            }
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
        Err(FitFail::TooWide(_) | FitFail::Crowded) => {}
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
            Err(FitFail::TooWide(_) | FitFail::Crowded) => {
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

struct SceneRouteCtx {
    box_min_x: i64,
    box_min_y: i64,
    box_max_x: i64,
    box_max_y: i64,
    title_w: i64,
    title_h: i64,
    hull: (i32, i32, i32, i32),
    enclosed_by: Vec<Vec<usize>>,
    sides: Vec<(Side, Side)>,
    ports: Vec<((i32, i32), (i32, i32))>,
    box_index: BoxIndex,
    cells: CellGrid,
}

impl GridScene {
    fn route_and_measure(
        &self,
        ctx: &SceneRouteCtx,
        width_limit: Option<usize>,
        crossing_cost: u64,
    ) -> std::result::Result<(Vec<PlacedEdge>, i64, i64, usize, usize), FitFail> {
        let mut cells = ctx.cells.clone();
        let mut placed = Vec::with_capacity(self.edges.len());

        for (index, edge) in self.edges.iter().enumerate() {
            let (from_side, to_side) = ctx.sides[index];
            let (from_border, to_border) = ctx.ports[index];
            let from_step = from_side.step();
            let to_step = to_side.step();
            let start_pt = (from_border.0 + from_step.0, from_border.1 + from_step.1);
            let end_pt = (to_border.0 + to_step.0, to_border.1 + to_step.1);

            let env = RouteEnv {
                boxes: &self.boxes,
                box_index: &ctx.box_index,
                enclosed_by: &ctx.enclosed_by,
                hull: ctx.hull,
                cells: &cells,
                crossing_cost,
                own_endpoints: [start_pt, end_pt],
            };
            let points = route_edge(&env, edge, (from_side, to_side), start_pt, end_pt);
            for pair in points.windows(2) {
                cells.add_run(pair[0], pair[1]);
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

        let mut crowded = false;
        let mut label_rects: Vec<Rect> = Vec::new();
        for edge in &mut placed {
            let lenv = LabelEnv {
                boxes: &self.boxes,
                cells: &cells,
                placed: &label_rects,
            };
            if let Some(((x, y, width), clear)) = place_label(&edge.points, &edge.label, &lenv) {
                edge.label_pos = Some((x, y, width));
                let rect = Rect {
                    x,
                    y,
                    w: width as i32,
                    h: edge.label.len() as i32,
                };
                crowded |= !clear;
                label_rects.push(rect);
            }
        }

        let (mut min_x, mut min_y, mut max_x, mut max_y) =
            (ctx.box_min_x, ctx.box_min_y, ctx.box_max_x, ctx.box_max_y);
        for edge in &placed {
            for &(x, y) in &edge.points {
                min_x = min_x.min(i64::from(x));
                min_y = min_y.min(i64::from(y));
                max_x = max_x.max(i64::from(x));
                max_y = max_y.max(i64::from(y));
            }
            if let Some((lx, ly, lw)) = edge.label_pos {
                min_x = min_x.min(i64::from(lx));
                min_y = min_y.min(i64::from(ly));
                max_x = max_x.max(i64::from(lx) + lw as i64 - 1);
                max_y = max_y.max(i64::from(ly) + edge.label.len() as i64 - 1);
            }
        }
        if !self.title.is_empty() {
            min_y -= ctx.title_h;
            let content_w = max_x - min_x + 1;
            if ctx.title_w > content_w {
                min_x -= (ctx.title_w - content_w) / 2;
                max_x = min_x + ctx.title_w - 1;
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
        if crowded {
            return Err(FitFail::Crowded);
        }
        Ok((placed, min_x, min_y, width, height))
    }

    /// Add `count` rows at `at`: a box there grows, and one after it moves.
    fn add_rows(&mut self, at: i32, count: i32) {
        for BoxItem { rect, .. } in &mut self.boxes {
            if rect.y >= at {
                rect.y = rect.y.saturating_add(count);
            } else if rect.y.saturating_add(rect.h) > at {
                rect.h = rect.h.saturating_add(count);
            }
        }
    }

    /// Give each box as many rows as links on its left or right, so that each has its own.
    fn part_links(&mut self) {
        let mut counts = vec![[0i32; 2]; self.boxes.len()];
        for edge in &self.edges {
            let rects = [edge.from, edge.to].map(|at| &self.boxes[at].rect);
            let sides = auto_sides(rects[0], rects[1], edge);
            for (at, side) in [(edge.from, sides.0), (edge.to, sides.1)] {
                match side {
                    Side::Left => counts[at][0] += 1,
                    Side::Right => counts[at][1] += 1,
                    _ => {}
                }
            }
        }
        for (at, count) in counts.into_iter().enumerate() {
            let rect = self.boxes[at].rect;
            if let rows @ 1.. = count[0].max(count[1]).min(MAX_HEIGHT as i32) - (rect.h - 2)
                && !rect.is_junction()
                && !self.boxes[at].container
            {
                self.add_rows(rect.bottom(), rows);
            }
        }
    }

    fn render_within(&self, width_limit: Option<usize>) -> std::result::Result<Frame, FitFail> {
        let mut parted = self.clone();
        parted.part_links();
        // Links share rows where a row for each does not fit.
        parted
            .render_once(width_limit)
            .or_else(|_| self.render_once(width_limit))
    }

    fn render_once(&self, width_limit: Option<usize>) -> std::result::Result<Frame, FitFail> {
        let (box_min_x, box_min_y, box_max_x, box_max_y) = if self.boxes.is_empty() {
            (0i64, 0i64, -1i64, -1i64)
        } else {
            let (mut min_x, mut min_y, mut max_x, mut max_y) =
                (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
            for b in &self.boxes {
                min_x = min_x.min(i64::from(b.rect.x));
                min_y = min_y.min(i64::from(b.rect.y));
                max_x = max_x.max(i64::from(b.rect.x) + i64::from(b.rect.w) - 1);
                max_y = max_y.max(i64::from(b.rect.y) + i64::from(b.rect.h) - 1);
            }
            (min_x, min_y, max_x, max_y)
        };
        let title_w = i64::try_from(self.title.iter().map(String::len).max().unwrap_or(0))
            .unwrap_or(i64::MAX);
        let title_h = if self.title.is_empty() {
            0i64
        } else {
            i64::try_from(self.title.len()).unwrap_or(i64::MAX - 1) + 1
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
        let hull = (
            i32::try_from(box_min_x - 3).map_err(|_| FitFail::Fatal(grid_overflow()))?,
            i32::try_from(box_min_y - 3).map_err(|_| FitFail::Fatal(grid_overflow()))?,
            i32::try_from(box_max_x + 3).map_err(|_| FitFail::Fatal(grid_overflow()))?,
            i32::try_from(box_max_y + 3).map_err(|_| FitFail::Fatal(grid_overflow()))?,
        );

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
        let box_index = BoxIndex::new(&self.boxes, hull);
        let mut cells = CellGrid::new(&self.boxes, hull);
        for (&(from_side, to_side), &(from_border, to_border)) in sides.iter().zip(&ports) {
            let from_step = from_side.step();
            let to_step = to_side.step();
            cells.add_endpoint((from_border.0 + from_step.0, from_border.1 + from_step.1));
            cells.add_endpoint((to_border.0 + to_step.0, to_border.1 + to_step.1));
        }
        let ctx = SceneRouteCtx {
            box_min_x,
            box_min_y,
            box_max_x,
            box_max_y,
            title_w,
            title_h,
            hull,
            enclosed_by,
            sides,
            ports,
            box_index,
            cells,
        };
        let (placed, min_x, min_y, width, height) = self
            .route_and_measure(&ctx, width_limit, 600)
            .or_else(|first| {
                self.route_and_measure(&ctx, width_limit, 4)
                    .map_err(|second| {
                        if matches!(second, FitFail::TooWide(_)) {
                            second
                        } else {
                            first
                        }
                    })
            })?;

        let ox = i32::try_from(-min_x).map_err(|_| FitFail::Fatal(grid_overflow()))?;
        let oy = i32::try_from(-min_y).map_err(|_| FitFail::Fatal(grid_overflow()))?;
        let mut canvas = Canvas::new(width, height).map_err(FitFail::Fatal)?;
        for (row, line) in self.title.iter().enumerate() {
            let tx = ((width - line.len()) / 2) as i32;
            canvas.text(tx, row as i32, line).map_err(FitFail::Fatal)?;
        }

        let mut order: Vec<usize> = (0..self.boxes.len()).collect();
        order.sort_by_key(|&i| {
            let r = self.boxes[i].rect;
            (
                !self.boxes[i].container,
                Reverse(i64::from(r.w) * i64::from(r.h)),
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
