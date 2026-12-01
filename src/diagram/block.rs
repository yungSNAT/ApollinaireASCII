// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid block diagrams laid out on nested column grids in printable ASCII; see [`block`].

use super::grid::{
    BoxItem, EndMark, GridEdge, GridScene, MermaidScanner, Rect, Stroke, fit_width, wrapped_lines,
};
use super::{decode, mermaid_lines, split_statements};
use crate::{Frame, MAX_INPUT_BYTES, Result};
use std::collections::HashMap;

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
    fit_width("block diagram", max_width, doc.max_text(), |wrap| {
        render_doc(&doc, wrap)
    })
}

// ---- AST ----

#[derive(Clone, Copy)]
enum Columns {
    Auto,
    Fixed(usize),
}

enum Item {
    Node(usize),
    Space,
    Composite(Scope),
}

struct Scope {
    box_node: Option<usize>,
    columns: Option<Columns>,
    items: Vec<Item>,
}

struct NodeData {
    label: String,
    explicit_label: bool,
    container: bool,
    span: usize,
    dirs: Vec<&'static str>,
}

struct EdgeData {
    from: usize,
    to: usize,
    tail: Option<EndMark>,
    head: Option<EndMark>,
    stroke: Stroke,
    label: String,
    invisible: bool,
}

struct BlockDoc {
    nodes: Vec<NodeData>,
    edges: Vec<EdgeData>,
    root: Scope,
}

impl BlockDoc {
    fn max_text(&self) -> usize {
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

fn display_label(node: &NodeData) -> String {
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

struct ParsedNode {
    id: String,
    label: Option<String>,
    explicit_label: bool,
    span: usize,
    dirs: Vec<&'static str>,
}

const DSTART: &[&str] = &[
    "-)", "(-", "(((", "((", ")))", "))", ")", "{{", "{", ">", "([", "(", "[[", "[|", "[(", "[\\",
    "[/", "[",
];

const DEND: &[&str] = &[
    ")))", "(((", "))", "}}", "}", "(-", "-)", "((", "]]", "(", "])", "\\]", "/]", "|]", ")]", ")",
    "]>", "]",
];

fn is_id_byte(b: u8) -> bool {
    !matches!(
        b,
        b'(' | b'['
            | b'\n'
            | b'-'
            | b')'
            | b'{'
            | b'}'
            | b' '
            | b'\t'
            | b'<'
            | b'>'
            | b':'
            | b'='
            | b'"'
    )
}

fn parse_node(cur: &mut Cursor<'_>, allow_span: bool) -> Result<ParsedNode> {
    let number = cur.number;
    let start = cur.at;
    while let Some(&b) = cur.rest().as_bytes().first() {
        if cur.rest().starts_with("~~~") || !is_id_byte(b) {
            break;
        }
        cur.at += 1;
    }
    let id = cur.src[start..cur.at].to_owned();
    if id.is_empty() {
        return Err(format!("Line {number}: unexpected syntax `{}`", cur.rest()));
    }

    let mut label = None;
    let mut explicit_label = false;
    let mut dirs = Vec::new();

    if cur.rest().starts_with("<[") {
        cur.at += 2;
        let text = read_quoted_label(cur)?;
        if !cur.rest().starts_with("]>") {
            return Err(format!("Line {number}: expected ]> closing block arrow"));
        }
        cur.at += 2;
        cur.skip_ws();
        if !cur.rest().starts_with('(') {
            return Err(format!(
                "Line {number}: expected direction list (...) on block arrow"
            ));
        }
        cur.at += 1;
        dirs = parse_dirs(cur)?;
        label = Some(text);
        explicit_label = true;
    } else if let Some(opener) = DSTART.iter().find(|&&d| cur.rest().starts_with(d)) {
        cur.at += opener.len();
        let text = read_quoted_label(cur)?;
        let closer = DEND
            .iter()
            .find(|&&d| cur.rest().starts_with(d))
            .ok_or_else(|| format!("Line {number}: unclosed block shape on `{id}`"))?;
        cur.at += closer.len();
        label = Some(text);
        explicit_label = true;
    }

    let mut span = 1;
    if allow_span && let Some(after) = cur.rest().strip_prefix(':') {
        let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
        let n = digits
            .parse::<usize>()
            .ok()
            .filter(|&n| n >= 1)
            .ok_or_else(|| format!("Line {number}: block span must be a positive integer"))?;
        cur.at += 1 + digits.len();
        span = n;
    }

    Ok(ParsedNode {
        id,
        label,
        explicit_label,
        span,
        dirs,
    })
}

fn read_quoted_label(cur: &mut Cursor<'_>) -> Result<String> {
    let number = cur.number;
    if cur.rest().starts_with("\"`") {
        return Err(format!("Line {number}: Markdown strings are not supported"));
    }
    if !cur.rest().starts_with('"') {
        return Err(format!("Line {number}: block labels must be double-quoted"));
    }
    cur.at += 1;
    let start = cur.at;
    let end = cur
        .rest()
        .find('"')
        .ok_or_else(|| format!("Line {number}: unterminated quoted block label"))?;
    let raw = &cur.src[start..start + end];
    cur.at = start + end + 1;
    decode(number, raw)
}

fn parse_dirs(cur: &mut Cursor<'_>) -> Result<Vec<&'static str>> {
    let number = cur.number;
    let mut dirs = Vec::new();
    loop {
        cur.skip_ws();
        if cur.rest().starts_with(')') {
            cur.at += 1;
            break;
        }
        if !dirs.is_empty() {
            if !cur.rest().starts_with(',') {
                return Err(format!(
                    "Line {number}: expected `,` or `)` in block arrow directions"
                ));
            }
            cur.at += 1;
            cur.skip_ws();
        }
        let found = ["right", "left", "down", "up", "x", "y"]
            .into_iter()
            .find(|&dir| {
                cur.rest().strip_prefix(dir).is_some_and(|after| {
                    after.is_empty() || after.starts_with([' ', '\t', ',', ')'])
                })
            })
            .ok_or_else(|| format!("Line {number}: unknown block arrow direction"))?;
        cur.at += found.len();
        dirs.push(found);
    }
    if dirs.is_empty() {
        return Err(format!(
            "Line {number}: block arrow needs at least one direction"
        ));
    }
    Ok(dirs)
}

struct ParsedLink {
    tail: Option<EndMark>,
    head: Option<EndMark>,
    stroke: Stroke,
    label: String,
    invisible: bool,
}

struct ScannedLink {
    len: usize,
    tail: Option<EndMark>,
    head: Option<EndMark>,
    stroke: Stroke,
    label_open: bool,
    valid_closed: bool,
}

fn try_parse_link(cur: &mut Cursor<'_>) -> Result<Option<ParsedLink>> {
    let number = cur.number;
    let rest = cur.rest();
    if let Some(tildes) = take_run(rest, b'~')
        && tildes >= 3
    {
        cur.at += tildes;
        return Ok(Some(ParsedLink {
            tail: None,
            head: None,
            stroke: Stroke::Solid,
            label: String::new(),
            invisible: true,
        }));
    }

    let Some(tok) = scan_link_token(rest) else {
        return Ok(None);
    };
    if tok.label_open {
        let saved = cur.at;
        cur.at += tok.len;
        cur.skip_ws();
        if cur.rest().starts_with('"') {
            let label = read_quoted_label(cur)?;
            cur.skip_ws();
            let Some(end_tok) = scan_link_token(cur.rest()).filter(|t| t.valid_closed) else {
                return Err(format!("Line {number}: expected closing link after label"));
            };
            cur.at += end_tok.len;
            return Ok(Some(ParsedLink {
                tail: tok.tail,
                head: end_tok.head,
                stroke: if tok.stroke == Stroke::Solid {
                    end_tok.stroke
                } else {
                    tok.stroke
                },
                label,
                invisible: false,
            }));
        }
        cur.at = saved;
    }

    if !tok.valid_closed {
        return Ok(None);
    }
    cur.at += tok.len;
    Ok(Some(ParsedLink {
        tail: tok.tail,
        head: tok.head,
        stroke: tok.stroke,
        label: String::new(),
        invisible: false,
    }))
}

fn take_run(s: &str, ch: u8) -> Option<usize> {
    let n = s.bytes().take_while(|&b| b == ch).count();
    (n > 0).then_some(n)
}

fn parse_mark(b: u8, open: bool) -> Option<EndMark> {
    match (b, open) {
        (b'<', true) | (b'>', false) => Some(EndMark::Arrow),
        (b'o', _) => Some(EndMark::Circle),
        (b'x', _) => Some(EndMark::Cross),
        _ => None,
    }
}

fn scan_link_token(s: &str) -> Option<ScannedLink> {
    let bytes = s.as_bytes();
    let (tail, pos) = match bytes.first().copied().and_then(|b| parse_mark(b, true)) {
        Some(mark) => (Some(mark), 1),
        None => (None, 0),
    };
    let after = &s[pos..];
    let (body_len, stroke, can_label_open, ends_dash) = if after.starts_with("==") {
        let run = after.bytes().take_while(|&b| b == b'=').count();
        (run, Stroke::Thick, run == 2, false)
    } else if after.starts_with("-.") || after.starts_with(".-") || after.starts_with("..") {
        let mut run = 0;
        while matches!(after.as_bytes().get(run), Some(b'-' | b'.')) {
            run += 1;
        }
        let open = after.get(..2) == Some("-.")
            && after
                .as_bytes()
                .get(2)
                .is_none_or(|b| matches!(b, b' ' | b'\t' | b'"'));
        let has_dash = after.as_bytes()[..run].contains(&b'-');
        let ends_dash = after.as_bytes()[run - 1] == b'-';
        if !open && (!has_dash || !ends_dash) {
            return None;
        }
        (run, Stroke::Dotted, open, ends_dash)
    } else if after.starts_with("--") {
        let run = after.bytes().take_while(|&b| b == b'-').count();
        (run, Stroke::Solid, run == 2, true)
    } else {
        return None;
    };

    let end_pos = pos + body_len;
    let end_byte = bytes.get(end_pos).copied();
    if let Some(head) = end_byte.and_then(|b| parse_mark(b, false)) {
        return Some(ScannedLink {
            len: end_pos + 1,
            tail,
            head: Some(head),
            stroke,
            label_open: false,
            valid_closed: true,
        });
    }
    let valid_closed = body_len >= 3 || tail.is_some() || (stroke == Stroke::Dotted && ends_dash);
    let label_open = can_label_open && end_byte.is_some_and(|b| matches!(b, b' ' | b'\t' | b'"'));
    (label_open || valid_closed).then_some(ScannedLink {
        len: end_pos,
        tail,
        head: None,
        stroke,
        label_open,
        valid_closed,
    })
}

// ---- Grid Layout & Rendering ----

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
    let gap_x = if visible_edges {
        (max_edge_w + 2).max(3)
    } else {
        1
    };
    let gap_y = if visible_edges { 3 } else { 1 };
    let pad_x = if visible_edges { 3 } else { 2 };
    let pad_y = if visible_edges { 3 } else { 2 };

    let root_layout = layout_scope(
        &doc.root,
        &doc.nodes,
        &wrapped_nodes,
        gap_x,
        gap_y,
        pad_x,
        pad_y,
        true,
    );

    let mut boxes: Vec<Option<BoxItem>> = (0..doc.nodes.len()).map(|_| None).collect();
    place_boxes(
        &doc.root,
        &root_layout,
        &wrapped_nodes,
        0,
        0,
        gap_x,
        gap_y,
        pad_x,
        pad_y,
        None,
        &mut boxes,
    );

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

#[allow(clippy::too_many_arguments)]
fn layout_scope(
    scope: &Scope,
    nodes: &[NodeData],
    wrapped: &[Vec<String>],
    gap_x: i32,
    gap_y: i32,
    pad_x: i32,
    pad_y: i32,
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
                let sub_layout =
                    layout_scope(sub, nodes, wrapped, gap_x, gap_y, pad_x, pad_y, false);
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
            let span_sum: i32 =
                col_widths[p.col..p.col + p.span].iter().sum::<i32>() + (p.span as i32 - 1) * gap_x;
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

    let grid_w = col_widths.iter().sum::<i32>() + (max_cols as i32 - 1).max(0) * gap_x;
    let grid_h = row_heights.iter().sum::<i32>() + (max_rows as i32 - 1).max(0) * gap_y;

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
        pad_y
    } else {
        1 + header.len() as i32 + 1
    };
    let total_w = (grid_w + 2 * pad_x).max(header_w).max(5);
    let total_h = (grid_h + top_pad + pad_y).max(top_pad + 1);
    ScopeLayout {
        col_widths,
        row_heights,
        header,
        placements,
        total_w,
        total_h,
    }
}

#[allow(clippy::too_many_arguments)]
fn place_boxes(
    scope: &Scope,
    layout: &ScopeLayout,
    wrapped: &[Vec<String>],
    x: i32,
    y: i32,
    gap_x: i32,
    gap_y: i32,
    pad_x: i32,
    pad_y: i32,
    allocated_size: Option<(i32, i32)>,
    out: &mut [Option<BoxItem>],
) {
    let (box_w, box_h) = allocated_size.unwrap_or((layout.total_w, layout.total_h));
    if let Some(idx) = scope.box_node {
        out[idx] = Some(BoxItem {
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
        pad_y
    } else {
        1 + layout.header.len() as i32 + 1
    };
    let left_pad = if scope.box_node.is_none() { 0 } else { pad_x };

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

    for (item, place) in scope.items.iter().zip(&layout.placements) {
        let bx = col_x[place.col];
        let by = row_y[place.row];
        let bw = layout.col_widths[place.col..place.col + place.span]
            .iter()
            .sum::<i32>()
            + (place.span as i32 - 1) * gap_x;
        let bh = layout.row_heights[place.row];
        match item {
            Item::Node(idx) => {
                out[*idx] = Some(BoxItem {
                    rect: Rect {
                        x: bx,
                        y: by,
                        w: bw,
                        h: bh,
                    },
                    lines: wrapped[*idx].clone(),
                    container: false,
                });
            }
            Item::Space => {}
            Item::Composite(sub) => {
                if let Some(sub_layout) = &place.layout {
                    place_boxes(
                        sub,
                        sub_layout,
                        wrapped,
                        bx,
                        by,
                        gap_x,
                        gap_y,
                        pad_x,
                        pad_y,
                        Some((bw, bh)),
                        out,
                    );
                }
            }
        }
    }
}
