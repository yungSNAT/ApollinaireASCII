// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Shared header, node, brace and edge parsing for swimlane and agent flow diagrams.

use super::graph::{BoxNode, Edge, EndMark, Flow, MAX_LINKS, count_link, parse_direction};
use super::{
    check_dropped_tags, decode_span, decode_unchecked, handle_block_or_acc, keep_shown,
    markdown_body, markdown_strip, split_breaks, split_unquoted, strip_inline_comment,
};
use crate::Result;

#[derive(Default)]
struct QuoteState {
    in_quote: bool,
    escaped: bool,
}

impl QuoteState {
    fn step(&mut self, b: u8) -> bool {
        if self.escaped {
            self.escaped = false;
            return true;
        }
        if self.in_quote {
            match b {
                b'\\' => self.escaped = true,
                b'"' => self.in_quote = false,
                _ => {}
            }
            return true;
        }
        if b == b'"' {
            self.in_quote = true;
            return true;
        }
        false
    }
}

fn parse_flow_header<'a>(
    number: usize,
    kind: &str,
    headers: &[&str],
    stmt: &'a str,
) -> Result<(Flow, &'a str)> {
    let (head, tail) = stmt.split_once(';').unwrap_or((stmt, ""));
    let mut parts = head.split_whitespace();
    let first = parts.next().unwrap_or("");
    if !headers.contains(&first) {
        return Err(format!("Line {number}: expected {}", headers.join(" or ")));
    }
    let flow = match parts.next() {
        Some(dir) => parse_direction(number, dir)?,
        None => Flow::Down,
    };
    if parts.next().is_some() {
        return Err(format!("Line {number}: unexpected text on {kind} header"));
    }
    Ok((flow, tail))
}

/// Shared line driver for `swimlane` and `agentflow` headers with optional `TD|TB|BT|LR|RL`.
pub(super) fn parse_flow_header_lines(
    source: &str,
    kind: &str,
    headers: &[&str],
    mut on_stmt: impl FnMut(usize, &str) -> Result<()>,
) -> Result<Flow> {
    super::check_input_size(source, kind)?;
    let (mut flow, mut started, mut in_block, mut block_line) = (Flow::Down, false, false, 0);
    super::mermaid_lines(source, |number, raw| {
        let trimmed = raw.trim();
        if handle_block_or_acc(trimmed, number, started, &mut in_block, &mut block_line) {
            return Ok(());
        }
        let stmt = strip_inline_comment(trimmed);
        let rest = if !started {
            let (parsed, tail) = parse_flow_header(number, kind, headers, stmt)?;
            flow = parsed;
            started = true;
            tail
        } else {
            stmt
        };
        for piece in split_top_level(rest, b";") {
            let piece = piece.trim();
            if !piece.is_empty() {
                on_stmt(number, piece)?;
            }
        }
        Ok(())
    })?;
    if !started {
        return Err(format!("A {kind} starts with {}", headers.join(" or ")));
    }
    if in_block {
        return Err(format!(
            "The accDescr block opened on line {block_line} is not closed"
        ));
    }
    Ok(flow)
}

/// Scan from inside a data block, keeping the depth across lines.
pub(super) fn find_data_end(text: &str, depth: &mut usize) -> Option<usize> {
    let mut q = QuoteState::default();
    for (i, b) in text.bytes().enumerate() {
        if q.step(b) {
            continue;
        }
        match b {
            b'{' => *depth += 1,
            b'}' => {
                *depth -= 1;
                if *depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Split `text` on any separator byte in `seps` outside double quotes and `[](){}` brackets.
pub(super) fn split_top_level<'a>(text: &'a str, seps: &[u8]) -> Vec<&'a str> {
    let (mut out, mut start, mut depth, mut q) = (Vec::new(), 0, 0usize, QuoteState::default());
    for (i, &b) in text.as_bytes().iter().enumerate() {
        if q.step(b) {
            continue;
        }
        match b {
            b'[' | b'(' | b'{' => depth += 1,
            b']' | b')' | b'}' => depth = depth.saturating_sub(1),
            c if depth == 0 && seps.contains(&c) => {
                out.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&text[start..]);
    out
}

const SHAPE_PAIRS: &[(&str, &str)] = &[
    ("(((", ")))"),
    ("((", "))"),
    ("([", "])"),
    ("[[", "]]"),
    ("[(", ")]"),
    ("{{", "}}"),
    ("[/", "/]"),
    ("[\\", "\\]"),
    ("[/", "\\]"),
    ("[\\", "/]"),
    (">", "]"),
    ("[", "]"),
    ("(", ")"),
    ("{", "}"),
];

/// Split a flowchart-style node expression `id[Label]:::class` into `(id, Option<lines>)`.
pub(super) fn parse_node_expr(number: usize, raw: &str) -> Result<(String, Option<Vec<String>>)> {
    let clean = match split_unquoted(raw, ":::") {
        Some((node, class)) if is_node_id(class.trim()) => node.trim(),
        Some(_) => return Err(format!("Line {number}: invalid node class")),
        None => raw.trim(),
    };
    for &(open, close) in SHAPE_PAIRS {
        if let Some(pos) = clean.find(open)
            && let Some(inner) = clean[pos + open.len()..].strip_suffix(close)
        {
            let id = clean[..pos].trim();
            if is_node_id(id) {
                check_label(number, inner)?;
                let lines = split_label_lines(number, inner.trim())?;
                return Ok((id.to_string(), Some(lines)));
            }
        }
    }
    if !is_node_id(clean) {
        return Err(format!("Line {number}: invalid node identifier `{clean}`"));
    }
    Ok((clean.to_string(), None))
}

fn check_label(number: usize, inner: &str) -> Result<()> {
    let mut quote = QuoteState::default();
    let mut closing = Vec::new();
    for b in inner.bytes() {
        if quote.step(b) {
            continue;
        }
        match b {
            b'[' => closing.push(b']'),
            b'(' => closing.push(b')'),
            b'{' => closing.push(b'}'),
            b']' | b')' | b'}' if closing.pop() != Some(b) => {
                return Err(format!(
                    "Line {number}: unexpected closing bracket in label"
                ));
            }
            _ => {}
        }
    }
    if quote.in_quote || !closing.is_empty() {
        return Err(format!("Line {number}: unclosed quote or bracket in label"));
    }
    Ok(())
}

fn is_node_id(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// The rows of a Mermaid label, quoted or not, split at its `<br>` tags. Empty rows are dropped,
/// but for 1 where there is no other.
pub(super) fn split_label_lines(number: usize, text: &str) -> Result<Vec<String>> {
    let trimmed = text.trim();
    let quoted = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| {
            trimmed
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
        });
    let mut lines = if let Some(md) = quoted.and_then(|s| s.strip_prefix('`')) {
        check_dropped_tags(number, md, md, true, false)?;
        let md = markdown_strip(number, md)?;
        let mut lines = markdown_body(number, md)?;
        keep_shown(&mut lines);
        lines
            .into_iter()
            .map(|line| decode_unchecked(number, line.trim()))
            .collect::<Result<Vec<_>>>()?
    } else {
        let text = quoted.unwrap_or(trimmed);
        let lines = split_breaks(number, text, false)?;
        lines
            .iter()
            .map(|line| decode_span(number, line.trim(), text))
            .collect::<Result<Vec<_>>>()?
    };
    lines.retain(|line| !line.trim().is_empty());
    Ok(if lines.is_empty() {
        vec![String::new()]
    } else {
        lines
    })
}

fn clean_edge_label(number: usize, raw: &str) -> Result<String> {
    Ok(split_label_lines(number, raw)?.join(" "))
}

#[derive(Clone, Copy)]
pub(super) struct LinkSpec {
    pub(super) dotted: bool,
    pub(super) arrow: bool,
    pub(super) bidir: bool,
}

pub(super) struct ParsedLink {
    pub(super) lhs: String,
    pub(super) rhs: String,
    pub(super) label: Option<String>,
    pub(super) cross: bool,
    pub(super) spec: LinkSpec,
}

// Longer operators must win before a prefix such as "--" can start a label.
const EDGE_OPS: &[&str] = &[
    "<-->", "-.->", "-.-", "===>", "==>", "====", "===", "---->", "--->", "-->", "----", "---",
    "--x", "--o", "-.", "==", "--",
];

fn next_edge_op(text: &str) -> Option<(usize, &'static str)> {
    let bytes = text.as_bytes();
    let (mut depth, mut q) = (0usize, QuoteState::default());
    for (i, &b) in bytes.iter().enumerate() {
        if q.step(b) {
            continue;
        }
        match b {
            b'[' | b'(' | b'{' => depth += 1,
            b']' | b')' | b'}' => depth = depth.saturating_sub(1),
            b'-' | b'=' | b'<' if depth == 0 => {
                if let Some(&op) = EDGE_OPS
                    .iter()
                    .find(|op| bytes[i..].starts_with(op.as_bytes()))
                {
                    return Some((i, op));
                }
            }
            _ => {}
        }
    }
    None
}

fn split_edge_label<'a>(
    number: usize,
    after: &'a str,
    op: &str,
) -> Result<(Option<String>, &'a str, bool)> {
    let endings = match op {
        "-." => Some((".->", ".-")),
        "==" => Some(("==>", "===")),
        "--" => Some(("-->", "---")),
        _ => None,
    };
    if let Some((close, plain)) = endings {
        let mut quote = QuoteState::default();
        for (i, byte) in after.bytes().enumerate() {
            if quote.step(byte) {
                continue;
            }
            for (end, arrow) in [(close, true), (plain, false)] {
                if let Some(rest) = after.get(i..).and_then(|s| s.strip_prefix(end)) {
                    let label = clean_edge_label(number, &after[..i])?;
                    return Ok((Some(label), rest.trim_start(), arrow));
                }
            }
        }
        return Err(format!("Line {number}: unclosed edge label"));
    }
    let arrow = op.ends_with(['>', 'x', 'o']);
    if let Some(after_pipe) = after.trim_start().strip_prefix('|') {
        let (raw, tail) = split_unquoted(after_pipe, "|")
            .ok_or_else(|| format!("Line {number}: unclosed edge label"))?;
        return Ok((
            Some(clean_edge_label(number, raw)?),
            tail.trim_start(),
            arrow,
        ));
    }
    Ok((None, after.trim_start(), arrow))
}

/// Split a chained flowchart/swimlane/agentflow edge statement into hops.
pub(super) fn parse_edge_chain(number: usize, stmt: &str) -> Result<Option<Vec<ParsedLink>>> {
    let (mut rest, mut hops, mut prev_lhs) = (stmt, Vec::new(), None::<String>);
    while let Some((pos, op)) = next_edge_op(rest) {
        if hops.len() == MAX_LINKS {
            return Err(format!(
                "Line {number}: an edge chain has at most {MAX_LINKS} links"
            ));
        }
        let lhs = prev_lhs
            .take()
            .unwrap_or_else(|| rest[..pos].trim().to_string());
        let (label, after_op, arrow) = split_edge_label(number, &rest[pos + op.len()..], op)?;
        let (rhs, next_rest) = match next_edge_op(after_op) {
            Some((npos, _)) => (after_op[..npos].trim(), &after_op[npos..]),
            None => (after_op.trim(), ""),
        };
        if lhs.is_empty() || rhs.is_empty() {
            return Err(format!("Line {number}: missing edge endpoint"));
        }
        hops.push(ParsedLink {
            lhs,
            rhs: rhs.to_string(),
            label: label.filter(|s| !s.is_empty()),
            cross: op == "--x",
            spec: LinkSpec {
                dotted: op.starts_with("-."),
                arrow,
                bidir: op == "<-->",
            },
        });
        prev_lhs = Some(rhs.to_string());
        rest = next_rest;
    }
    Ok((!hops.is_empty()).then_some(hops))
}

/// Whether `word` introduces a Flowchart-style styling/click statement ignored in ASCII output.
pub(super) fn is_style_stmt(word: &str) -> bool {
    matches!(word, "classDef" | "class" | "style" | "linkStyle" | "click")
}

/// Resolve each `&`-separated endpoint expression with `upsert`.
pub(super) fn resolve_fan(
    expr: &str,
    mut upsert: impl FnMut(&str) -> Result<usize>,
) -> Result<Vec<usize>> {
    split_top_level(expr, b"&")
        .into_iter()
        .map(|p| upsert(p.trim()))
        .collect()
}

#[derive(Default)]
pub(super) struct Links {
    pub(super) edges: Vec<Edge>,
    count: usize,
}

impl Links {
    pub(super) fn push_hop(
        &mut self,
        number: usize,
        subject: &str,
        nodes: &mut [BoxNode],
        lefts: &[usize],
        rights: &[usize],
        hop: &ParsedLink,
    ) -> Result<()> {
        if hop
            .label
            .as_ref()
            .is_some_and(|s| s.len() > crate::MAX_WIDTH)
        {
            return Err(format!(
                "Line {number}: edge label exceeds the canvas width"
            ));
        }
        for &from in lefts {
            for &to in rights {
                count_link(&mut self.count, number, subject)?;
                if from == to {
                    nodes[from].add_self_loop(hop.label.as_deref().unwrap_or(""));
                    continue;
                }
                self.edges.push(Edge {
                    from,
                    to,
                    text: hop.label.clone().into_iter().collect(),
                    head: hop.spec.arrow.then_some(EndMark::Arrow),
                    tail: hop.spec.bidir.then_some(EndMark::Arrow),
                    dotted: hop.spec.dotted,
                    length: 1,
                    hidden: false,
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
