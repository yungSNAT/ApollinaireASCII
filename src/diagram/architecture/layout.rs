// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Hierarchical grid layout and placement for Mermaid `architecture-beta` diagrams.

use super::super::grid::{BoxItem, GridEdge, GridScene, Rect, Stroke, fit_width, wrapped_lines};
use super::{AlignAxis, ArchDoc, GroupData, NodeData};
use crate::{Frame, Result};
use std::collections::{HashMap, HashSet, VecDeque};

pub(super) fn render_fitted(doc: &ArchDoc, max_width: Option<usize>) -> Result<Frame> {
    fit_width("architecture diagram", max_width, doc.max_text(), |wrap| {
        render_doc(doc, wrap)
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Member {
    Node(usize),
    Group(usize),
}

struct ScopeLayout {
    members: Vec<Member>,
    coords: Vec<(i32, i32)>,
    col_widths: Vec<i32>,
    row_heights: Vec<i32>,
    header: Vec<String>,
    children: HashMap<usize, ScopeLayout>,
    total_w: i32,
    total_h: i32,
}

#[derive(Clone, Copy)]
struct ArchSpec {
    gap_x: i32,
    gap_y: i32,
    pad_x: i32,
    pad_y: i32,
}

type ScopeConstraints = HashMap<Option<usize>, Vec<(Member, Member, i32, i32)>>;

struct LayoutCtx<'a> {
    doc: &'a ArchDoc,
    wrapped_groups: &'a [Vec<String>],
    wrapped_nodes: &'a [Vec<String>],
    constraints: &'a ScopeConstraints,
    spec: ArchSpec,
}

struct PlaceCtx<'a> {
    doc: &'a ArchDoc,
    wrapped_nodes: &'a [Vec<String>],
    spec: ArchSpec,
    out: &'a mut [Option<BoxItem>],
}

fn ancestor_path(
    groups: &[GroupData],
    parent: Option<usize>,
    child: Member,
) -> Vec<(Option<usize>, Member)> {
    let mut chain = Vec::new();
    let mut cur_member = child;
    let mut cur_parent = parent;
    loop {
        chain.push((cur_parent, cur_member));
        match cur_parent {
            Some(g) => {
                cur_member = Member::Group(g);
                cur_parent = groups[g].parent;
            }
            None => break,
        }
    }
    chain.reverse();
    chain
}

fn lca_members(
    groups: &[GroupData],
    nodes: &[NodeData],
    a: usize,
    b: usize,
) -> (Option<usize>, Member, Member) {
    let ca = ancestor_path(groups, nodes[a].parent, Member::Node(a));
    let cb = ancestor_path(groups, nodes[b].parent, Member::Node(b));
    let mut idx = 0;
    while idx < ca.len() && idx < cb.len() && ca[idx] == cb[idx] {
        idx += 1;
    }
    (ca[idx].0, ca[idx].1, cb[idx].1)
}

fn render_doc(doc: &ArchDoc, wrap: Option<usize>) -> Result<Frame> {
    let wrapped_groups: Vec<Vec<String>> = doc
        .groups
        .iter()
        .map(|g| match &g.title {
            Some(t) if !t.is_empty() => wrapped_lines(t, wrap),
            _ => Vec::new(),
        })
        .collect();
    let wrapped_nodes: Vec<Vec<String>> = doc
        .nodes
        .iter()
        .map(|n| {
            if n.junction {
                Vec::new()
            } else {
                wrapped_lines(&n.title, wrap)
            }
        })
        .collect();
    let wrapped_edges: Vec<Vec<String>> = doc
        .edges
        .iter()
        .map(|e| {
            if e.label.is_empty() {
                Vec::new()
            } else {
                wrapped_lines(&e.label, wrap)
            }
        })
        .collect();

    let has_edges = !doc.edges.is_empty();
    let max_edge_w = wrapped_edges
        .iter()
        .flatten()
        .map(String::len)
        .max()
        .unwrap_or(0) as i32;
    let spec = ArchSpec {
        gap_x: if has_edges {
            (max_edge_w + 2).max(3)
        } else {
            1
        },
        gap_y: if has_edges { 3 } else { 1 },
        pad_x: if has_edges { 3 } else { 2 },
        pad_y: if has_edges { 3 } else { 2 },
    };

    let mut constraints: ScopeConstraints = HashMap::new();
    for align in &doc.aligns {
        let (dx, dy) = match align.axis {
            AlignAxis::Row => (1, 0),
            AlignAxis::Column => (0, 1),
        };
        for pair in align.members.windows(2) {
            let (scope, a_top, b_top) = lca_members(&doc.groups, &doc.nodes, pair[0], pair[1]);
            if a_top != b_top {
                constraints
                    .entry(scope)
                    .or_default()
                    .push((a_top, b_top, dx, dy));
            }
        }
    }
    for edge in &doc.edges {
        let (scope, a_top, b_top) = lca_members(&doc.groups, &doc.nodes, edge.from, edge.to);
        let from_vec = edge.from_side.step();
        let to_vec = edge.to_side.step();
        let mut dx = (from_vec.0 - to_vec.0).signum();
        let mut dy = (from_vec.1 - to_vec.1).signum();
        if (dx, dy) == (0, 0) {
            if from_vec.0 != 0 {
                dy = 1;
            } else {
                dx = 1;
            }
        }
        constraints
            .entry(scope)
            .or_default()
            .push((a_top, b_top, dx, dy));
    }

    let layout_ctx = LayoutCtx {
        doc,
        wrapped_groups: &wrapped_groups,
        wrapped_nodes: &wrapped_nodes,
        constraints: &constraints,
        spec,
    };
    let root_layout = layout_scope(None, &layout_ctx);

    let mut boxes: Vec<Option<BoxItem>> = (0..doc.groups.len() + doc.nodes.len())
        .map(|_| None)
        .collect();
    let mut place_ctx = PlaceCtx {
        doc,
        wrapped_nodes: &wrapped_nodes,
        spec,
        out: &mut boxes,
    };
    place_scope(None, &root_layout, (0, 0), &mut place_ctx);

    let node_offset = doc.groups.len();
    let out_boxes: Vec<BoxItem> = boxes.into_iter().flatten().collect();
    let edges = doc
        .edges
        .iter()
        .zip(wrapped_edges)
        .map(|(edge, label)| GridEdge {
            from: node_offset + edge.from,
            to: node_offset + edge.to,
            from_side: Some(edge.from_side),
            to_side: Some(edge.to_side),
            tail: edge.tail,
            head: edge.head,
            stroke: Stroke::Solid,
            label,
        })
        .collect();

    GridScene {
        title: doc.title.clone(),
        boxes: out_boxes,
        edges,
    }
    .render()
}

fn layout_scope(scope: Option<usize>, ctx: &LayoutCtx<'_>) -> ScopeLayout {
    let mut members = Vec::new();
    for (g_idx, g) in ctx.doc.groups.iter().enumerate() {
        if g.parent == scope {
            members.push(Member::Group(g_idx));
        }
    }
    for (n_idx, n) in ctx.doc.nodes.iter().enumerate() {
        if n.parent == scope {
            members.push(Member::Node(n_idx));
        }
    }

    let mut children = HashMap::new();
    let mut member_sizes = Vec::with_capacity(members.len());
    for &member in &members {
        match member {
            Member::Group(g_idx) => {
                let sub = layout_scope(Some(g_idx), ctx);
                member_sizes.push((sub.total_w, sub.total_h));
                children.insert(g_idx, sub);
            }
            Member::Node(n_idx) => {
                if ctx.doc.nodes[n_idx].junction {
                    member_sizes.push((3, 3));
                } else {
                    let lines = &ctx.wrapped_nodes[n_idx];
                    let inner_w = lines.iter().map(String::len).max().unwrap_or(0).max(1) as i32;
                    let inner_h = lines.len().max(1) as i32;
                    member_sizes.push((inner_w + 4, inner_h + 2));
                }
            }
        }
    }

    let member_idx: HashMap<Member, usize> =
        members.iter().enumerate().map(|(i, &m)| (m, i)).collect();
    let mut adj: Vec<Vec<(usize, i32, i32)>> = vec![Vec::new(); members.len()];
    if let Some(edges) = ctx.constraints.get(&scope) {
        for &(a, b, dx, dy) in edges {
            if let (Some(&ia), Some(&ib)) = (member_idx.get(&a), member_idx.get(&b)) {
                adj[ia].push((ib, dx, dy));
                adj[ib].push((ia, -dx, -dy));
            }
        }
    }

    let mut coords = vec![(0, 0); members.len()];
    let mut visited = vec![false; members.len()];
    let mut strip_x = 0i32;
    let mut strip_y = 0i32;
    let mut row_max_y = 0i32;

    for start in 0..members.len() {
        if visited[start] {
            continue;
        }
        let mut comp_pos: HashMap<usize, (i32, i32)> = HashMap::new();
        let mut used: HashSet<(i32, i32)> = HashSet::new();
        let mut queue = VecDeque::new();

        visited[start] = true;
        comp_pos.insert(start, (0, 0));
        used.insert((0, 0));
        queue.push_back(start);

        while let Some(u) = queue.pop_front() {
            let (ux, uy) = comp_pos[&u];
            for &(v, dx, dy) in &adj[u] {
                if visited[v] {
                    continue;
                }
                visited[v] = true;
                let pos = find_free_cell(ux + dx, uy + dy, (dx, dy), &used);
                used.insert(pos);
                comp_pos.insert(v, pos);
                queue.push_back(v);
            }
        }

        let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for &(cx, cy) in comp_pos.values() {
            min_x = min_x.min(cx);
            min_y = min_y.min(cy);
            max_x = max_x.max(cx);
            max_y = max_y.max(cy);
        }
        let comp_w = max_x - min_x + 1;
        let comp_h = max_y - min_y + 1;
        if strip_x > 0 && strip_x + comp_w > 6 {
            strip_x = 0;
            strip_y += row_max_y + 1;
            row_max_y = 0;
        }
        for (idx, (cx, cy)) in comp_pos {
            coords[idx] = (strip_x + cx - min_x, strip_y + cy - min_y);
        }
        strip_x += comp_w;
        row_max_y = row_max_y.max(comp_h);
    }

    let num_cols = coords
        .iter()
        .map(|&(x, _)| x as usize + 1)
        .max()
        .unwrap_or(1);
    let num_rows = coords
        .iter()
        .map(|&(_, y)| y as usize + 1)
        .max()
        .unwrap_or(1);
    let mut col_widths = vec![3i32; num_cols];
    let mut row_heights = vec![3i32; num_rows];
    for (&(cx, cy), &(mw, mh)) in coords.iter().zip(&member_sizes) {
        col_widths[cx as usize] = col_widths[cx as usize].max(mw);
        row_heights[cy as usize] = row_heights[cy as usize].max(mh);
    }

    let grid_w = col_widths.iter().sum::<i32>() + (num_cols as i32 - 1) * ctx.spec.gap_x;
    let grid_h = row_heights.iter().sum::<i32>() + (num_rows as i32 - 1) * ctx.spec.gap_y;

    let header = scope
        .map(|g| ctx.wrapped_groups[g].clone())
        .unwrap_or_default();
    if scope.is_none() {
        return ScopeLayout {
            members,
            coords,
            col_widths,
            row_heights,
            header,
            children,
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
        ctx.spec.pad_y
    } else {
        1 + header.len() as i32 + 1
    };
    let total_w = (grid_w + 2 * ctx.spec.pad_x).max(header_w).max(5);
    let total_h = (grid_h + top_pad + ctx.spec.pad_y).max(top_pad + 1);
    ScopeLayout {
        members,
        coords,
        col_widths,
        row_heights,
        header,
        children,
        total_w,
        total_h,
    }
}

fn find_free_cell(tx: i32, ty: i32, dir: (i32, i32), used: &HashSet<(i32, i32)>) -> (i32, i32) {
    if !used.contains(&(tx, ty)) {
        return (tx, ty);
    }
    let (dx, dy) = if dir.1 != 0 { (1, 0) } else { (0, 1) };
    let mut step = 1i32;
    loop {
        for sign in [1, -1] {
            let pt = (tx + dx * step * sign, ty + dy * step * sign);
            if !used.contains(&pt) {
                return pt;
            }
        }
        step += 1;
    }
}

fn place_scope(
    scope: Option<usize>,
    layout: &ScopeLayout,
    origin: (i32, i32),
    ctx: &mut PlaceCtx<'_>,
) {
    let (x, y) = origin;
    if let Some(g) = scope {
        ctx.out[g] = Some(BoxItem {
            rect: Rect {
                x,
                y,
                w: layout.total_w,
                h: layout.total_h,
            },
            lines: layout.header.clone(),
            container: true,
        });
    }

    let top_pad = if scope.is_none() {
        0
    } else if layout.header.is_empty() {
        ctx.spec.pad_y
    } else {
        1 + layout.header.len() as i32 + 1
    };
    let left_pad = if scope.is_none() { 0 } else { ctx.spec.pad_x };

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

    let group_count = ctx.doc.groups.len();
    for (&member, &(mc, mr)) in layout.members.iter().zip(&layout.coords) {
        let cell_x = col_x[mc as usize];
        let cell_y = row_y[mr as usize];
        let cell_w = layout.col_widths[mc as usize];
        let cell_h = layout.row_heights[mr as usize];
        match member {
            Member::Group(g_idx) => {
                let sub = &layout.children[&g_idx];
                let gx = cell_x + (cell_w - sub.total_w) / 2;
                let gy = cell_y + (cell_h - sub.total_h) / 2;
                place_scope(Some(g_idx), sub, (gx, gy), ctx);
            }
            Member::Node(n_idx) => {
                if ctx.doc.nodes[n_idx].junction {
                    ctx.out[group_count + n_idx] = Some(BoxItem {
                        rect: Rect {
                            x: cell_x + cell_w / 2,
                            y: cell_y + cell_h / 2,
                            w: 1,
                            h: 1,
                        },
                        lines: Vec::new(),
                        container: false,
                    });
                } else {
                    let lines = ctx.wrapped_nodes[n_idx].clone();
                    let inner_w = lines.iter().map(String::len).max().unwrap_or(0).max(1) as i32;
                    let inner_h = lines.len().max(1) as i32;
                    let bw = inner_w + 4;
                    let bh = inner_h + 2;
                    let bx = cell_x + (cell_w - bw) / 2;
                    let by = cell_y + (cell_h - bh) / 2;
                    ctx.out[group_count + n_idx] = Some(BoxItem {
                        rect: Rect {
                            x: bx,
                            y: by,
                            w: bw,
                            h: bh,
                        },
                        lines,
                        container: false,
                    });
                }
            }
        }
    }
}
