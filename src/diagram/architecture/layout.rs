// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Hierarchical grid layout and placement for Mermaid `architecture-beta` diagrams.

use super::super::grid::{
    BoxItem, GridEdge, GridScene, GridSpec, Rect, Stroke, container_bounds, fit_width,
    grid_origins, leaf_size, scope_padding, wrapped_lines,
};
use super::{AlignAxis, ArchDoc, Entry, GroupData, NodeData};
use crate::{Frame, MAX_HEIGHT, MAX_WIDTH, Result};
use std::collections::{HashMap, HashSet, VecDeque};

pub(super) fn render_fitted(doc: &ArchDoc, max_width: Option<usize>) -> Result<Frame> {
    fit_width("architecture diagram", max_width, doc.max_text(), |wrap| {
        build_scene(doc, wrap)
    })
}

struct ScopeLayout {
    members: Vec<Entry>,
    coords: Vec<(i32, i32)>,
    col_widths: Vec<i32>,
    row_heights: Vec<i32>,
    header: Vec<String>,
    children: HashMap<usize, ScopeLayout>,
    total_w: i32,
    total_h: i32,
}

type ScopeConstraints = HashMap<Option<usize>, Vec<(Entry, Entry, i32, i32)>>;

struct LayoutCtx<'a> {
    doc: &'a ArchDoc,
    wrapped_groups: &'a [Vec<String>],
    wrapped_nodes: &'a [Vec<String>],
    constraints: &'a ScopeConstraints,
    spec: GridSpec,
}

struct PlaceCtx<'a> {
    doc: &'a ArchDoc,
    wrapped_nodes: &'a [Vec<String>],
    spec: GridSpec,
    out: &'a mut [Option<BoxItem>],
}

fn ancestor_path(
    groups: &[GroupData],
    nodes: &[NodeData],
    member: Entry,
) -> Vec<(Option<usize>, Entry)> {
    let mut chain = Vec::new();
    let mut cur_member = member;
    let mut cur_parent = match member {
        Entry::Group(g) => groups[g].parent,
        Entry::Node(n) => nodes[n].parent,
    };
    loop {
        chain.push((cur_parent, cur_member));
        match cur_parent {
            Some(g) => {
                cur_member = Entry::Group(g);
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
    a: Entry,
    b: Entry,
) -> (Option<usize>, Entry, Entry) {
    assert_ne!(a, b, "lca_members requires distinct endpoints");
    let ca = ancestor_path(groups, nodes, a);
    let cb = ancestor_path(groups, nodes, b);
    let mut idx = 0;
    while idx < ca.len() && idx < cb.len() && ca[idx] == cb[idx] {
        idx += 1;
    }
    (ca[idx].0, ca[idx].1, cb[idx].1)
}

fn build_scene(doc: &ArchDoc, wrap: Option<usize>) -> Result<GridScene> {
    let title = match &doc.title {
        Some(t) => wrapped_lines(t, wrap),
        None => Vec::new(),
    };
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

    let spec = GridSpec::new(&wrapped_edges, !doc.edges.is_empty());

    let mut constraints: ScopeConstraints = HashMap::new();
    for align in &doc.aligns {
        let (dx, dy) = match align.axis {
            AlignAxis::Row => (1, 0),
            AlignAxis::Column => (0, 1),
        };
        for pair in align.members.windows(2) {
            let (scope, a_top, b_top) = lca_members(
                &doc.groups,
                &doc.nodes,
                Entry::Node(pair[0]),
                Entry::Node(pair[1]),
            );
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
    let root_layout = layout_scope(None, &layout_ctx)?;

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
    let box_index = |entry| match entry {
        Entry::Group(g) => g,
        Entry::Node(n) => node_offset + n,
    };
    let out_boxes: Vec<BoxItem> = boxes.into_iter().flatten().collect();
    let edges = doc
        .edges
        .iter()
        .zip(wrapped_edges)
        .map(|(edge, label)| GridEdge {
            from: box_index(edge.from),
            to: box_index(edge.to),
            from_side: Some(edge.from_side),
            to_side: Some(edge.to_side),
            tail: edge.tail,
            head: edge.head,
            stroke: Stroke::Solid,
            label,
        })
        .collect();

    Ok(GridScene {
        title,
        boxes: out_boxes,
        edges,
    })
}

fn layout_scope(scope: Option<usize>, ctx: &LayoutCtx<'_>) -> Result<ScopeLayout> {
    let mut members = Vec::new();
    for (g_idx, g) in ctx.doc.groups.iter().enumerate() {
        if g.parent == scope {
            members.push(Entry::Group(g_idx));
        }
    }
    for (n_idx, n) in ctx.doc.nodes.iter().enumerate() {
        if n.parent == scope {
            members.push(Entry::Node(n_idx));
        }
    }

    let mut children = HashMap::new();
    let mut member_sizes = Vec::with_capacity(members.len());
    for &member in &members {
        match member {
            Entry::Group(g_idx) => {
                let sub = layout_scope(Some(g_idx), ctx)?;
                member_sizes.push((sub.total_w, sub.total_h));
                children.insert(g_idx, sub);
            }
            Entry::Node(n_idx) => {
                if ctx.doc.nodes[n_idx].junction {
                    member_sizes.push((3, 3));
                } else {
                    member_sizes.push(leaf_size(&ctx.wrapped_nodes[n_idx]));
                }
            }
        }
    }

    let member_idx: HashMap<Entry, usize> =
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
    if num_cols > MAX_WIDTH || num_rows > MAX_HEIGHT {
        return Err(format!(
            "Dimensions must be 1..={MAX_WIDTH} columns and 1..={MAX_HEIGHT} rows"
        ));
    }

    let mut col_widths = vec![3i32; num_cols];
    let mut row_heights = vec![3i32; num_rows];
    for (&(cx, cy), &(mw, mh)) in coords.iter().zip(&member_sizes) {
        col_widths[cx as usize] = col_widths[cx as usize].max(mw);
        row_heights[cy as usize] = row_heights[cy as usize].max(mh);
    }

    let grid_w = col_widths
        .iter()
        .fold(0i32, |acc, &cw| acc.saturating_add(cw))
        .saturating_add((num_cols as i32 - 1) * ctx.spec.gap_x);
    let grid_h = row_heights
        .iter()
        .fold(0i32, |acc, &rh| acc.saturating_add(rh))
        .saturating_add((num_rows as i32 - 1) * ctx.spec.gap_y);

    let header = scope
        .map(|g| ctx.wrapped_groups[g].clone())
        .unwrap_or_default();
    if scope.is_none() {
        return Ok(ScopeLayout {
            members,
            coords,
            col_widths,
            row_heights,
            header,
            children,
            total_w: grid_w,
            total_h: grid_h,
        });
    }

    let (total_w, total_h) = container_bounds(grid_w, grid_h, &header, ctx.spec);
    Ok(ScopeLayout {
        members,
        coords,
        col_widths,
        row_heights,
        header,
        children,
        total_w,
        total_h,
    })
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

    let (left_pad, top_pad) = scope_padding(scope.is_some(), layout.header.len(), ctx.spec);
    let (col_x, row_y) = grid_origins(
        &layout.col_widths,
        &layout.row_heights,
        (x, y),
        left_pad,
        top_pad,
        ctx.spec,
    );

    let group_count = ctx.doc.groups.len();
    for (&member, &(mc, mr)) in layout.members.iter().zip(&layout.coords) {
        let cell_x = col_x[mc as usize];
        let cell_y = row_y[mr as usize];
        let cell_w = layout.col_widths[mc as usize];
        let cell_h = layout.row_heights[mr as usize];
        match member {
            Entry::Group(g_idx) => {
                let sub = &layout.children[&g_idx];
                let gx = cell_x + (cell_w - sub.total_w) / 2;
                let gy = cell_y + (cell_h - sub.total_h) / 2;
                place_scope(Some(g_idx), sub, (gx, gy), ctx);
            }
            Entry::Node(n_idx) => {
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
                    let (bw, bh) = leaf_size(&lines);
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
