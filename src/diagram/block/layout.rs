// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Nested column-grid sizing, placement and scene assembly for Mermaid block diagrams.

use super::super::grid::{BoxItem, GridEdge, GridScene, Rect, fit_width, wrapped_lines};
use super::{BlockDoc, Columns, Item, NodeData, Scope, display_label};
use crate::{Frame, Result};

pub(super) fn render_fitted(doc: &BlockDoc, max_width: Option<usize>) -> Result<Frame> {
    fit_width("block diagram", max_width, doc.max_text(), |wrap| {
        render_doc(doc, wrap)
    })
}

struct Placement {
    col: usize,
    row: usize,
    span: usize,
    width: i32,
    height: i32,
    layout: Option<ScopeLayout>,
}

struct ScopeLayout {
    col_widths: Vec<i32>,
    row_heights: Vec<i32>,
    header: Vec<String>,
    placements: Vec<Placement>,
    total_w: i32,
    total_h: i32,
}

#[derive(Clone, Copy)]
struct BlockSpec {
    gap_x: i32,
    gap_y: i32,
    pad_x: i32,
    pad_y: i32,
}

struct PlaceCtx<'a> {
    wrapped: &'a [Vec<String>],
    spec: BlockSpec,
    out: &'a mut [Option<BoxItem>],
}

fn render_doc(doc: &BlockDoc, wrap: Option<usize>) -> Result<Frame> {
    let wrapped_nodes: Vec<Vec<String>> = doc
        .nodes
        .iter()
        .map(|n| {
            if n.container && !n.explicit_label {
                Vec::new()
            } else {
                wrapped_lines(&display_label(n), wrap)
            }
        })
        .collect();
    let wrapped_edges: Vec<Vec<String>> = doc
        .edges
        .iter()
        .map(|e| {
            if e.label.is_empty() || e.invisible {
                Vec::new()
            } else {
                wrapped_lines(&e.label, wrap)
            }
        })
        .collect();

    let visible_edges = doc.edges.iter().any(|e| !e.invisible);
    let max_edge_w = wrapped_edges
        .iter()
        .flatten()
        .map(String::len)
        .max()
        .unwrap_or(0) as i32;
    let spec = BlockSpec {
        gap_x: if visible_edges {
            (max_edge_w + 2).max(3)
        } else {
            1
        },
        gap_y: if visible_edges { 3 } else { 1 },
        pad_x: if visible_edges { 3 } else { 2 },
        pad_y: if visible_edges { 3 } else { 2 },
    };

    let root_layout = layout_scope(&doc.root, &doc.nodes, &wrapped_nodes, spec, true);

    let mut boxes: Vec<Option<BoxItem>> = (0..doc.nodes.len()).map(|_| None).collect();
    let mut ctx = PlaceCtx {
        wrapped: &wrapped_nodes,
        spec,
        out: &mut boxes,
    };
    place_boxes(&doc.root, &root_layout, (0, 0), None, &mut ctx);

    let mut out_boxes = Vec::with_capacity(doc.nodes.len());
    let mut index_map = vec![None; doc.nodes.len()];
    for (idx, b) in boxes.into_iter().enumerate() {
        if let Some(item) = b {
            index_map[idx] = Some(out_boxes.len());
            out_boxes.push(item);
        }
    }

    let mut edges = Vec::new();
    for (edge, label) in doc.edges.iter().zip(wrapped_edges) {
        if !edge.invisible
            && let (Some(from), Some(to)) = (index_map[edge.from], index_map[edge.to])
            && from != to
        {
            edges.push(GridEdge {
                from,
                to,
                from_side: None,
                to_side: None,
                tail: edge.tail,
                head: edge.head,
                stroke: edge.stroke,
                label,
            });
        }
    }

    GridScene {
        title: None,
        boxes: out_boxes,
        edges,
    }
    .render()
}

fn layout_scope(
    scope: &Scope,
    nodes: &[NodeData],
    wrapped: &[Vec<String>],
    spec: BlockSpec,
    is_root: bool,
) -> ScopeLayout {
    let mut children = Vec::with_capacity(scope.items.len());
    for item in &scope.items {
        match item {
            Item::Node(idx) => {
                let lines = &wrapped[*idx];
                let inner_w = lines.iter().map(String::len).max().unwrap_or(0).max(1) as i32;
                let inner_h = lines.len().max(1) as i32;
                children.push((nodes[*idx].span, inner_w + 4, inner_h + 2, None));
            }
            Item::Space => {
                children.push((1, 1, 1, None));
            }
            Item::Composite(sub) => {
                let span = sub.box_node.map_or(1, |idx| nodes[idx].span);
                let sub_layout = layout_scope(sub, nodes, wrapped, spec, false);
                children.push((
                    span,
                    sub_layout.total_w,
                    sub_layout.total_h,
                    Some(sub_layout),
                ));
            }
        }
    }

    let col_limit = match scope.columns {
        Some(Columns::Fixed(c)) => c,
        _ => usize::MAX,
    };

    let mut placements = Vec::with_capacity(scope.items.len());
    let mut col_pos = 0usize;
    let mut max_cols = 1usize;
    let mut max_rows = 1usize;

    for (span_req, w, h, sub) in children {
        let (col, row, used) = if col_limit == usize::MAX {
            let c = col_pos;
            col_pos += span_req;
            (c, 0, span_req)
        } else {
            let c = col_pos % col_limit;
            let r = col_pos / col_limit;
            let rem = col_limit - c;
            let used = span_req.min(rem).max(1);
            col_pos += used;
            (c, r, used)
        };
        max_cols = max_cols.max(col + used);
        max_rows = max_rows.max(row + 1);
        placements.push(Placement {
            col,
            row,
            span: used,
            width: w,
            height: h,
            layout: sub,
        });
    }

    let mut col_widths = vec![1i32; max_cols];
    let mut row_heights = vec![3i32; max_rows];
    for p in &placements {
        row_heights[p.row] = row_heights[p.row].max(p.height);
        if p.span == 1 {
            col_widths[p.col] = col_widths[p.col].max(p.width);
        }
    }
    for p in &placements {
        if p.span > 1 {
            let span_sum: i32 = col_widths[p.col..p.col + p.span].iter().sum::<i32>()
                + (p.span as i32 - 1) * spec.gap_x;
            if p.width > span_sum {
                let deficit = p.width - span_sum;
                let base = deficit / p.span as i32;
                let rem = deficit % p.span as i32;
                for offset in 0..p.span {
                    col_widths[p.col + offset] += base + i32::from((offset as i32) < rem);
                }
            }
        }
    }

    let grid_w = col_widths.iter().sum::<i32>() + (max_cols as i32 - 1).max(0) * spec.gap_x;
    let grid_h = row_heights.iter().sum::<i32>() + (max_rows as i32 - 1).max(0) * spec.gap_y;

    let header = scope
        .box_node
        .map(|idx| wrapped[idx].clone())
        .unwrap_or_default();
    if is_root {
        return ScopeLayout {
            col_widths,
            row_heights,
            header,
            placements,
            total_w: grid_w,
            total_h: grid_h,
        };
    }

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
    let total_w = (grid_w + 2 * spec.pad_x).max(header_w).max(5);
    let total_h = (grid_h + top_pad + spec.pad_y).max(top_pad + 1);
    ScopeLayout {
        col_widths,
        row_heights,
        header,
        placements,
        total_w,
        total_h,
    }
}

fn place_boxes(
    scope: &Scope,
    layout: &ScopeLayout,
    origin: (i32, i32),
    allocated_size: Option<(i32, i32)>,
    ctx: &mut PlaceCtx<'_>,
) {
    let (x, y) = origin;
    let (box_w, box_h) = allocated_size.unwrap_or((layout.total_w, layout.total_h));
    if let Some(idx) = scope.box_node {
        ctx.out[idx] = Some(BoxItem {
            rect: Rect {
                x,
                y,
                w: box_w,
                h: box_h,
            },
            lines: layout.header.clone(),
            container: true,
        });
    }

    let top_pad = if scope.box_node.is_none() {
        0
    } else if layout.header.is_empty() {
        ctx.spec.pad_y
    } else {
        1 + layout.header.len() as i32 + 1
    };
    let left_pad = if scope.box_node.is_none() {
        0
    } else {
        ctx.spec.pad_x
    };

    let mut col_x = Vec::with_capacity(layout.col_widths.len());
    let mut cx = x + left_pad;
    for &cw in &layout.col_widths {
        col_x.push(cx);
        cx += cw + ctx.spec.gap_x;
    }

    let mut row_y = Vec::with_capacity(layout.row_heights.len());
    let mut ry = y + top_pad;
    for &rh in &layout.row_heights {
        row_y.push(ry);
        ry += rh + ctx.spec.gap_y;
    }

    for (item, place) in scope.items.iter().zip(&layout.placements) {
        let bx = col_x[place.col];
        let by = row_y[place.row];
        let bw = layout.col_widths[place.col..place.col + place.span]
            .iter()
            .sum::<i32>()
            + (place.span as i32 - 1) * ctx.spec.gap_x;
        let bh = layout.row_heights[place.row];
        match item {
            Item::Node(idx) => {
                ctx.out[*idx] = Some(BoxItem {
                    rect: Rect {
                        x: bx,
                        y: by,
                        w: bw,
                        h: bh,
                    },
                    lines: ctx.wrapped[*idx].clone(),
                    container: false,
                });
            }
            Item::Space => {}
            Item::Composite(sub) => {
                if let Some(sub_layout) = &place.layout {
                    place_boxes(sub, sub_layout, (bx, by), Some((bw, bh)), ctx);
                }
            }
        }
    }
}
