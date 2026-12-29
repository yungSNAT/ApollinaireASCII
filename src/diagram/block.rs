// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid block diagrams laid out on nested column grids in printable ASCII; see [`block`].

use super::grid::{Cursor, EndMark, MermaidScanner, Stroke};
use super::{mermaid_lines, split_statements};
use crate::{Frame, MAX_INPUT_BYTES, MAX_WIDTH, Result};
use std::collections::HashMap;

mod layout;
mod parse;

use parse::{ParsedNode, parse_node, try_parse_link};

const MAX_ITEMS: usize = 1024;
const MAX_EDGES: usize = 4096;
const MAX_NESTING: usize = 64;

/// Lay out a Mermaid `block` or `block-beta` diagram as nested boxes and links in printable ASCII.
///
/// The source starts with `block` or `block-beta` and may sit inside one Markdown code block fenced
/// with ```` ``` ```` or `~~~` and YAML front matter.
///
/// ```
/// use apollinaire_ascii::diagram::block;
/// let diagram = block("block-beta\n  columns 2\n  a[\"Alpha\"] b[\"Beta\"]")?;
/// assert!(diagram.text().contains("Alpha"));
/// assert!(diagram.text().contains("Beta"));
/// # Ok::<(), String>(())
/// ```
pub fn block(source: &str) -> Result<Frame> {
    super::with_front_title(source, block_fitted)
}

pub(super) fn block_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The block diagram exceeds the 16 MiB input limit".into());
    }
    let doc = parse(source)?;
    layout::render_fitted(&doc, max_width)
}

// ---- AST ----

#[derive(Clone, Copy)]
pub(super) enum Columns {
    Auto,
    Fixed(usize),
}

pub(super) enum Item {
    Node(usize),
    Space,
    Composite(Scope),
}

pub(super) struct Scope {
    pub(super) box_node: Option<usize>,
    pub(super) columns: Option<Columns>,
    pub(super) items: Vec<Item>,
}

pub(super) struct NodeData {
    pub(super) label: String,
    pub(super) explicit_label: bool,
    pub(super) container: bool,
    pub(super) span: usize,
    pub(super) dirs: Vec<&'static str>,
}

pub(super) struct EdgeData {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) tail: Option<EndMark>,
    pub(super) head: Option<EndMark>,
    pub(super) stroke: Stroke,
    pub(super) label: String,
    pub(super) invisible: bool,
}

pub(super) struct BlockDoc {
    pub(super) nodes: Vec<NodeData>,
    pub(super) edges: Vec<EdgeData>,
    pub(super) root: Scope,
}

impl BlockDoc {
    pub(super) fn max_text(&self) -> usize {
        self.nodes
            .iter()
            .filter(|n| !n.container || n.explicit_label)
            .map(|n| display_label(n).len())
            .chain(self.edges.iter().map(|e| e.label.len()))
            .max()
            .unwrap_or(1)
            .max(1)
    }
}

pub(super) fn display_label(node: &NodeData) -> String {
    if node.dirs.is_empty() {
        return node.label.clone();
    }
    let mut arrows = Vec::with_capacity(node.dirs.len());
    for &dir in &node.dirs {
        arrows.push(match dir {
            "left" => "<",
            "right" => ">",
            "up" => "^",
            "down" => "v",
            "x" => "<->",
            _ => "^v",
        });
    }
    let hint = arrows.join(" ");
    if node.label.trim().is_empty() {
        hint
    } else if node.dirs == ["left"] {
        format!("{hint} {}", node.label)
    } else {
        format!("{} {hint}", node.label)
    }
}

// ---- Parsing ----

struct Builder {
    nodes: Vec<NodeData>,
    by_id: HashMap<String, usize>,
    edges: Vec<EdgeData>,
    stack: Vec<(usize, Scope)>,
    item_count: usize,
}

impl Builder {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            by_id: HashMap::new(),
            edges: Vec::new(),
            stack: vec![(
                0,
                Scope {
                    box_node: None,
                    columns: None,
                    items: Vec::new(),
                },
            )],
            item_count: 0,
        }
    }

    fn count_item(&mut self, number: usize) -> Result<()> {
        if self.item_count >= MAX_ITEMS {
            return Err(format!(
                "Line {number}: a block diagram has at most {MAX_ITEMS} blocks"
            ));
        }
        self.item_count += 1;
        Ok(())
    }

    fn current_items(&mut self) -> &mut Vec<Item> {
        &mut self.stack.last_mut().expect("root scope").1.items
    }

    fn add_anonymous_container(&mut self, number: usize) -> Result<usize> {
        self.count_item(number)?;
        let idx = self.nodes.len();
        self.nodes.push(NodeData {
            label: String::new(),
            explicit_label: false,
            container: true,
            span: 1,
            dirs: Vec::new(),
        });
        Ok(idx)
    }

    fn add_named_container(&mut self, number: usize, parsed: ParsedNode) -> Result<usize> {
        if self.by_id.contains_key(&parsed.id) {
            return Err(format!(
                "Line {number}: duplicate block identifier `{}`",
                parsed.id
            ));
        }
        self.count_item(number)?;
        let idx = self.nodes.len();
        self.by_id.insert(parsed.id, idx);
        self.nodes.push(NodeData {
            label: parsed.label.unwrap_or_default(),
            explicit_label: parsed.explicit_label,
            container: true,
            span: parsed.span,
            dirs: parsed.dirs,
        });
        Ok(idx)
    }

    fn register_leaf(&mut self, number: usize, parsed: ParsedNode, in_edge: bool) -> Result<usize> {
        if let Some(&idx) = self.by_id.get(&parsed.id) {
            if self.nodes[idx].container {
                if !in_edge || parsed.explicit_label || !parsed.dirs.is_empty() || parsed.span != 1
                {
                    return Err(format!(
                        "Line {number}: `{}` is already a composite block",
                        parsed.id
                    ));
                }
                return Ok(idx);
            }
            if parsed.explicit_label
                && let Some(label) = parsed.label
            {
                self.nodes[idx].label = label;
                self.nodes[idx].explicit_label = true;
            }
            // A block arrow keeps the directions it was first given, as in Mermaid.
            if self.nodes[idx].dirs.is_empty() {
                self.nodes[idx].dirs = parsed.dirs;
            }
            return Ok(idx);
        }
        self.count_item(number)?;
        let idx = self.nodes.len();
        let id = parsed.id;
        let named = super::characters::name(number, &id);
        self.by_id.insert(id, idx);
        self.nodes.push(NodeData {
            label: parsed.label.map_or(named, Ok)?,
            explicit_label: parsed.explicit_label,
            container: false,
            span: parsed.span,
            dirs: parsed.dirs,
        });
        self.current_items().push(Item::Node(idx));
        Ok(idx)
    }

    fn push_box_scope(&mut self, number: usize, idx: usize) {
        self.stack.push((
            number,
            Scope {
                box_node: Some(idx),
                columns: None,
                items: Vec::new(),
            },
        ));
    }
}

fn parse(source: &str) -> Result<BlockDoc> {
    parse_with_ids(source).map(|(doc, _)| doc)
}

/// The parse, with the index of each named block by its identifier.
fn parse_with_ids(source: &str) -> Result<(BlockDoc, HashMap<String, usize>)> {
    let mut header_line: Option<usize> = None;
    let mut scanner = MermaidScanner::default();
    let mut builder = Builder::new();
    // The line that opens a quoted label which runs on, and the statement so far.
    let mut open: Option<(usize, String)> = None;

    mermaid_lines(source, |number, raw| {
        let Some(line) = scanner.next_line(number, raw, header_line.is_some())? else {
            return Ok(());
        };

        if header_line.is_none() {
            let rest = if let Some(r) = line.strip_prefix("block-beta") {
                r
            } else {
                line.strip_prefix("block")
                    .ok_or_else(|| format!("Line {number}: expected block or block-beta"))?
            };
            if !rest.is_empty() && !rest.starts_with([' ', '\t', ';']) {
                return Err(format!("Line {number}: expected block or block-beta"));
            }
            header_line = Some(number);
            let rest = rest.trim();
            if rest.is_empty() {
                return Ok(());
            }
            return parse_line_statements(number, rest, &mut builder);
        }

        let quote = line.matches('"').count() % 2 == 1;
        if let Some((_, text)) = &mut open {
            text.push_str("<br>");
            text.push_str(line.trim());
        } else if quote {
            open = Some((number, line.to_owned()));
            return Ok(());
        } else {
            return parse_line_statements(number, line, &mut builder);
        }
        match open.take_if(|_| quote) {
            Some((first, text)) => parse_line_statements(first, &text, &mut builder),
            None => Ok(()),
        }
    })?;
    scanner.finish()?;
    if let Some((number, text)) = open {
        parse_line_statements(number, &text, &mut builder)?;
    }

    let first_line = header_line.ok_or("A block diagram is empty")?;
    if builder.stack.len() > 1 {
        let opened = builder.stack.last().expect("open scope").0;
        return Err(format!("Line {opened}: block is not closed"));
    }
    let has_box = builder
        .nodes
        .iter()
        .any(|n| !n.container || n.explicit_label);
    if !has_box {
        return Err(format!(
            "Line {first_line}: a block diagram needs at least one block"
        ));
    }
    let root = builder.stack.pop().expect("root scope").1;
    let doc = BlockDoc {
        nodes: builder.nodes,
        edges: builder.edges,
        root,
    };
    Ok((doc, builder.by_id))
}

fn is_style_statement(stmt: &str) -> bool {
    ["classDef", "class", "style", "linkStyle", "interpolate"]
        .into_iter()
        .any(|kw| {
            stmt.strip_prefix(kw)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
        })
}

fn parse_line_statements(number: usize, line: &str, builder: &mut Builder) -> Result<()> {
    let trimmed = line.trim();
    if is_style_statement(trimmed) {
        return Ok(());
    }
    for part in split_statements(trimmed) {
        let stmt = part.trim();
        if stmt.is_empty() || is_style_statement(stmt) {
            continue;
        }
        parse_statement(number, stmt, builder)?;
    }
    Ok(())
}

fn parse_statement(number: usize, stmt: &str, builder: &mut Builder) -> Result<()> {
    let mut cur = Cursor {
        src: stmt,
        at: 0,
        number,
    };
    loop {
        cur.skip_ws();
        if cur.eof() {
            return Ok(());
        }
        if cur.take_keyword("columns") {
            cur.skip_ws();
            let arg = cur.take_word();
            let cols = if arg == "auto" {
                Columns::Auto
            } else {
                let n = arg
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| (1..=MAX_WIDTH).contains(&n))
                    .ok_or_else(|| {
                        format!(
                            "Line {number}: columns takes auto or an integer between 1 and {MAX_WIDTH}"
                        )
                    })?;
                Columns::Fixed(n)
            };
            builder.stack.last_mut().expect("open scope").1.columns = Some(cols);
            continue;
        }
        if cur.take_keyword("space") {
            builder.count_item(number)?;
            builder.current_items().push(Item::Space);
            continue;
        }
        if cur.rest().starts_with("space:") {
            cur.at += "space:".len();
            let arg = cur.take_word();
            let count = arg
                .parse::<usize>()
                .ok()
                .filter(|&n| (1..=MAX_ITEMS).contains(&n))
                .ok_or_else(|| format!("Line {number}: space count must be a positive integer"))?;
            for _ in 0..count {
                builder.count_item(number)?;
                builder.current_items().push(Item::Space);
            }
            continue;
        }
        if cur.take_keyword("end") {
            if builder.stack.len() <= 1 {
                return Err(format!("Line {number}: unexpected end"));
            }
            let (_, scope) = builder.stack.pop().expect("checked non-empty");
            builder.current_items().push(Item::Composite(scope));
            continue;
        }
        if cur.take_keyword("block") {
            if builder.stack.len() >= MAX_NESTING {
                return Err(format!(
                    "Line {number}: block nesting exceeds {MAX_NESTING} levels"
                ));
            }
            let idx = builder.add_anonymous_container(number)?;
            builder.push_box_scope(number, idx);
            continue;
        }
        if cur.rest().starts_with("block:") {
            cur.at += "block:".len();
            cur.skip_ws();
            if builder.stack.len() >= MAX_NESTING {
                return Err(format!(
                    "Line {number}: block nesting exceeds {MAX_NESTING} levels"
                ));
            }
            let parsed = parse_node(&mut cur, true)?;
            let idx = builder.add_named_container(number, parsed)?;
            builder.push_box_scope(number, idx);
            continue;
        }

        let first = parse_node(&mut cur, true)?;
        let saved = cur.at;
        cur.skip_ws();
        let first_link = try_parse_link(&mut cur)?;
        let mut prev_idx = builder.register_leaf(number, first, first_link.is_some())?;
        let Some(mut link) = first_link else {
            cur.at = saved;
            continue;
        };
        loop {
            cur.skip_ws();
            let next = parse_node(&mut cur, false)?;
            let next_id = next.id.clone();
            let next_idx = builder.register_leaf(number, next, true)?;
            if prev_idx == next_idx {
                return Err(format!(
                    "Line {number}: cannot connect `{next_id}` to itself"
                ));
            }
            if builder.edges.len() >= MAX_EDGES {
                return Err(format!(
                    "Line {number}: a block diagram has at most {MAX_EDGES} links"
                ));
            }
            builder.edges.push(EdgeData {
                from: prev_idx,
                to: next_idx,
                tail: link.tail,
                head: link.head,
                stroke: link.stroke,
                label: link.label,
                invisible: link.invisible,
            });
            prev_idx = next_idx;
            let chain_saved = cur.at;
            cur.skip_ws();
            let Some(next_link) = try_parse_link(&mut cur)? else {
                cur.at = chain_saved;
                break;
            };
            link = next_link;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    /// The parse of a block diagram as neutral lines: the top-level `columns`, each block, space
    /// and composite in order (a composite's contents indented below it), then each edge with its
    /// ends, label, end marks and stroke. A composite with no name shows `-`.
    fn structure(source: &str) -> String {
        let Ok((doc, by_id)) = parse_with_ids(source) else {
            return "ERROR\n".into();
        };
        let mut ids = vec!["-".to_owned(); doc.nodes.len()];
        for (id, &idx) in &by_id {
            ids[idx].clone_from(id);
        }
        let mut out = String::new();
        if let Some(Columns::Fixed(n)) = doc.root.columns {
            writeln!(out, "columns={n}").unwrap();
        }
        items(&doc, &doc.root.items, 0, &ids, &mut out);
        let mark = |mark: Option<EndMark>| match mark {
            None => "none",
            Some(EndMark::Arrow) => "arrow",
            Some(EndMark::Circle) => "circle",
            Some(EndMark::Cross) => "cross",
        };
        for edge in &doc.edges {
            let stroke = match edge.stroke {
                Stroke::Solid => "solid",
                Stroke::Dotted => "dotted",
                Stroke::Thick => "thick",
            };
            writeln!(
                out,
                "edge {} -> {} \"{}\" {} {} {stroke}",
                ids[edge.from],
                ids[edge.to],
                edge.label,
                mark(edge.tail),
                mark(edge.head)
            )
            .unwrap();
        }
        out
    }

    fn items(doc: &BlockDoc, items_: &[Item], depth: usize, ids: &[String], out: &mut String) {
        let pad = "  ".repeat(depth);
        for item in items_ {
            let (kind, idx, scope) = match item {
                Item::Space => {
                    writeln!(out, "{pad}space").unwrap();
                    continue;
                }
                Item::Node(idx) => ("block", *idx, None),
                Item::Composite(scope) => ("composite", scope.box_node.unwrap(), Some(scope)),
            };
            let node = &doc.nodes[idx];
            write!(out, "{pad}{kind} {} \"{}\"", ids[idx], node.label).unwrap();
            if node.span != 1 {
                write!(out, " span={}", node.span).unwrap();
            }
            if !node.dirs.is_empty() {
                write!(out, " dirs={}", node.dirs.join(",")).unwrap();
            }
            if let Some(Some(Columns::Fixed(n))) = scope.map(|s| s.columns) {
                write!(out, " columns={n}").unwrap();
            }
            out.push('\n');
            if let Some(scope) = scope {
                items(doc, &scope.items, depth + 1, ids, out);
            }
        }
    }

    /// Each block diagram in `tests/fixtures/block-jison.txt` parses to the structure Mermaid's
    /// own grammar gives it; the file says how those were made and which diagrams are left out.
    #[test]
    fn parse_matches_mermaids_grammar() {
        crate::diagram::assert_grammar_fixture(
            include_str!("../../tests/fixtures/block-jison.txt"),
            176,
            structure,
        );
    }
}
