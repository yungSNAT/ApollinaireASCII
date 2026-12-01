// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid `architecture-beta` diagrams laid out with nested groups and ports in printable ASCII;
//! see [`architecture`].

use super::grid::{EndMark, MermaidScanner, Side};
use super::{decode, mermaid_lines};
use crate::{Frame, MAX_INPUT_BYTES, Result};
use std::collections::{HashMap, HashSet};

mod layout;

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
    layout::render_fitted(&doc, max_width)
}

// ---- AST ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Group(usize),
    Node(usize),
}

pub(super) struct GroupData {
    pub(super) title: Option<String>,
    pub(super) parent: Option<usize>,
}

pub(super) struct NodeData {
    pub(super) title: String,
    pub(super) junction: bool,
    pub(super) parent: Option<usize>,
}

pub(super) struct EdgeData {
    pub(super) from: usize,
    pub(super) from_side: Side,
    pub(super) tail: Option<EndMark>,
    pub(super) to: usize,
    pub(super) to_side: Side,
    pub(super) head: Option<EndMark>,
    pub(super) label: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AlignAxis {
    Row,
    Column,
}

pub(super) struct AlignData {
    pub(super) axis: AlignAxis,
    pub(super) members: Vec<usize>,
}

pub(super) struct ArchDoc {
    pub(super) title: Option<String>,
    pub(super) groups: Vec<GroupData>,
    pub(super) nodes: Vec<NodeData>,
    pub(super) edges: Vec<EdgeData>,
    pub(super) aligns: Vec<AlignData>,
}

impl ArchDoc {
    pub(super) fn max_text(&self) -> usize {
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
