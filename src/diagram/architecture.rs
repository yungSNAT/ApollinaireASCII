// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid `architecture-beta` diagrams laid out with nested groups and ports in printable ASCII;
//! see [`architecture`].

use super::grid::{
    BoxItem, EndMark, GridEdge, GridScene, MermaidScanner, Rect, Side, Stroke, fit_width,
    wrapped_lines,
};
use super::{decode, mermaid_lines};
use crate::{Frame, MAX_INPUT_BYTES, Result};
use std::collections::{HashMap, HashSet, VecDeque};

const MAX_ITEMS: usize = 1024;
const MAX_EDGES: usize = 4096;

/// Lay out a Mermaid `architecture-beta` diagram as groups, services, junctions and directional
/// links in printable ASCII.
///
/// The source starts with `architecture-beta` and may sit inside one Markdown code block fenced with
/// ```` ``` ```` or `~~~` and YAML front matter.
///
/// ```
/// use apollinaire_ascii::diagram::architecture;
/// let diagram = architecture("architecture-beta\n  service api[API]\n  service db[DB]\n  api:R --> L:db")?;
/// assert!(diagram.text().contains("API"));
/// assert!(diagram.text().contains("DB"));
/// # Ok::<(), String>(())
/// ```
pub fn architecture(source: &str) -> Result<Frame> {
    architecture_fitted(source, None)
}

pub(super) fn architecture_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The architecture diagram exceeds the 16 MiB input limit".into());
    }
    let doc = parse(source)?;
    fit_width("architecture diagram", max_width, doc.max_text(), |wrap| {
        render_doc(&doc, wrap)
    })
}

// ---- AST ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Group(usize),
    Node(usize),
}

struct GroupData {
    title: Option<String>,
    parent: Option<usize>,
}

struct NodeData {
    title: String,
    junction: bool,
    parent: Option<usize>,
}

struct EdgeData {
    from: usize,
    from_side: Side,
    tail: Option<EndMark>,
    to: usize,
    to_side: Side,
    head: Option<EndMark>,
    label: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AlignAxis {
    Row,
    Column,
}

struct AlignData {
    axis: AlignAxis,
    members: Vec<usize>,
}

struct ArchDoc {
    title: Option<String>,
    groups: Vec<GroupData>,
    nodes: Vec<NodeData>,
    edges: Vec<EdgeData>,
    aligns: Vec<AlignData>,
}

impl ArchDoc {
    fn max_text(&self) -> usize {
        self.title
            .iter()
            .map(String::len)
            .chain(
                self.groups
                    .iter()
                    .filter_map(|g| g.title.as_ref().map(String::len)),
            )
            .chain(
                self.nodes
                    .iter()
                    .filter(|n| !n.junction)
                    .map(|n| n.title.len()),
            )
            .chain(self.edges.iter().map(|e| e.label.len()))
            .max()
            .unwrap_or(1)
            .max(1)
    }
}

// ---- Parsing ----

struct ArchBuilder {
    title: Option<String>,
    groups: Vec<GroupData>,
    nodes: Vec<NodeData>,
    by_id: HashMap<String, Entry>,
    edges: Vec<EdgeData>,
    aligns: Vec<AlignData>,
}

impl ArchBuilder {
    fn new() -> Self {
        Self {
            title: None,
            groups: Vec::new(),
            nodes: Vec::new(),
            by_id: HashMap::new(),
            edges: Vec::new(),
            aligns: Vec::new(),
        }
    }

    fn count_item(&self, number: usize) -> Result<()> {
        if self.groups.len() + self.nodes.len() >= MAX_ITEMS {
            return Err(format!(
                "Line {number}: an architecture diagram has at most {MAX_ITEMS} items"
            ));
        }
        Ok(())
    }

    fn resolve_parent(
        &self,
        number: usize,
        id: &str,
        parent: Option<&str>,
    ) -> Result<Option<usize>> {
        let Some(p) = parent else {
            return Ok(None);
        };
        if p == id {
            return Err(format!(
                "Line {number}: `{id}` cannot be placed inside itself"
            ));
        }
        match self.by_id.get(p) {
            Some(Entry::Group(g)) => Ok(Some(*g)),
            Some(Entry::Node(_)) => Err(format!("Line {number}: `{p}` is not a group")),
            None => Err(format!("Line {number}: parent group `{p}` does not exist")),
        }
    }

    fn ensure_unused(&self, number: usize, id: &str) -> Result<()> {
        if self.by_id.contains_key(id) {
            return Err(format!("Line {number}: duplicate identifier `{id}`"));
        }
        Ok(())
    }
}

fn parse(source: &str) -> Result<ArchDoc> {
    let mut header_line: Option<usize> = None;
    let mut scanner = MermaidScanner::default();
    let mut builder = ArchBuilder::new();

    mermaid_lines(source, |number, raw| {
        let Some(line) = scanner.next_line(number, raw)? else {
            return Ok(());
        };
        if header_line.is_none() {
            let rest = line
                .strip_prefix("architecture-beta")
                .ok_or_else(|| format!("Line {number}: expected architecture-beta"))?;
            if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
                return Err(format!("Line {number}: expected architecture-beta"));
            }
            header_line = Some(number);
            let rest = rest.trim();
            if rest.is_empty() {
                return Ok(());
            }
            return parse_line(number, rest, &mut builder);
        }
        parse_line(number, line, &mut builder)
    })?;

    let first = header_line.ok_or("An architecture diagram is empty")?;
    if builder.groups.is_empty() && builder.nodes.is_empty() {
        return Err(format!(
            "Line {first}: an architecture diagram needs at least one group, service or junction"
        ));
    }
    Ok(ArchDoc {
        title: builder.title,
        groups: builder.groups,
        nodes: builder.nodes,
        edges: builder.edges,
        aligns: builder.aligns,
    })
}

struct Cursor<'a> {
    src: &'a str,
    at: usize,
    number: usize,
}

impl<'a> Cursor<'a> {
    fn rest(&self) -> &'a str {
        &self.src[self.at..]
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.rest().as_bytes().first() {
            if matches!(b, b' ' | b'\t') {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    fn take_keyword(&mut self, kw: &str) -> bool {
        if let Some(after) = self.rest().strip_prefix(kw)
            && (after.is_empty() || after.starts_with([' ', '\t']))
        {
            self.at += kw.len();
            true
        } else {
            false
        }
    }

    fn take_id(&mut self) -> Result<String> {
        let number = self.number;
        let start = self.at;
        while let Some(&b) = self.rest().as_bytes().first() {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                self.at += 1;
            } else {
                break;
            }
        }
        let id = &self.src[start..self.at];
        if id.is_empty() || id.starts_with('-') || id.ends_with('-') {
            return Err(format!("Line {number}: expected architecture identifier"));
        }
        if matches!(id, "align" | "row" | "column") {
            return Err(format!("Line {number}: `{id}` is a reserved keyword"));
        }
        Ok(id.to_owned())
    }

    fn take_optional_icon_or_string(&mut self, allow_string: bool) -> Result<()> {
        let number = self.number;
        if allow_string && self.rest().starts_with(['"', '\'']) {
            let _ = read_quoted_string(self)?;
            return Ok(());
        }
        if self.rest().starts_with('(') {
            self.at += 1;
            let start = self.at;
            let end = self
                .rest()
                .find(')')
                .ok_or_else(|| format!("Line {number}: unclosed icon `(...)`"))?;
            let inner = &self.src[start..start + end];
            if inner.is_empty()
                || !inner
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':'))
            {
                return Err(format!("Line {number}: invalid icon `({inner})`"));
            }
            self.at = start + end + 1;
        }
        Ok(())
    }

    fn take_optional_title(&mut self) -> Result<Option<String>> {
        if !self.rest().starts_with('[') {
            return Ok(None);
        }
        Ok(Some(read_bracket_title(self)?))
    }

    fn take_optional_parent(&mut self) -> Result<Option<String>> {
        self.skip_ws();
        if self.take_keyword("in") {
            self.skip_ws();
            return Ok(Some(self.take_id()?));
        }
        Ok(None)
    }

    fn expect_eol(&mut self) -> Result<()> {
        self.skip_ws();
        if !self.rest().is_empty() {
            return Err(format!(
                "Line {}: unexpected `{}`",
                self.number,
                self.rest()
            ));
        }
        Ok(())
    }
}

fn read_quoted_string(cur: &mut Cursor<'_>) -> Result<String> {
    let number = cur.number;
    let bytes = cur.src.as_bytes();
    let quote = bytes[cur.at];
    cur.at += 1;
    let mut out = String::new();
    while cur.at < bytes.len() {
        let b = bytes[cur.at];
        if b == b'\\'
            && let Some(&next) = bytes.get(cur.at + 1)
            && (next == quote || next == b'\\')
        {
            out.push(char::from(next));
            cur.at += 2;
        } else if b == quote {
            cur.at += 1;
            return decode(number, &out);
        } else {
            out.push(char::from(b));
            cur.at += 1;
        }
    }
    Err(format!("Line {number}: unterminated quoted string"))
}

fn read_bracket_title(cur: &mut Cursor<'_>) -> Result<String> {
    let number = cur.number;
    cur.at += 1;
    let text = if cur.rest().starts_with(['"', '\'']) {
        let s = read_quoted_string(cur)?;
        if !cur.rest().starts_with(']') {
            return Err(format!("Line {number}: expected `]` after quoted title"));
        }
        cur.at += 1;
        s
    } else {
        let start = cur.at;
        let end = cur
            .rest()
            .find(']')
            .ok_or_else(|| format!("Line {number}: unclosed `[title]`"))?;
        let raw = cur.src[start..start + end].trim();
        cur.at = start + end + 1;
        decode(number, raw)?
    };
    Ok(text)
}

fn parse_line(number: usize, line: &str, builder: &mut ArchBuilder) -> Result<()> {
    let mut cur = Cursor {
        src: line,
        at: 0,
        number,
    };
    if cur.take_keyword("title") {
        cur.skip_ws();
        let text = decode(number, cur.rest().trim())?;
        if !text.is_empty() {
            builder.title = Some(text);
        }
        return Ok(());
    }
    if cur.take_keyword("group") {
        builder.count_item(number)?;
        cur.skip_ws();
        let id = cur.take_id()?;
        builder.ensure_unused(number, &id)?;
        cur.skip_ws();
        cur.take_optional_icon_or_string(false)?;
        cur.skip_ws();
        let title = cur.take_optional_title()?;
        let parent_id = cur.take_optional_parent()?;
        cur.expect_eol()?;
        let parent = builder.resolve_parent(number, &id, parent_id.as_deref())?;
        let idx = builder.groups.len();
        builder.by_id.insert(id, Entry::Group(idx));
        builder.groups.push(GroupData { title, parent });
        return Ok(());
    }
    if cur.take_keyword("service") {
        builder.count_item(number)?;
        cur.skip_ws();
        let id = cur.take_id()?;
        builder.ensure_unused(number, &id)?;
        cur.skip_ws();
        cur.take_optional_icon_or_string(true)?;
        cur.skip_ws();
        let title = cur.take_optional_title()?.unwrap_or_else(|| id.clone());
        let parent_id = cur.take_optional_parent()?;
        cur.expect_eol()?;
        let parent = builder.resolve_parent(number, &id, parent_id.as_deref())?;
        let idx = builder.nodes.len();
        builder.by_id.insert(id, Entry::Node(idx));
        builder.nodes.push(NodeData {
            title,
            junction: false,
            parent,
        });
        return Ok(());
    }
    if cur.take_keyword("junction") {
        builder.count_item(number)?;
        cur.skip_ws();
        let id = cur.take_id()?;
        builder.ensure_unused(number, &id)?;
        let parent_id = cur.take_optional_parent()?;
        cur.expect_eol()?;
        let parent = builder.resolve_parent(number, &id, parent_id.as_deref())?;
        let idx = builder.nodes.len();
        builder.by_id.insert(id, Entry::Node(idx));
        builder.nodes.push(NodeData {
            title: String::new(),
            junction: true,
            parent,
        });
        return Ok(());
    }
    if cur.take_keyword("align") {
        cur.skip_ws();
        let axis = if cur.take_keyword("row") {
            AlignAxis::Row
        } else if cur.take_keyword("column") {
            AlignAxis::Column
        } else {
            return Err(format!(
                "Line {number}: align direction must be row or column"
            ));
        };
        let mut members = Vec::new();
        let mut seen = HashSet::new();
        loop {
            cur.skip_ws();
            if cur.rest().is_empty() {
                break;
            }
            let id = cur.take_id()?;
            let Some(&Entry::Node(node_idx)) = builder.by_id.get(&id) else {
                return Err(format!(
                    "Line {number}: align target `{id}` must be a declared service or junction"
                ));
            };
            if !seen.insert(node_idx) {
                return Err(format!("Line {number}: align lists `{id}` more than once"));
            }
            members.push(node_idx);
        }
        if members.len() < 2 {
            return Err(format!(
                "Line {number}: align requires at least two members"
            ));
        }
        builder.aligns.push(AlignData { axis, members });
        return Ok(());
    }

    parse_edge(&mut cur, builder)
}

fn parse_side(number: usize, byte: Option<u8>) -> Result<Side> {
    match byte {
        Some(b'L') => Ok(Side::Left),
        Some(b'R') => Ok(Side::Right),
        Some(b'T') => Ok(Side::Top),
        Some(b'B') => Ok(Side::Bottom),
        _ => Err(format!(
            "Line {number}: expected direction port L, R, T or B"
        )),
    }
}

fn parse_edge(cur: &mut Cursor<'_>, builder: &mut ArchBuilder) -> Result<()> {
    let number = cur.number;
    let lhs_id = cur.take_id()?;
    let lhs_group = cur.rest().starts_with("{group}");
    if lhs_group {
        cur.at += "{group}".len();
    }
    if !cur.rest().starts_with(':') {
        return Err(format!("Line {number}: expected `:` before port direction"));
    }
    cur.at += 1;
    let from_side = parse_side(number, cur.rest().as_bytes().first().copied())?;
    cur.at += 1;

    cur.skip_ws();
    let tail = if cur.rest().starts_with(['<', '>']) {
        let ch = cur.rest().as_bytes()[0];
        cur.at += 1;
        Some(ch)
    } else {
        None
    };

    let label = if cur.rest().starts_with("--") {
        cur.at += 2;
        String::new()
    } else if cur.rest().starts_with("-[") {
        cur.at += 1;
        let text = read_bracket_title(cur)?;
        if !cur.rest().starts_with('-') {
            return Err(format!("Line {number}: expected `-` after edge label"));
        }
        cur.at += 1;
        text
    } else {
        return Err(format!("Line {number}: expected `--` or `-[label]-`"));
    };

    let head = if cur.rest().starts_with(['<', '>']) {
        let ch = cur.rest().as_bytes()[0];
        cur.at += 1;
        Some(ch)
    } else {
        None
    };

    cur.skip_ws();
    let to_side = parse_side(number, cur.rest().as_bytes().first().copied())?;
    cur.at += 1;
    if !cur.rest().starts_with(':') {
        return Err(format!("Line {number}: expected `:` after port direction"));
    }
    cur.at += 1;
    let rhs_id = cur.take_id()?;
    let rhs_group = cur.rest().starts_with("{group}");
    if rhs_group {
        cur.at += "{group}".len();
    }
    cur.expect_eol()?;

    let Some(&Entry::Node(from)) = builder.by_id.get(&lhs_id) else {
        return Err(format!(
            "Line {number}: `{lhs_id}` must be a declared service or junction"
        ));
    };
    let Some(&Entry::Node(to)) = builder.by_id.get(&rhs_id) else {
        return Err(format!(
            "Line {number}: `{rhs_id}` must be a declared service or junction"
        ));
    };
    if from == to {
        return Err(format!(
            "Line {number}: cannot connect `{lhs_id}` to itself"
        ));
    }
    let from_parent = builder.nodes[from].parent;
    let to_parent = builder.nodes[to].parent;
    if (lhs_group || rhs_group) && from_parent.is_some() && from_parent == to_parent {
        return Err(format!(
            "Line {number}: `{{group}}` requires endpoints in different groups"
        ));
    }
    if builder.edges.len() >= MAX_EDGES {
        return Err(format!(
            "Line {number}: an architecture diagram has at most {MAX_EDGES} edges"
        ));
    }

    builder.edges.push(EdgeData {
        from,
        from_side,
        tail: tail.map(|_| EndMark::Arrow),
        to,
        to_side,
        head: head.map(|_| EndMark::Arrow),
        label,
    });
    Ok(())
}

// ---- Hierarchical Grid Layout & Rendering ----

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

type ScopeConstraints = HashMap<Option<usize>, Vec<(Member, Member, i32, i32)>>;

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
    let gap_x = if has_edges {
        (max_edge_w + 2).max(3)
    } else {
        1
    };
    let gap_y = if has_edges { 3 } else { 1 };
    let pad_x = if has_edges { 3 } else { 2 };
    let pad_y = if has_edges { 3 } else { 2 };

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

    let root_layout = layout_scope(
        None,
        doc,
        &wrapped_groups,
        &wrapped_nodes,
        &constraints,
        gap_x,
        gap_y,
        pad_x,
        pad_y,
    );

    let mut boxes: Vec<Option<BoxItem>> = (0..doc.groups.len() + doc.nodes.len())
        .map(|_| None)
        .collect();
    place_scope(
        None,
        &root_layout,
        doc,
        &wrapped_nodes,
        0,
        0,
        gap_x,
        gap_y,
        pad_x,
        pad_y,
        &mut boxes,
    );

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

#[allow(clippy::too_many_arguments)]
fn layout_scope(
    scope: Option<usize>,
    doc: &ArchDoc,
    wrapped_groups: &[Vec<String>],
    wrapped_nodes: &[Vec<String>],
    constraints: &ScopeConstraints,
    gap_x: i32,
    gap_y: i32,
    pad_x: i32,
    pad_y: i32,
) -> ScopeLayout {
    let mut members = Vec::new();
    for (g_idx, g) in doc.groups.iter().enumerate() {
        if g.parent == scope {
            members.push(Member::Group(g_idx));
        }
    }
    for (n_idx, n) in doc.nodes.iter().enumerate() {
        if n.parent == scope {
            members.push(Member::Node(n_idx));
        }
    }

    let mut children = HashMap::new();
    let mut member_sizes = Vec::with_capacity(members.len());
    for &member in &members {
        match member {
            Member::Group(g_idx) => {
                let sub = layout_scope(
                    Some(g_idx),
                    doc,
                    wrapped_groups,
                    wrapped_nodes,
                    constraints,
                    gap_x,
                    gap_y,
                    pad_x,
                    pad_y,
                );
                member_sizes.push((sub.total_w, sub.total_h));
                children.insert(g_idx, sub);
            }
            Member::Node(n_idx) => {
                if doc.nodes[n_idx].junction {
                    member_sizes.push((3, 3));
                } else {
                    let lines = &wrapped_nodes[n_idx];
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
    if let Some(edges) = constraints.get(&scope) {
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

    let grid_w = col_widths.iter().sum::<i32>() + (num_cols as i32 - 1) * gap_x;
    let grid_h = row_heights.iter().sum::<i32>() + (num_rows as i32 - 1) * gap_y;

    let header = scope.map(|g| wrapped_groups[g].clone()).unwrap_or_default();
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
        pad_y
    } else {
        1 + header.len() as i32 + 1
    };
    let total_w = (grid_w + 2 * pad_x).max(header_w).max(5);
    let total_h = (grid_h + top_pad + pad_y).max(top_pad + 1);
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

#[allow(clippy::too_many_arguments)]
fn place_scope(
    scope: Option<usize>,
    layout: &ScopeLayout,
    doc: &ArchDoc,
    wrapped_nodes: &[Vec<String>],
    x: i32,
    y: i32,
    gap_x: i32,
    gap_y: i32,
    pad_x: i32,
    pad_y: i32,
    out: &mut [Option<BoxItem>],
) {
    if let Some(g) = scope {
        out[g] = Some(BoxItem {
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
        pad_y
    } else {
        1 + layout.header.len() as i32 + 1
    };
    let left_pad = if scope.is_none() { 0 } else { pad_x };

    let mut col_x = Vec::with_capacity(layout.col_widths.len());
    let mut cx = x + left_pad;
    for &cw in &layout.col_widths {
        col_x.push(cx);
        cx += cw + gap_x;
    }

    let mut row_y = Vec::with_capacity(layout.row_heights.len());
    let mut ry = y + top_pad;
    for &rh in &layout.row_heights {
        row_y.push(ry);
        ry += rh + gap_y;
    }

    let group_count = doc.groups.len();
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
                place_scope(
                    Some(g_idx),
                    sub,
                    doc,
                    wrapped_nodes,
                    gx,
                    gy,
                    gap_x,
                    gap_y,
                    pad_x,
                    pad_y,
                    out,
                );
            }
            Member::Node(n_idx) => {
                if doc.nodes[n_idx].junction {
                    out[group_count + n_idx] = Some(BoxItem {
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
                    let lines = wrapped_nodes[n_idx].clone();
                    let inner_w = lines.iter().map(String::len).max().unwrap_or(0).max(1) as i32;
                    let inner_h = lines.len().max(1) as i32;
                    let bw = inner_w + 4;
                    let bh = inner_h + 2;
                    let bx = cell_x + (cell_w - bw) / 2;
                    let by = cell_y + (cell_h - bh) / 2;
                    out[group_count + n_idx] = Some(BoxItem {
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
