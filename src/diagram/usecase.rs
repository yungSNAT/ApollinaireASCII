// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid UML use case diagrams (`usecase-beta` / `usecase`) drawn as actor and use-case boxes
//! with directed associations and `<<include>>`/`<<extend>>` links; see [`usecase`].

use std::collections::{HashMap, HashSet};

use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, MAX_NODES, count_link, direction_statement, layout_fitted,
};
use super::{clean_quoted, split_unquoted, strip_inline_comment};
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
    super::with_literal_link_front_title(source, usecase_fitted)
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
    if let Some((line, _)) = reader.boundaries.last() {
        return Err(format!(
            "The systemBoundary opened on line {line} is not closed; end closes it"
        ));
    }
    if let Some((line, _, end)) = reader.open {
        let what = if end == "}" { "`@{ }`" } else { "text" };
        return Err(format!("The {what} opened on line {line} is not closed"));
    }
    if reader.nodes.is_empty() {
        return Err("A usecase diagram needs at least one actor or use case".into());
    }
    let mut nodes: Vec<BoxNode> = reader.nodes.into_iter().map(Node::into_box).collect();
    let mut links = reader.links;
    for (number, id, text) in reader.notes {
        let Some(&target) = reader.ids.get(&id) else {
            return Err(format!(
                "Line {number}: the note is for {id}, which is not declared"
            ));
        };
        check_node_count(number, nodes.len())?;
        count_link(&mut reader.relationships, number, "a usecase diagram")?;
        links.push(Edge::note(nodes.len(), target));
        nodes.push(BoxNode::new(text));
    }
    let graph = Graph {
        kind: "usecase diagram",
        flow: reader.flow.unwrap_or(Flow::Down),
        nodes,
        links,
    };
    layout_fitted(&graph, max_width)
}

#[derive(Default)]
struct Reader {
    flow: Option<Flow>,
    ids: HashMap<String, usize>,
    nodes: Vec<Node>,
    links: Vec<Edge>,
    relationships: usize,
    /// The boundaries open here, each with its line.
    boundaries: Vec<(usize, String)>,
    /// The ids of boundaries and links, whose `@{ }` says only how they look.
    looks: HashSet<String>,
    /// Each note's line, target and text.
    notes: Vec<(usize, String, Vec<String>)>,
    /// A statement whose Markdown text or `@{ }` runs on, its line and what ends it.
    open: Option<(usize, String, &'static str)>,
}

struct Node {
    stereotype: Option<String>,
    label: Vec<String>,
    boundary: Option<String>,
    self_loop: Option<String>,
}

impl Node {
    fn into_box(self) -> BoxNode {
        let mut lines: Vec<String> = Vec::new();
        lines.extend(self.stereotype.map(|tag| format!("<<{tag}>>")));
        lines.extend(self.label);
        lines.extend(self.boundary.map(|name| format!("[{name}]")));
        BoxNode {
            self_loop: self.self_loop,
            ..BoxNode::new(lines)
        }
    }
}

fn check_node_count(number: usize, count: usize) -> Result<()> {
    if count == MAX_NODES {
        return Err(format!(
            "Line {number}: a usecase diagram has at most {MAX_NODES} nodes"
        ));
    }
    Ok(())
}

/// `text` without the class, stereotype and `@{ }` after its name, and that stereotype.
fn strip_suffixes(number: usize, text: &str) -> Result<(&str, Option<String>)> {
    let starts = [":::", "<<", "@{"].map(|mark| split_top_level(text, mark));
    let start = starts.iter().flatten().map(|(name, _)| name.len()).min();
    let (name, rest) = text.split_at(start.unwrap_or(text.len()));
    let (mut rest, mut stereotype) = (rest.trim(), None);
    while !rest.is_empty() {
        let after = if let Some(tag) = rest.strip_prefix("<<") {
            tag.split_once(">>").map(|(tag, after)| {
                stereotype = Some(tag.trim().to_owned());
                after
            })
        } else if let Some(data) = rest.strip_prefix("@{") {
            split_unquoted(data, "}").map(|(_, after)| after)
        } else {
            let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | ',');
            let class = rest.strip_prefix(":::");
            class.map(|class| class.trim_start().trim_start_matches(word))
        };
        rest = after
            .ok_or_else(|| {
                let rest = super::characters::restored(rest);
                format!("Line {number}: '{rest}' follows the name here")
            })?
            .trim_start();
    }
    Ok((name.trim(), stereotype))
}

fn identifier(number: usize, raw: &str) -> Result<String> {
    let id = raw.trim();
    if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        let id = super::characters::restored(id);
        return Err(format!("Line {number}: invalid usecase identifier {id:?}"));
    }
    Ok(id.to_owned())
}

/// A label's lines: text, quoted or not, or a Markdown string such as "`Sign **in**`".
fn node_label(number: usize, text: &str) -> Result<Vec<String>> {
    let text = text.trim();
    if let Some(body) = text.strip_prefix('"') {
        let mut escaped = false;
        let end = body.bytes().position(|b| {
            let ends = b == b'"' && !escaped;
            escaped = b == b'\\' && !escaped;
            ends
        });
        if end != body.len().checked_sub(1) {
            return Err(format!("Line {number}: expected a single quoted label"));
        }
    }
    let inner = super::unquoted(text);
    let markdown = inner.strip_prefix('`').and_then(|s| s.strip_suffix('`'));
    let mut lines = Vec::new();
    let mut link = false;
    for row in markdown.unwrap_or(inner).trim_matches('\n').split('\n') {
        super::check_dropped_tags(number, row, row, markdown.is_some(), link)?;
        // Mermaid reads its own codes before the tags and marks here, and HTML's after them.
        let row = super::hold_codes_outside_tags(row, &['#'], markdown.is_some(), link);
        let row = row.map_err(|error| format!("Line {number}: {error}"))?;
        for line in super::split_linked_breaks(number, &row, markdown.is_some(), &mut link)? {
            let line = line.trim();
            lines.push(match markdown {
                Some(_) => super::without_marks(line, false),
                None => line.to_owned(),
            });
        }
    }
    super::keep_shown(&mut lines);
    let lines = lines.iter().map(|line| super::decode_codes(line, &['&']));
    let lines = lines.map(|line| line.map_err(|error| format!("Line {number}: {error}")));
    lines.collect()
}

/// An id and its label, if the text gives one: `Id`, `"Name"`, `Id("Label")` or `Id[Label]`.
/// A node's id and label. Text in quotes is both: Mermaid's id for it has `_` for each character
/// but letters and digits.
fn parse_id_and_label(number: usize, text: &str) -> Result<(String, Option<Vec<String>>)> {
    let trimmed = text.trim();
    if trimmed.starts_with('"') {
        let label = node_label(number, trimmed)?;
        let id = trimmed.trim_matches('"').chars();
        let id = id.map(|c| if c.is_ascii_alphanumeric() { c } else { '_' });
        return Ok((id.collect(), Some(label)));
    }
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some((id_raw, rest)) = trimmed.split_once(open)
            && let Some(inner) = rest.strip_suffix(close)
        {
            let label = node_label(number, inner)?;
            return Ok((identifier(number, id_raw)?, Some(label)));
        }
    }
    Ok((identifier(number, trimmed)?, None))
}

/// What `find` first reads from the rest of `text` outside quotes and brackets, and where; it is
/// given the character before as well.
fn find_top_level<T>(
    text: &str,
    find: impl Fn(Option<char>, &str) -> Option<T>,
) -> Option<(usize, T)> {
    let (mut chars, mut before) = (text.char_indices(), None);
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
                if let Some(found) = find(before, &text[i..]) {
                    return Some((i, found));
                }
            }
            _ => {}
        }
        before = Some(ch);
    }
    None
}

fn split_top_level<'a>(text: &'a str, needle: &str) -> Option<(&'a str, &'a str)> {
    let (at, ()) = find_top_level(text, |_, rest| rest.starts_with(needle).then_some(()))?;
    Some((&text[..at], &text[at + needle.len()..]))
}

/// A link as written between its ends.
#[derive(Clone, Copy, Default)]
struct Link {
    /// How many characters it takes.
    size: usize,
    dashed: bool,
    head: Option<EndMark>,
    tail: Option<EndMark>,
    /// `--|>`, from the special to the general.
    general: bool,
    length: usize,
}

/// The link at the start of `rest`, which follows the character `before`.
fn link_at(before: Option<char>, rest: &str) -> Option<Link> {
    if rest.starts_with("..>") {
        return Some(Link {
            size: 3,
            dashed: true,
            head: Some(EndMark::Arrow),
            length: 1,
            ..Link::default()
        });
    }
    let apart = before.is_none_or(|c| c.is_whitespace() || c == '@');
    let (start, tail) = match rest.as_bytes() {
        [b'<', b'|', b'-', b'-', ..] => (2, Some(EndMark::Arrow)),
        [b'<', b'-', b'-', ..] => (1, Some(EndMark::Arrow)),
        [b'o', b'-', b'-', ..] if apart => (1, Some(EndMark::Circle)),
        [b'x', b'-', b'-', ..] if apart => (1, Some(EndMark::Cross)),
        [b'-', b'-', ..] => (0, None),
        _ => return None,
    };
    let after = rest[start..].trim_start_matches('-');
    let dashes = rest.len() - start - after.len();
    let (end, head) = if tail.is_some() {
        (0, None)
    } else if after.starts_with("|>") {
        (2, Some(EndMark::Arrow))
    } else if after.starts_with('>') {
        (1, Some(EndMark::Arrow))
    } else if after.starts_with('o') {
        (1, Some(EndMark::Circle))
    } else if after.starts_with('x') {
        (1, Some(EndMark::Cross))
    } else {
        (0, None)
    };
    Some(Link {
        size: start + dashes + end,
        dashed: false,
        head,
        tail,
        general: start == 2 || end == 2,
        length: dashes - 1,
    })
}

impl Reader {
    fn statement(&mut self, number: usize, raw: &str) -> Result<()> {
        // A Markdown string and an `@{ }` may run over several lines.
        if let Some((line, mut text, end)) = self.open.take() {
            text.push('\n');
            text.push_str(raw);
            if raw.contains(end) {
                return self.whole(line, &text);
            }
            self.open = Some((line, text, end));
            return Ok(());
        }
        let stmt = strip_inline_comment(raw);
        let data = split_top_level(stmt, "@{");
        let end = if data.is_some_and(|(_, data)| split_unquoted(data, "}").is_none()) {
            Some("}")
        } else {
            let text = stmt.rsplit_once("\"`");
            text.filter(|(_, text)| !text.contains("`\""))
                .map(|_| "`\"")
        };
        if let Some(end) = end {
            self.open = Some((number, stmt.to_owned(), end));
            return Ok(());
        }
        self.whole(number, stmt)
    }

    fn whole(&mut self, number: usize, stmt: &str) -> Result<()> {
        if stmt == "end" {
            return self
                .boundaries
                .pop()
                .map(|_| ())
                .ok_or_else(|| format!("Line {number}: `end` closes no systemBoundary"));
        }
        let first = stmt.split_whitespace().next().unwrap_or("");
        if matches!(first, "classDef" | "class" | "style" | "linkStyle") {
            return Ok(());
        }
        if first == "note" {
            return self.note(number, stmt["note".len()..].trim_start());
        }
        if first == "json" {
            return Err(format!(
                "Line {number}: a json node is not drawn; use actors, use cases, boundaries and notes"
            ));
        }
        if first == "direction" {
            self.flow = Some(direction_statement(number, stmt)?);
            return Ok(());
        }
        if let Some(rest) = stmt.strip_prefix("systemBoundary ") {
            let (id, title) = parse_id_and_label(number, strip_suffixes(number, rest)?.0)?;
            let title = match title {
                Some(lines) => lines.join(" "),
                None => super::characters::name(number, &id)?,
            };
            if title.is_empty() {
                return Err(format!("Line {number}: systemBoundary needs a name"));
            }
            super::graph::check_boundary(number, &title)?;
            self.looks.insert(id);
            self.boundaries.push((number, title));
            return Ok(());
        }
        if let Some(rest) = stmt.strip_prefix("actor ") {
            let mut rest = Some(rest);
            while let Some(actors) = rest {
                let (actor, more) = match split_top_level(actors, ",") {
                    Some((actor, more)) => (actor, Some(more)),
                    None => (actors, None),
                };
                let (clean, stereo) = strip_suffixes(number, actor)?;
                let (id, label) = self.node(number, clean)?;
                let tag = stereo.unwrap_or_else(|| "actor".into());
                self.declare(number, id, label, Some(tag))?;
                rest = more;
            }
            return Ok(());
        }
        if self.try_edge(number, stmt)? {
            return Ok(());
        }
        let (clean, stereo) = strip_suffixes(number, stmt)?;
        if clean.len() < stmt.len() && self.looks.contains(clean) {
            return Ok(());
        }
        let (id, label) = self.node(number, clean)?;
        self.declare(number, id, label, stereo)?;
        Ok(())
    }

    /// `for Target "text"`, after `note`.
    fn note(&mut self, number: usize, rest: &str) -> Result<()> {
        let target = rest.strip_prefix("for ").map(str::trim_start);
        let Some((id, text)) = target.and_then(|rest| rest.split_once(char::is_whitespace)) else {
            return Err(format!(
                "Line {number}: a note is written note for Name \"text\""
            ));
        };
        let text = node_label(number, text)?;
        self.notes.push((number, identifier(number, id)?, text));
        Ok(())
    }

    /// A node's id and the label it is given here. Text in quotes labels only a new node.
    fn node(&self, number: usize, text: &str) -> Result<(String, Option<Vec<String>>)> {
        let (id, label) = parse_id_and_label(number, text)?;
        let known = text.trim_start().starts_with('"') && self.ids.contains_key(&id);
        Ok((id, label.filter(|_| !known)))
    }

    /// The node `id`, made if it is new; what is given here replaces what it had.
    fn declare(
        &mut self,
        number: usize,
        id: String,
        label: Option<Vec<String>>,
        stereotype: Option<String>,
    ) -> Result<usize> {
        if id.is_empty()
            || label
                .as_ref()
                .is_some_and(|lines| lines.iter().all(String::is_empty))
        {
            return Err(format!("Line {number}: usecase node name cannot be empty"));
        }
        let boundary = self.boundaries.last().map(|(_, title)| title.clone());
        if let Some(&at) = self.ids.get(&id) {
            let node = &mut self.nodes[at];
            node.label = label.unwrap_or(std::mem::take(&mut node.label));
            node.stereotype = stereotype.or(node.stereotype.take());
            node.boundary = boundary.or(node.boundary.take());
            return Ok(at);
        }
        check_node_count(number, self.nodes.len())?;
        let label = match label {
            Some(label) => label,
            None => vec![super::characters::name(number, &id)?],
        };
        let at = self.nodes.len();
        self.ids.insert(id, at);
        self.nodes.push(Node {
            stereotype,
            label,
            boundary,
            self_loop: None,
        });
        Ok(at)
    }

    fn end(&mut self, number: usize, raw: &str) -> Result<usize> {
        let (id, label) = self.node(number, strip_suffixes(number, raw)?.0)?;
        self.declare(number, id, label, None)
    }

    fn try_edge(&mut self, number: usize, stmt: &str) -> Result<bool> {
        let Some((at, mut link)) = find_top_level(stmt, link_at) else {
            return Ok(false);
        };
        let (mut left, mut right) = (stmt[..at].trim(), &stmt[at + link.size..]);
        // `A name@--> B` names the link.
        if let Some(named) = left.strip_suffix('@') {
            let start = named.rfind(char::is_whitespace).map_or(0, |at| at + 1);
            self.looks.insert(named[start..].to_owned());
            left = named[..start].trim_end();
        }
        let mut text = Vec::new();
        // `A -- text --> B`
        let plain = link.head.is_none() && link.tail.is_none();
        if let (true, Some((at, second))) = (plain, find_top_level(right, link_at)) {
            text = node_label(number, &right[..at])?;
            right = &right[at + second.size..];
            link = second;
        }
        let (target, label) = if link.dashed {
            dotted_target(number, right.trim())?
        } else {
            split_colon_label(number, right.trim())?
        };
        text.extend(label);
        if link.general {
            text.insert(0, "--|>".into());
        }
        text.retain(|line| !line.is_empty());
        self.push_edge(number, (left, target), text, link)?;
        Ok(true)
    }

    fn push_edge(
        &mut self,
        number: usize,
        ends: (&str, &str),
        text: Vec<String>,
        link: Link,
    ) -> Result<()> {
        count_link(&mut self.relationships, number, "a usecase diagram")?;
        // An arrow that points back is a link the other way.
        let back = link.tail == Some(EndMark::Arrow);
        let (from, to) = if back { (ends.1, ends.0) } else { ends };
        let (from, to) = (self.end(number, from)?, self.end(number, to)?);
        if from == to {
            let mut node = BoxNode::new(Vec::new());
            node.self_loop = self.nodes[from].self_loop.take();
            node.add_self_loop(&text.join(" "));
            self.nodes[from].self_loop = node.self_loop;
            return Ok(());
        }
        self.links.push(Edge {
            from,
            to,
            text,
            head: if back { link.tail } else { link.head },
            tail: if back { None } else { link.tail },
            dotted: link.dashed,
            length: link.length,
            hidden: false,
        });
        Ok(())
    }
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
