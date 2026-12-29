// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Checked grid dimensions, padding helpers, container index and per-cell box and edge counts.

use super::BoxItem;
use crate::{MAX_WIDTH, Result, dimensions};

pub(in crate::diagram) fn grid_overflow() -> String {
    dimensions(MAX_WIDTH + 1, 1).unwrap_err()
}

pub(in crate::diagram) fn checked_i32(value: usize) -> Result<i32> {
    i32::try_from(value).map_err(|_| grid_overflow())
}

pub(in crate::diagram) fn checked_add(a: i32, b: i32) -> Result<i32> {
    a.checked_add(b).ok_or_else(grid_overflow)
}

pub(in crate::diagram) fn checked_mul(a: i32, b: i32) -> Result<i32> {
    a.checked_mul(b).ok_or_else(grid_overflow)
}

pub(in crate::diagram) fn checked_span(sizes: &[i32], count: usize, gap: i32) -> Result<i32> {
    let mut sum = 0i32;
    for &size in sizes {
        sum = checked_add(sum, size)?;
    }
    let gaps = checked_i32(count.saturating_sub(1))?;
    checked_add(sum, checked_mul(gaps, gap)?)
}

#[derive(Clone, Copy)]
pub(in crate::diagram) struct GridSpec {
    pub(in crate::diagram) gap_x: i32,
    pub(in crate::diagram) gap_y: i32,
    pub(in crate::diagram) pad_x: i32,
    pub(in crate::diagram) pad_y: i32,
}

impl GridSpec {
    pub(in crate::diagram) fn new(
        wrapped_edges: &[Vec<String>],
        visible_edges: bool,
    ) -> Result<Self> {
        let max_edge = wrapped_edges
            .iter()
            .flatten()
            .map(String::len)
            .max()
            .unwrap_or(0);
        let max_edge_w = checked_i32(max_edge)?;
        let gap_x = if visible_edges {
            checked_add(max_edge_w, 2)?.max(3)
        } else {
            1
        };
        Ok(Self {
            gap_x,
            gap_y: if visible_edges { 3 } else { 1 },
            pad_x: if visible_edges { 3 } else { 2 },
            pad_y: if visible_edges { 3 } else { 2 },
        })
    }
}

pub(in crate::diagram) fn leaf_size(lines: &[String]) -> Result<(i32, i32)> {
    let inner_w = checked_i32(lines.iter().map(String::len).max().unwrap_or(0).max(1))?;
    let inner_h = checked_i32(lines.len().max(1))?;
    Ok((checked_add(inner_w, 4)?, checked_add(inner_h, 2)?))
}

pub(in crate::diagram) fn container_bounds(
    grid_w: i32,
    grid_h: i32,
    header: &[String],
    spec: GridSpec,
) -> Result<(i32, i32)> {
    let header_w = match header.iter().map(String::len).max() {
        Some(w) => checked_add(checked_i32(w)?, 4)?,
        None => 0,
    };
    let top_pad = if header.is_empty() {
        spec.pad_y
    } else {
        checked_add(checked_i32(header.len())?, 2)?
    };
    let total_w = checked_add(grid_w, checked_mul(2, spec.pad_x)?)?
        .max(header_w)
        .max(5);
    let total_h =
        checked_add(checked_add(grid_h, top_pad)?, spec.pad_y)?.max(checked_add(top_pad, 1)?);
    Ok((total_w, total_h))
}

pub(in crate::diagram) fn scope_padding(
    has_box: bool,
    header_len: usize,
    spec: GridSpec,
) -> Result<(i32, i32)> {
    if !has_box {
        return Ok((0, 0));
    }
    let top_pad = if header_len == 0 {
        spec.pad_y
    } else {
        checked_add(checked_i32(header_len)?, 2)?
    };
    Ok((spec.pad_x, top_pad))
}

pub(in crate::diagram) fn grid_origins(
    col_widths: &[i32],
    row_heights: &[i32],
    origin: (i32, i32),
    left_pad: i32,
    top_pad: i32,
    spec: GridSpec,
) -> Result<(Vec<i32>, Vec<i32>)> {
    let mut col_x = Vec::with_capacity(col_widths.len());
    let mut cx = checked_add(origin.0, left_pad)?;
    for &cw in col_widths {
        col_x.push(cx);
        cx = checked_add(checked_add(cx, cw)?, spec.gap_x)?;
    }
    let mut row_y = Vec::with_capacity(row_heights.len());
    let mut ry = checked_add(origin.1, top_pad)?;
    for &rh in row_heights {
        row_y.push(ry);
        ry = checked_add(checked_add(ry, rh)?, spec.gap_y)?;
    }
    Ok((col_x, row_y))
}

/// The containers on each row and column of the hull, and the columns and rows where a route can
/// turn: the hull's edges and both sides of every box.
pub(in crate::diagram) struct BoxIndex {
    x0: i32,
    y0: i32,
    by_y: Vec<Vec<usize>>,
    by_x: Vec<Vec<usize>>,
    pub(super) xs: Vec<i32>,
    pub(super) ys: Vec<i32>,
}

impl BoxIndex {
    pub(super) fn new(boxes: &[BoxItem], hull: (i32, i32, i32, i32)) -> Self {
        let (x0, y0, x1, y1) = hull;
        let w = usize::try_from((i64::from(x1) - i64::from(x0) + 1).max(0)).unwrap_or(0);
        let h = usize::try_from((i64::from(y1) - i64::from(y0) + 1).max(0)).unwrap_or(0);
        let mut by_x = vec![Vec::new(); w];
        let mut by_y = vec![Vec::new(); h];
        for (bi, b) in boxes.iter().enumerate().filter(|(_, b)| b.container) {
            let r = b.rect;
            for x in r.x.max(x0)..=r.right().min(x1) {
                by_x[(x - x0) as usize].push(bi);
            }
            for y in r.y.max(y0)..=r.bottom().min(y1) {
                by_y[(y - y0) as usize].push(bi);
            }
        }
        let (mut xs, mut ys) = (vec![x0, x1], vec![y0, y1]);
        for b in boxes {
            let r = b.rect;
            xs.extend([r.x - 2, r.x - 1, r.right() + 1, r.right() + 2]);
            ys.extend([r.y - 2, r.y - 1, r.bottom() + 1, r.bottom() + 2]);
        }
        for turns in [&mut xs, &mut ys] {
            turns.sort_unstable();
            turns.dedup();
        }
        Self {
            x0,
            y0,
            by_y,
            by_x,
            xs,
            ys,
        }
    }

    pub(super) fn at_row(&self, y: i32) -> &[usize] {
        usize::try_from(i64::from(y) - i64::from(self.y0))
            .ok()
            .and_then(|i| self.by_y.get(i))
            .map_or(&[], Vec::as_slice)
    }

    pub(super) fn at_col(&self, x: i32) -> &[usize] {
        usize::try_from(i64::from(x) - i64::from(self.x0))
            .ok()
            .and_then(|i| self.by_x.get(i))
            .map_or(&[], Vec::as_slice)
    }
}

/// How many plain boxes cover a cell, and how many edges run through or end at it.
#[derive(Clone, Copy, Default)]
pub(in crate::diagram) struct Cell {
    pub(super) boxes: u32,
    pub(super) across: u32,
    pub(super) down: u32,
    pub(super) endpoints: u32,
}

/// Every cell of the hull, so a route's cost is a sum over its own cells however many boxes and
/// edges the diagram has.
#[derive(Clone)]
pub(in crate::diagram) struct CellGrid {
    hull: (i32, i32, i32, i32),
    cells: Vec<Cell>,
}

impl CellGrid {
    pub(super) fn new(boxes: &[BoxItem], hull: (i32, i32, i32, i32)) -> Self {
        let size = |from: i32, to: i32| (to - from + 1).max(0) as usize;
        let cells = vec![Cell::default(); size(hull.0, hull.2) * size(hull.1, hull.3)];
        let mut grid = Self { hull, cells };
        for b in boxes.iter().filter(|b| !b.container) {
            for (_, row) in grid.rows((b.rect.x, b.rect.y), (b.rect.right(), b.rect.bottom())) {
                for cell in &mut grid.cells[row] {
                    cell.boxes += 1;
                }
            }
        }
        grid
    }

    /// Record an edge's straight run from `a` to `b`.
    pub(super) fn add_run(&mut self, a: (i32, i32), b: (i32, i32)) {
        for (_, row) in self.rows(a, b) {
            for cell in &mut self.cells[row] {
                if a.1 == b.1 {
                    cell.across += 1;
                } else {
                    cell.down += 1;
                }
            }
        }
    }

    /// Record an edge endpoint cell so other edges route around it.
    pub(super) fn add_endpoint(&mut self, pt: (i32, i32)) {
        if let Some(idx) = self.cell_index(pt) {
            self.cells[idx].endpoints += 1;
        }
    }

    /// Number of edge endpoints recorded at `pt`, or `0` outside the hull.
    pub(super) fn endpoints_at(&self, pt: (i32, i32)) -> u32 {
        self.cell_index(pt)
            .map_or(0, |idx| self.cells[idx].endpoints)
    }

    fn cell_index(&self, pt: (i32, i32)) -> Option<usize> {
        let (x0, y0, x1, y1) = self.hull;
        if pt.0 < x0 || pt.0 > x1 || pt.1 < y0 || pt.1 > y1 {
            return None;
        }
        Some((pt.1 - y0) as usize * (x1 - x0 + 1) as usize + (pt.0 - x0) as usize)
    }

    /// The part inside the hull of each row of the rectangle with corners `a` and `b`.
    pub(super) fn cells(
        &self,
        a: (i32, i32),
        b: (i32, i32),
    ) -> impl Iterator<Item = (i32, &[Cell])> {
        self.rows(a, b).map(|(y, row)| (y, &self.cells[row]))
    }

    fn rows(
        &self,
        a: (i32, i32),
        b: (i32, i32),
    ) -> impl Iterator<Item = (i32, std::ops::Range<usize>)> + use<> {
        let (x0, y0, x1, y1) = self.hull;
        let (left, right) = (a.0.min(b.0).max(x0), a.0.max(b.0).min(x1));
        let (top, bottom) = (a.1.min(b.1).max(y0), a.1.max(b.1).min(y1));
        (top..=bottom).filter(move |_| left <= right).map(move |y| {
            let start = (y - y0) as usize * (x1 - x0 + 1) as usize;
            (
                y,
                start + (left - x0) as usize..start + (right - x0) as usize + 1,
            )
        })
    }
}
