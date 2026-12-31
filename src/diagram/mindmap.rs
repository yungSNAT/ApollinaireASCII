// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid mindmaps (`mindmap`) drawn as a tree from the root down; see [`mindmap`].

use super::graph::wrap_lines;
use super::{
    after_kind, branches, check_dropped_tags, decode_unchecked, keep_shown, without_marks,
};
use crate::{Frame, MAX_HEIGHT, MAX_WIDTH, Result};

/// Each node takes a row, so no more can be drawn.
const MAX_NODES: usize = MAX_HEIGHT;
/// Shapes as Mermaid reads them: what opens a node's text, then what may close it.
pub(super) const OPENS: &[&str] = &["-)", "(-", "))", ")", "((", "{{", "(", "["];
pub(super) const CLOSES: &[&str] = &["))", ")", "]", "}}", "(-", "-)", "((", "("];

/// Draw a Mermaid mindmap (`mindmap`) as a tree in printable ASCII, branching as
/// `tree --charset=ascii` does, with the root first and each node's children in source order.
///
/// The source starts with `mindmap` and may sit inside one Markdown code block fenced with
/// ```` ``` ```` or `~~~`; lines starting `%%` are comments.
///
/// - Each line is a node. As in Mermaid, its parent is the nearest node above it that is
///   indented less, and only the first node, the root, may have no parent.
/// - A node is its text alone, or an id followed by its text in a shape: `[..]`, `(..)`,
///   `((..))`, `))..((`, `)..(` or `{{..}}`. Every shape is drawn alike. Text may be
///   double-quoted, may use entity codes such as `#59;`, and breaks at `<br>` or `<br/>`.
///   In a shape it may go on over several lines. Marks of emphasis such as `**` are left out.
/// - `::icon(..)` and `:::class` lines are skipped: the output has no icons or colour.
///
/// Any other syntax is refused with its line number.
///
/// ```
/// use apollinaire_ascii::diagram::mindmap;
/// let map = mindmap("mindmap\n  root((Plan))\n    Goals\n      Ship\n    Risks")?;
/// assert_eq!(map.text(), "Plan        \n|-- Goals   \n|   `-- Ship\n`-- Risks   ");
/// # Ok::<(), String>(())
/// ```
pub fn mindmap(source: &str) -> Result<Frame> {
    super::with_literal_link_front_title(source, mindmap_fitted)
}

pub(super) fn mindmap_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    super::check_input_size(source, "mindmap")?;
    let mut reader = Reader::default();
    super::mermaid_lines(source, |number, line| reader.line(number, line))?;
    if !reader.started {
        return Err("A mindmap starts with mindmap".into());
    }
    if let Some(open) = reader.open {
        return Err(unclosed(open.number));
    }
    if reader.nodes.is_empty() {
        return Err("A mindmap needs a root node".into());
    }
    draw(&reader.nodes, max_width)
}

struct Node {
    indent: usize,
    depth: usize,
    lines: Vec<String>,
}

/// A node whose text goes on over the next line.
struct Open {
    number: usize,
    indent: usize,
    text: String,
    /// What may close the text.
    ends: &'static [char],
}

#[derive(Default)]
struct Reader {
    started: bool,
    nodes: Vec<Node>,
    open: Option<Open>,
}

fn unclosed(number: usize) -> String {
    format!("Line {number}: the node's shape is not closed")
}

impl Reader {
    fn line(&mut self, number: usize, line: &str) -> Result<()> {
        if let Some(mut open) = self.open.take() {
            let trimmed = line.trim();
            if trimmed.starts_with("%%") {
                self.open = Some(open);
                return Ok(());
            }
            open.text.push('\n');
            open.text.push_str(trimmed);
            if line.contains(open.ends) {
                return self.node(open.number, open.indent, &open.text);
            }
            self.open = Some(open);
            return Ok(());
        }
        let text = line.trim_start_matches([' ', '\t']);
        let indent = line.len() - text.len();
        let text = text.trim_end_matches([' ', '\t']);
        if text.is_empty() || text.starts_with("%%") {
            return Ok(());
        }
        if !self.started {
            let Some(rest) = after_kind(text, "mindmap") else {
                return Err(format!("Line {number}: a mindmap starts with mindmap"));
            };
            self.started = true;
            // The root may share the line.
            return self.line(number, rest);
        }
        // Mermaid reads `::icon(` in any case.
        let icon = text
            .get(..7)
            .is_some_and(|start| start.eq_ignore_ascii_case("::icon("));
        if icon || text.starts_with(":::") {
            if self.nodes.is_empty() {
                return Err(format!(
                    "Line {number}: an icon or class follows the node it belongs to"
                ));
            }
            if icon && !text.ends_with(')') {
                return Err(format!("Line {number}: the icon is not closed with ')'"));
            }
            return Ok(());
        }
        // The text in a shape runs to its end, over as many lines as it takes.
        if let Some((_, shape)) = split_id(text)
            && let Some(open) = OPENS.iter().find(|open| shape.starts_with(**open))
        {
            let inner = &shape[open.len()..];
            let (inner, ends): (_, &[char]) = match inner.strip_prefix('"') {
                Some(quoted) => (quoted, &['"']),
                None => (inner, &[')', ']', '(', '}']),
            };
            if !inner.contains(ends) {
                self.open = Some(Open {
                    number,
                    indent,
                    text: text.to_owned(),
                    ends,
                });
                return Ok(());
            }
        }
        self.node(number, indent, text)
    }

    fn node(&mut self, number: usize, indent: usize, text: &str) -> Result<()> {
        // As Mermaid does, the parent is the nearest node above that is indented less.
        let depth = match self.nodes.iter().rev().find(|node| node.indent < indent) {
            Some(parent) => parent.depth + 1,
            None if self.nodes.is_empty() => 0,
            None => {
                return Err(format!(
                    "Line {number}: a mindmap has one root; indent this node under it"
                ));
            }
        };
        if self.nodes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: a mindmap has at most {MAX_NODES} nodes"
            ));
        }
        let lines = label(number, text)?;
        self.nodes.push(Node {
            indent,
            depth,
            lines,
        });
        Ok(())
    }
}

/// A node's id and its shape, which starts at the first bracket; a line opening with `-)` has no id.
fn split_id(text: &str) -> Option<(&str, &str)> {
    let id = if text.starts_with("-)") {
        0
    } else {
        text.find(['(', '[', ')', '{', '}'])?
    };
    Some(text.split_at(id))
}

/// A node's lines of text, broken at each `<br>`, `<br/>` or `<br />`.
pub(super) fn label(number: usize, text: &str) -> Result<Vec<String>> {
    let unclosed = || unclosed(number);
    let (inner, after) = if let Some((_, rest)) = split_id(text) {
        let open = OPENS
            .iter()
            .find(|open| rest.starts_with(**open))
            .ok_or_else(|| {
                format!("Line {number}: a node's shape opens with [, (, ((, )), ) or {{{{")
            })?;
        let rest = &rest[open.len()..];
        let (inner, after) = match rest.strip_prefix('"') {
            Some(quoted) => {
                // Quotes in the text, as round an HTML attribute, are followed by no closing.
                let (end, _) = (quoted.match_indices('"'))
                    .find(|(at, _)| {
                        CLOSES
                            .iter()
                            .any(|close| quoted[at + 1..].starts_with(close))
                    })
                    .ok_or_else(unclosed)?;
                let (inner, after) = (&quoted[..end], &quoted[end + 1..]);
                let marked = inner.strip_prefix('`').and_then(|s| s.strip_suffix('`'));
                (marked.unwrap_or(inner), after)
            }
            None => {
                let end = rest.find([')', ']', '(', '}']).ok_or_else(unclosed)?;
                (rest[..end].trim_matches([' ', '\t']), &rest[end..])
            }
        };
        let close = CLOSES
            .iter()
            .find(|close| after.starts_with(**close))
            .ok_or_else(unclosed)?;
        (inner, &after[close.len()..])
    } else {
        let marked = text.strip_prefix("\"`").and_then(|s| s.strip_suffix("`\""));
        (marked.unwrap_or(text), "")
    };
    if !after.trim_start().is_empty() && !after.trim_start().starts_with("%%") {
        return Err(format!("Line {number}: '{after}' follows the node's shape"));
    }
    let inner = inner.trim_matches('\n');
    let rows = inner.split('\n').count();
    if rows > MAX_HEIGHT {
        return Err(format!(
            "Line {number}: the node's text has {rows} rows; a drawing has at most {MAX_HEIGHT}"
        ));
    }
    let mut lines = Vec::new();
    let mut link = false;
    for row in inner.split('\n') {
        check_dropped_tags(number, row, row, true, link)?;
        let texts = super::split_linked_breaks(number, row, true, &mut link)?;
        lines.extend(texts.iter().map(|text| without_marks(text, true)));
    }
    keep_shown(&mut lines);
    if lines.iter().all(|line| line.trim().is_empty()) {
        return Err(format!("Line {number}: a node needs text"));
    }
    lines
        .into_iter()
        .map(|line| Ok(decode_unchecked(number, &line)?.replace('\t', " ")))
        .collect()
}

fn draw(nodes: &[Node], max_width: Option<usize>) -> Result<Frame> {
    let budget = max_width.unwrap_or(MAX_WIDTH);
    let deepest = nodes.iter().map(|node| node.depth).max().unwrap_or(0);
    // Each level adds 4 columns of branches before a node's text.
    let least = 4 * deepest + 1;
    if budget < least {
        return Err(match max_width {
            Some(_) => format!("The mindmap needs a --max-width of at least {least} columns"),
            None => format!("The mindmap is nested too deeply to fit {MAX_WIDTH} columns"),
        });
    }
    let depths: Vec<usize> = nodes.iter().map(|node| node.depth).collect();
    let mut rows = Vec::new();
    for (node, (branch, further)) in nodes.iter().zip(branches(&depths)) {
        let room = budget - branch.len();
        let mut lines = Vec::new();
        for line in &node.lines {
            // Each wrapped row holds at most `room` bytes other than spaces, so a text with
            // more is refused before it is wrapped.
            let filled = line.bytes().filter(|byte| *byte != b' ').count();
            if filled.div_ceil(room) > MAX_HEIGHT || rows.len() > MAX_HEIGHT {
                return Err(format!(
                    "The mindmap needs more than {MAX_HEIGHT} rows; a drawing has at most {MAX_HEIGHT}"
                ));
            }
            lines.extend(wrap_lines(line, room));
        }
        for (index, line) in lines.into_iter().enumerate() {
            rows.push(format!(
                "{}{line}",
                if index == 0 { &branch } else { &further }
            ));
        }
    }
    if rows.len() > MAX_HEIGHT {
        return Err(format!(
            "The mindmap needs {} rows; a drawing has at most {MAX_HEIGHT}",
            rows.len()
        ));
    }
    Frame::from_text_padded(&rows.join("\n"))
}
