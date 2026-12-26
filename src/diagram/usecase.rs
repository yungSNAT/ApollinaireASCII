// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid UML use case diagrams (`usecase-beta` / `usecase`) drawn as actor and use-case boxes
//! with directed associations and `<<include>>`/`<<extend>>` links; see [`usecase`].

use std::collections::HashMap;

use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, MAX_NODES, count_link, direction_statement, layout_fitted,
};
use super::{clean_quoted, strip_inline_comment};
use crate::{Frame, Result};

/// Draw a Mermaid UML use case diagram (`usecase-beta` or `usecase`) in printable ASCII.
///
/// ```
/// use apollinaire_ascii::diagram::usecase;
/// let chart = usecase(
///     "usecase-beta\n  direction LR\n  actor Customer(\"Customer\")\n  Checkout(\"Place order\")\n  Customer --> Checkout",
/// )?;
/// assert!(chart.text().contains("<<actor>>"));
/// assert!(chart.text().contains("Place order"));
/// # Ok::<(), String>(())
/// ```
pub fn usecase(source: &str) -> Result<Frame> {
    super::with_front_title(source, usecase_fitted)
}

pub(super) fn usecase_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut reader = Reader::default();
    super::parse_kind_lines(
        source,
        "usecase diagram",
        &["usecase-beta", "usecase"],
        true,
        |number, _, trimmed| reader.statement(number, trimmed),
    )?;
    if !reader.boundaries.is_empty() {
        return Err("Unclosed systemBoundary block in usecase diagram".into());
    }
    if reader.nodes.is_empty() {
        return Err("A usecase diagram needs at least one actor or use case".into());
    }
    let graph = Graph {
        kind: "usecase diagram",
        flow: reader.flow.unwrap_or(Flow::Down),
        nodes: reader.nodes,
        links: reader.links,
    };
    layout_fitted(&graph, max_width)
}

#[derive(Default)]
struct Reader {
    flow: Option<Flow>,
    // Node index and the row containing its label, after any stereotype.
    ids: HashMap<String, (usize, usize)>,
    nodes: Vec<BoxNode>,
    links: Vec<Edge>,
    relationships: usize,
    boundaries: Vec<String>,
}

fn strip_suffixes(text: &str) -> (&str, Option<String>) {
    let no_class = split_top_level(text, ":::").map_or(text, |(a, _)| a).trim();
    let (before_stereo, stereo) = if let Some((a, rest)) = split_top_level(no_class, "<<")
        && let Some((s, _)) = rest.split_once(">>")
    {
        (a.trim(), Some(s.trim().to_string()))
    } else {
        (no_class, None)
    };
    let clean = split_top_level(before_stereo, "@{")
        .map_or(before_stereo, |(a, _)| a)
        .trim();
    (clean, stereo)
}

fn identifier(number: usize, raw: &str) -> Result<String> {
    let id = raw.trim();
    if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(format!("Line {number}: invalid usecase identifier {id:?}"));
    }
    Ok(id.to_owned())
}

fn node_label(number: usize, text: &str) -> Result<String> {
    if let Some(body) = text.strip_prefix('"') {
        let mut chars = body.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => {
                    chars.next();
                }
                '"' if chars.as_str().is_empty() => return clean_quoted(number, text),
                '"' => break,
                _ => {}
            }
        }
        return Err(format!("Line {number}: expected a single quoted label"));
    }
    clean_quoted(number, text)
}

fn parse_id_and_label(number: usize, text: &str) -> Result<(String, String)> {
    let trimmed = text.trim();
    if trimmed.starts_with('"') {
        let label = node_label(number, trimmed)?;
        return Ok((trimmed.to_owned(), label));
    }
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some((id_raw, rest)) = trimmed.split_once(open)
            && let Some(inner) = rest.strip_suffix(close)
        {
            let id = identifier(number, id_raw)?;
            let raw_lbl = inner.trim().trim_matches('`');
            let label = node_label(number, raw_lbl)?;
            return Ok((id, label));
        }
    }
    let id = identifier(number, trimmed)?;
    Ok((id.clone(), id))
}

fn split_top_level<'a>(text: &'a str, needle: &str) -> Option<(&'a str, &'a str)> {
    let mut chars = text.char_indices();
    let mut in_quote = false;
    let mut depth = 0usize;
    while let Some((i, ch)) = chars.next() {
        match ch {
            '\\' if in_quote => {
                chars.next();
            }
            '"' => in_quote = !in_quote,
            '(' | '[' | '{' if !in_quote => depth += 1,
            ')' | ']' | '}' if !in_quote => depth = depth.saturating_sub(1),
            _ if !in_quote && depth == 0 => {
                if let Some(after) = text[i..].strip_prefix(needle) {
                    return Some((&text[..i], after));
                }
            }
            _ => {}
        }
    }
    None
}

impl Reader {
    fn statement(&mut self, number: usize, raw: &str) -> Result<()> {
        let stmt = strip_inline_comment(raw);
        if stmt == "end" {
            return self
                .boundaries
                .pop()
                .map(|_| ())
                .ok_or_else(|| format!("Line {number}: `end` closes no systemBoundary"));
        }
        let first = stmt.split_whitespace().next().unwrap_or("");
        if matches!(first, "classDef" | "class" | "style" | "linkStyle" | "note") {
            return Ok(());
        }
        if first == "direction" {
            self.flow = Some(direction_statement(number, stmt)?);
            return Ok(());
        }
        if let Some(rest) = stmt.strip_prefix("systemBoundary ") {
            let (_, title) = parse_id_and_label(number, strip_suffixes(rest).0)?;
            if title.is_empty() {
                return Err(format!("Line {number}: systemBoundary needs a name"));
            }
            super::graph::check_boundary(number, &title)?;
            self.boundaries.push(title);
            return Ok(());
        }
        if let Some(rest) = stmt.strip_prefix("actor ") {
            let (clean, stereo) = strip_suffixes(rest);
            let tag = stereo.unwrap_or_else(|| "actor".into());
            self.upsert_node(number, clean, Some(&tag))?;
            return Ok(());
        }
        if self.try_edge(number, stmt)? {
            return Ok(());
        }
        let (clean, stereo) = strip_suffixes(stmt);
        self.upsert_node(number, clean, stereo.as_deref())?;
        Ok(())
    }

    fn upsert_node(&mut self, number: usize, raw: &str, stereo: Option<&str>) -> Result<usize> {
        let (id, label) = parse_id_and_label(number, raw)?;
        if id.is_empty() || label.is_empty() {
            return Err(format!("Line {number}: usecase node name cannot be empty"));
        }
        if raw.trim() == id
            && let Some((idx, label_row)) = self.ids.get_mut(&id)
        {
            // Only named again: the label stays, and so does what this mention does not give.
            let header = &mut self.nodes[*idx].sections[0];
            if let Some(tag) = stereo {
                header.splice(..*label_row, [format!("<<{tag}>>")]);
                *label_row = 1;
            }
            if let Some(boundary) = self.boundaries.last() {
                header.truncate(*label_row + 1);
                header.push(format!("[{boundary}]"));
            }
            return Ok(*idx);
        }
        let mut header = Vec::new();
        if let Some(tag) = stereo {
            header.push(format!("<<{tag}>>"));
        }
        let row = header.len();
        header.push(label);
        if let Some(boundary) = self.boundaries.last() {
            header.push(format!("[{boundary}]"));
        }
        if let Some((idx, label_row)) = self.ids.get_mut(&id) {
            self.nodes[*idx].sections[0] = header;
            *label_row = row;
            return Ok(*idx);
        }
        if self.nodes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: a usecase diagram has at most {MAX_NODES} nodes"
            ));
        }
        let idx = self.nodes.len();
        self.ids.insert(id, (idx, row));
        self.nodes.push(BoxNode {
            sections: vec![header],
            self_loop: None,
            body: Vec::new(),
        });
        Ok(idx)
    }

    fn ensure_ref(&mut self, number: usize, raw: &str) -> Result<usize> {
        let (raw, _) = strip_suffixes(raw);
        let (id, label) = parse_id_and_label(number, raw)?;
        if let Some(&(idx, row)) = self.ids.get(&id) {
            if label.is_empty() {
                return Err(format!("Line {number}: usecase node name cannot be empty"));
            }
            if raw.trim() != id {
                self.nodes[idx].sections[0][row] = label;
            }
            return Ok(idx);
        }
        self.upsert_node(number, raw, None)
    }

    fn try_edge(&mut self, number: usize, stmt: &str) -> Result<bool> {
        // Inline labelled edge: `A -- label --> B`
        if let Some((left, rest)) = split_top_level(stmt, " -- ")
            && let Some((lbl_raw, right)) = split_top_level(rest, " --> ")
        {
            let label = clean_quoted(number, lbl_raw.trim().trim_matches('`'))?;
            let style = EdgeStyle {
                dashed: false,
                reverse: false,
                arrow: true,
            };
            return self
                .push_edge(number, left.trim(), right.trim(), Some(label), style)
                .map(|()| true);
        }
        // Specialised include/extend: `A ..> : include B` / `A ..> : extend B`
        if let Some((left, rest)) = split_top_level(stmt, "..>") {
            let rhs = rest.trim();
            let style = EdgeStyle {
                dashed: true,
                reverse: false,
                arrow: true,
            };
            let (target, label) = dotted_target(number, rhs)?;
            return self
                .push_edge(number, left.trim(), target, label, style)
                .map(|()| true);
        }
        for (op, reverse, arrow) in [
            ("--|>", false, true),
            ("<|--", true, true),
            ("-->", false, true),
            ("<--", true, true),
            ("--", false, false),
        ] {
            if let Some((left, rhs)) = split_top_level(stmt, op) {
                let (target, label) = split_colon_label(number, rhs.trim())?;
                let style = EdgeStyle {
                    dashed: false,
                    reverse,
                    arrow,
                };
                return self
                    .push_edge(number, left.trim(), target, label, style)
                    .map(|()| true);
            }
        }
        Ok(false)
    }

    fn push_edge(
        &mut self,
        number: usize,
        lhs: &str,
        rhs: &str,
        label: Option<String>,
        style: EdgeStyle,
    ) -> Result<()> {
        let (a, b) = if style.reverse {
            (rhs, lhs)
        } else {
            (lhs, rhs)
        };
        count_link(&mut self.relationships, number, "a usecase diagram")?;
        let from = self.ensure_ref(number, a)?;
        let to = self.ensure_ref(number, b)?;
        let text: Vec<String> = label.filter(|s| !s.is_empty()).into_iter().collect();
        if from == to {
            self.nodes[from].add_self_loop(text.first().map_or("", String::as_str));
            return Ok(());
        }
        self.links.push(Edge {
            from,
            to,
            text,
            head: style.arrow.then_some(EndMark::Arrow),
            tail: None,
            dotted: style.dashed,
            length: 1,
        });
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct EdgeStyle {
    dashed: bool,
    reverse: bool,
    arrow: bool,
}

fn dotted_target(number: usize, rhs: &str) -> Result<(&str, Option<String>)> {
    let Some(rest) = rhs.strip_prefix(':') else {
        return split_colon_label(number, rhs);
    };
    match rest.trim().split_once(char::is_whitespace) {
        Some((kind @ ("include" | "extend"), target)) => {
            Ok((target.trim(), Some(format!("<<{kind}>>"))))
        }
        _ => Err(format!(
            "Line {number}: expected include or extend and a target"
        )),
    }
}

fn split_colon_label(number: usize, rhs: &str) -> Result<(&str, Option<String>)> {
    match split_top_level(rhs, ":") {
        Some((target, rest)) => {
            let label = match rest.strip_prefix("::") {
                Some(class) => class.split_once(':').map(|(_, label)| label),
                None => Some(rest),
            };
            Ok((
                target.trim(),
                label.map(|s| clean_quoted(number, s)).transpose()?,
            ))
        }
        None => Ok((rhs, None)),
    }
}

#[cfg(test)]
mod tests;
