// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Nested column-grid sizing, placement and scene assembly for Mermaid block diagrams.

use super::super::grid::{
    BoxItem, GridEdge, GridScene, GridSpec, Rect, container_bounds, fit_width, grid_origins,
    leaf_size, scope_padding, wrapped_lines,
};
use super::{BlockDoc, Columns, Item, NodeData, Scope, display_label};
use crate::{Frame, MAX_HEIGHT, MAX_WIDTH, Result};

pub(super) fn render_fitted(doc: &BlockDoc, max_width: Option<usize>) -> Result<Frame> {
    fit_width("block diagram", max_width, doc.max_text(), |wrap| {
        build_scene(doc, wrap)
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

struct PlaceCtx<'a> {
    wrapped: &'a [Vec<String>],
    spec: GridSpec,
    out: &'a mut [Option<BoxItem>],
}

fn build_scene(doc: &BlockDoc, wrap: Option<usize>) -> Result<GridScene> {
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
    let spec = GridSpec::new(&wrapped_edges, visible_edges);

    let root_layout = layout_scope(&doc.root, &doc.nodes, &wrapped_nodes, spec, true)?;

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

    Ok(GridScene {
        title: Vec::new(),
        boxes: out_boxes,
        edges,
    })
}

fn layout_scope(
    scope: &Scope,
    nodes: &[NodeData],
    wrapped: &[Vec<String>],
    spec: GridSpec,
    is_root: bool,
) -> Result<ScopeLayout> {
    let mut children = Vec::with_capacity(scope.items.len());
    for item in &scope.items {
        match item {
            Item::Node(idx) => {
                let (w, h) = leaf_size(&wrapped[*idx]);
                children.push((nodes[*idx].span, w, h, None));
            }
            Item::Space => {
                children.push((1, 1, 1, None));
            }
            Item::Composite(sub) => {
                let span = sub.box_node.map_or(1, |idx| nodes[idx].span);
                let sub_layout = layout_scope(sub, nodes, wrapped, spec, false)?;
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
        Some(Columns::Fixed(c)) => Some(c),
        _ => None,
    };

    let mut placements = Vec::with_capacity(scope.items.len());
    let mut col_pos = 0usize;
    let mut max_cols = 1usize;
    let mut max_rows = 1usize;

    for (span_req, w, h, sub) in children {
        let (col, row, used) = match col_limit {
            None => {
                let c = col_pos;
                col_pos = col_pos
                    .checked_add(span_req)
                    .ok_or("Block diagram column count exceeds limit")?;
                (c, 0, span_req)
            }
            Some(limit) => {
                let c = col_pos % limit;
                let r = col_pos / limit;
                let rem = limit - c;
                let used = span_req.min(rem).max(1);
                col_pos += used;
                (c, r, used)
            }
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

    if max_cols > MAX_WIDTH || max_rows > MAX_HEIGHT {
        return Err(format!(
            "Dimensions must be 1..={MAX_WIDTH} columns and 1..={MAX_HEIGHT} rows"
        ));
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
            let span_sum: i32 = col_widths[p.col..p.col + p.span]
                .iter()
                .fold(0i32, |acc, &cw| acc.saturating_add(cw))
                .saturating_add((p.span as i32 - 1) * spec.gap_x);
            if p.width > span_sum {
                let deficit = p.width - span_sum;
                let base = deficit / p.span as i32;
                let rem = deficit % p.span as i32;
                for offset in 0..p.span {
                    col_widths[p.col + offset] = col_widths[p.col + offset]
                        .saturating_add(base + i32::from((offset as i32) < rem));
                }
            }
        }
    }

    let grid_w = col_widths
        .iter()
        .fold(0i32, |acc, &cw| acc.saturating_add(cw))
        .saturating_add((max_cols as i32 - 1).max(0) * spec.gap_x);
    let grid_h = row_heights
        .iter()
        .fold(0i32, |acc, &rh| acc.saturating_add(rh))
        .saturating_add((max_rows as i32 - 1).max(0) * spec.gap_y);

    let header = scope
        .box_node
        .map(|idx| wrapped[idx].clone())
        .unwrap_or_default();
    if is_root {
        return Ok(ScopeLayout {
            col_widths,
            row_heights,
            header,
            placements,
            total_w: grid_w,
            total_h: grid_h,
        });
    }

    let (total_w, total_h) = container_bounds(grid_w, grid_h, &header, spec);
    Ok(ScopeLayout {
        col_widths,
        row_heights,
        header,
        placements,
        total_w,
        total_h,
    })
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

    let (left_pad, top_pad) =
        scope_padding(scope.box_node.is_some(), layout.header.len(), ctx.spec);
    let (col_x, row_y) = grid_origins(
        &layout.col_widths,
        &layout.row_heights,
        (x, y),
        left_pad,
        top_pad,
        ctx.spec,
    );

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
