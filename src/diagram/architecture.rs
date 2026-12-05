// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid `architecture-beta` diagrams laid out with nested groups and ports in printable ASCII;
//! see [`architecture`].

use super::grid::{EndMark, Side};
use crate::{Frame, MAX_INPUT_BYTES, Result};
use std::collections::HashMap;

mod layout;
mod parse;

const MAX_ITEMS: usize = 1024;
const MAX_EDGES: usize = 4096;
pub(super) const MAX_ALIGN_PAIRS: usize = 4096;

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
    let doc = parse::parse(source)?;
    layout::render_fitted(&doc, max_width)
}

// ---- AST ----

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Entry {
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
    pub(super) from: Entry,
    pub(super) from_side: Side,
    pub(super) tail: Option<EndMark>,
    pub(super) to: Entry,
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

pub(super) struct ArchBuilder {
    pub(super) title: Option<String>,
    pub(super) groups: Vec<GroupData>,
    pub(super) nodes: Vec<NodeData>,
    pub(super) by_id: HashMap<String, Entry>,
    pub(super) edges: Vec<EdgeData>,
    pub(super) aligns: Vec<AlignData>,
    pub(super) align_pairs: usize,
}

impl ArchBuilder {
    pub(super) fn new() -> Self {
        Self {
            title: None,
            groups: Vec::new(),
            nodes: Vec::new(),
            by_id: HashMap::new(),
            edges: Vec::new(),
            aligns: Vec::new(),
            align_pairs: 0,
        }
    }

    pub(super) fn count_item(&self, number: usize) -> Result<()> {
        if self.groups.len() + self.nodes.len() >= MAX_ITEMS {
            return Err(format!(
                "Line {number}: an architecture diagram has at most {MAX_ITEMS} items"
            ));
        }
        Ok(())
    }

    pub(super) fn resolve_parent(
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

    pub(super) fn ensure_unused(&self, number: usize, id: &str) -> Result<()> {
        if self.by_id.contains_key(id) {
            return Err(format!("Line {number}: duplicate identifier `{id}`"));
        }
        Ok(())
    }

    pub(super) fn encloses(&self, outer: Entry, inner: Entry) -> bool {
        let Entry::Group(target) = outer else {
            return false;
        };
        let mut cur = match inner {
            Entry::Node(n) => self.nodes[n].parent,
            Entry::Group(g) => self.groups[g].parent,
        };
        while let Some(g) = cur {
            if g == target {
                return true;
            }
            cur = self.groups[g].parent;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    /// The parse of an architecture diagram as neutral lines: the title, each group, service and
    /// junction with its parent, each edge with its ends (`group:<id>` for an end that is a
    /// group), sides, arrows and label, then each alignment.
    fn structure(source: &str) -> String {
        let Ok((doc, by_id)) = parse::parse_with_ids(source) else {
            return "ERROR\n".into();
        };
        let mut groups = vec![String::new(); doc.groups.len()];
        let mut nodes = vec![String::new(); doc.nodes.len()];
        for (id, entry) in &by_id {
            match *entry {
                Entry::Group(idx) => groups[idx].clone_from(id),
                Entry::Node(idx) => nodes[idx].clone_from(id),
            }
        }
        let parent = |p: Option<usize>| p.map_or("-", |g| groups[g].as_str());
        let mut out = String::new();
        if let Some(title) = &doc.title {
            writeln!(out, "title: {title}").unwrap();
        }
        for (group, id) in doc.groups.iter().zip(&groups) {
            let title = group.title.as_deref().unwrap_or_default();
            writeln!(out, "group {id} \"{title}\" in={}", parent(group.parent)).unwrap();
        }
        for (node, id) in doc.nodes.iter().zip(&nodes).filter(|(n, _)| !n.junction) {
            let title = &node.title;
            writeln!(out, "service {id} \"{title}\" in={}", parent(node.parent)).unwrap();
        }
        for (node, id) in doc.nodes.iter().zip(&nodes).filter(|(n, _)| n.junction) {
            writeln!(out, "junction {id} in={}", parent(node.parent)).unwrap();
        }
        let end = |entry: Entry| match entry {
            Entry::Group(idx) => format!("group:{}", groups[idx]),
            Entry::Node(idx) => nodes[idx].clone(),
        };
        let side = |side: Side| match side {
            Side::Left => 'L',
            Side::Right => 'R',
            Side::Top => 'T',
            Side::Bottom => 'B',
        };
        for edge in &doc.edges {
            writeln!(
                out,
                "edge {}:{} {}-\"{}\"-{} {}:{}",
                end(edge.from),
                side(edge.from_side),
                if edge.tail.is_some() { "<" } else { "" },
                edge.label,
                if edge.head.is_some() { ">" } else { "" },
                side(edge.to_side),
                end(edge.to)
            )
            .unwrap();
        }
        for align in &doc.aligns {
            let axis = match align.axis {
                AlignAxis::Row => "row",
                AlignAxis::Column => "column",
            };
            let members: Vec<&str> = align.members.iter().map(|&m| nodes[m].as_str()).collect();
            writeln!(out, "align {axis} {}", members.join(" ")).unwrap();
        }
        out
    }

    /// Each diagram in `tests/fixtures/architecture-langium.txt` parses to the structure Mermaid's
    /// own grammar gives it; the file says how those were made and which diagrams are left out.
    #[test]
    fn parse_matches_mermaids_grammar() {
        let fixture = include_str!("../../tests/fixtures/architecture-langium.txt");
        let mut checked = 0;
        for block in fixture.split("@@@@ source\n").skip(1) {
            let (source, expected) = block.split_once("@@@@ expected\n").unwrap();
            let source = source.replace("\\r\n", "\r\n");
            assert_eq!(structure(&source), expected, "{source}");
            checked += 1;
        }
        assert_eq!(checked, 102);
    }
}
