// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid block diagrams laid out on nested column grids in printable ASCII; see [`block`].

use super::grid::{EndMark, MermaidScanner, Stroke};
use super::{mermaid_lines, split_statements};
use crate::{Frame, MAX_INPUT_BYTES, Result};
use std::collections::HashMap;

mod layout;
mod parse;

use parse::{parse_node, try_parse_link};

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
    block_fitted(source, None)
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
    synth_counter: usize,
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
            synth_counter: 0,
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

    fn register_node(&mut self, number: usize, id: String, node: NodeData) -> Result<usize> {
        if let Some(&idx) = self.by_id.get(&id) {
            if node.explicit_label {
                self.nodes[idx].label = node.label;
                self.nodes[idx].explicit_label = true;
            }
            if !node.dirs.is_empty() {
                self.nodes[idx].dirs = node.dirs;
            }
            return Ok(idx);
        }
        self.count_item(number)?;
        let idx = self.nodes.len();
        let container = node.container;
        self.by_id.insert(id, idx);
        self.nodes.push(node);
        if !container {
            self.current_items().push(Item::Node(idx));
        }
        Ok(idx)
    }
}

fn parse(source: &str) -> Result<BlockDoc> {
    let mut header_line: Option<usize> = None;
    let mut scanner = MermaidScanner::default();
    let mut builder = Builder::new();

    mermaid_lines(source, |number, raw| {
        let Some(line) = scanner.next_line(number, raw)? else {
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

        parse_line_statements(number, line, &mut builder)
    })?;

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
    Ok(BlockDoc {
        nodes: builder.nodes,
        edges: builder.edges,
        root,
    })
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

pub(super) struct Cursor<'a> {
    pub(super) src: &'a str,
    pub(super) at: usize,
    pub(super) number: usize,
}

impl<'a> Cursor<'a> {
    pub(super) fn rest(&self) -> &'a str {
        &self.src[self.at..]
    }

    pub(super) fn skip_ws(&mut self) {
        while let Some(&b) = self.rest().as_bytes().first() {
            if matches!(b, b' ' | b'\t') {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    fn eof(&self) -> bool {
        self.at >= self.src.len()
    }

    fn take_word(&mut self) -> &'a str {
        let start = self.at;
        while let Some(&b) = self.rest().as_bytes().first() {
            if matches!(b, b' ' | b'\t') {
                break;
            }
            self.at += 1;
        }
        &self.src[start..self.at]
    }

    fn take_keyword(&self, kw: &str) -> bool {
        self.rest()
            .strip_prefix(kw)
            .is_some_and(|after| after.is_empty() || after.starts_with([' ', '\t']))
    }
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
            cur.at += "columns".len();
            cur.skip_ws();
            let arg = cur.take_word();
            let cols = if arg == "auto" {
                Columns::Auto
            } else {
                let n = arg
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| n >= 1)
                    .ok_or_else(|| {
                        format!("Line {number}: columns takes auto or a positive integer")
                    })?;
                Columns::Fixed(n)
            };
            builder.stack.last_mut().expect("open scope").1.columns = Some(cols);
            continue;
        }
        if cur.take_keyword("space") {
            cur.at += "space".len();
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
                .filter(|&n| n >= 1)
                .ok_or_else(|| format!("Line {number}: space count must be a positive integer"))?;
            for _ in 0..count {
                builder.count_item(number)?;
                builder.current_items().push(Item::Space);
            }
            continue;
        }
        if cur.take_keyword("end") {
            cur.at += "end".len();
            if builder.stack.len() <= 1 {
                return Err(format!("Line {number}: unexpected end"));
            }
            let (_, scope) = builder.stack.pop().expect("checked non-empty");
            builder.current_items().push(Item::Composite(scope));
            continue;
        }
        if cur.take_keyword("block") {
            cur.at += "block".len();
            if builder.stack.len() >= MAX_NESTING {
                return Err(format!(
                    "Line {number}: block nesting exceeds {MAX_NESTING} levels"
                ));
            }
            builder.synth_counter += 1;
            let synth_id = format!("__block_{}", builder.synth_counter);
            let idx = builder.register_node(
                number,
                synth_id,
                NodeData {
                    label: String::new(),
                    explicit_label: false,
                    container: true,
                    span: 1,
                    dirs: Vec::new(),
                },
            )?;
            builder.stack.push((
                number,
                Scope {
                    box_node: Some(idx),
                    columns: None,
                    items: Vec::new(),
                },
            ));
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
            let idx = builder.register_node(
                number,
                parsed.id,
                NodeData {
                    label: parsed.label.unwrap_or_default(),
                    explicit_label: parsed.explicit_label,
                    container: true,
                    span: parsed.span,
                    dirs: parsed.dirs,
                },
            )?;
            builder.stack.push((
                number,
                Scope {
                    box_node: Some(idx),
                    columns: None,
                    items: Vec::new(),
                },
            ));
            continue;
        }

        let first = parse_node(&mut cur, true)?;
        let first_id = first.id.clone();
        let mut prev_idx = builder.register_node(
            number,
            first.id,
            NodeData {
                label: first.label.unwrap_or(first_id),
                explicit_label: first.explicit_label,
                container: false,
                span: first.span,
                dirs: first.dirs,
            },
        )?;
        loop {
            let saved = cur.at;
            cur.skip_ws();
            if let Some(link) = try_parse_link(&mut cur)? {
                cur.skip_ws();
                let next = parse_node(&mut cur, false)?;
                let next_id = next.id.clone();
                let next_idx = builder.register_node(
                    number,
                    next.id,
                    NodeData {
                        label: next.label.unwrap_or(next_id),
                        explicit_label: next.explicit_label,
                        container: false,
                        span: next.span,
                        dirs: next.dirs,
                    },
                )?;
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
            } else {
                cur.at = saved;
                break;
            }
        }
    }
}
