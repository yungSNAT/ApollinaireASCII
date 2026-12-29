// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid entity-relationship diagrams (`erDiagram`) drawn as entity boxes and cardinality
//! connectors; see [`er_diagram`].

use super::graph::{
    BoxNode, Edge, Flow, Graph, Groups, MAX_DEPTH, MAX_LINKS, MAX_NODES, Nesting, block_part,
    count_entry, direction_statement, layout_grouped,
};
use super::{Accessibility, characters, keyword, split_statements, text_lines, timeline};
use crate::{Frame, MAX_INPUT_BYTES, Result};
use std::collections::{HashMap, HashSet};

/// How many of an entity a relationship joins, as drawn at its start and at its end.
type Card = (&'static str, &'static str);
const ONE: Card = ("||", "||");
const ZERO_OR_ONE: Card = ("|o", "o|");
const ONE_OR_MORE: Card = ("}|", "|{");
const ZERO_OR_MORE: Card = ("}o", "o{");

/// What Mermaid reads as each. One that starts another comes after it.
const CARDS: &[(&str, Card)] = &[
    ("||", ONE),
    ("|o", ZERO_OR_ONE),
    ("o|", ZERO_OR_ONE),
    ("}|", ONE_OR_MORE),
    ("|{", ONE_OR_MORE),
    ("}o", ZERO_OR_MORE),
    ("o{", ZERO_OR_MORE),
    ("one or zero", ZERO_OR_ONE),
    ("zero or one", ZERO_OR_ONE),
    ("one or more", ONE_OR_MORE),
    ("one or many", ONE_OR_MORE),
    ("many(1)", ONE_OR_MORE),
    ("1+", ONE_OR_MORE),
    ("zero or more", ZERO_OR_MORE),
    ("zero or many", ZERO_OR_MORE),
    ("many(0)", ZERO_OR_MORE),
    ("0+", ZERO_OR_MORE),
    ("many", ZERO_OR_MORE),
    ("only one", ONE),
    ("one", ONE),
    ("1", ONE),
];

/// The lines Mermaid reads between them, and whether each is dotted.
const LINES: &[(&str, bool)] = &[
    ("--", false),
    ("to", false),
    ("..", true),
    (".-", true),
    ("-.", true),
    ("optionally to", true),
];

/// Draw a Mermaid entity-relationship diagram (`erDiagram`) as entity boxes and cardinality
/// connectors in printable ASCII.
///
/// The source starts with `erDiagram` and may sit inside one Markdown code block fenced with
/// ```` ``` ```` or `~~~`. Statements end at a line end or `;`; lines starting `%%` are comments.
///
/// - Entities may be declared with attribute blocks `ENTITY { type name PK "comment" }`, alone on
///   a line, or implicitly in relationships. A name with spaces goes in double quotes, and
///   `ENTITY[Name]` gives the name to draw.
/// - Relationships join 2 entities with Crow's Foot cardinality connectors (`||`, `|o`, `o|`,
///   `}|`, `|{`, `}o`, `o{` on each side of `--` identifying or `..` non-identifying lines) and
///   an optional `: label`. Identifying links draw solid lines; non-identifying links draw dotted
///   lines. Mermaid's words for them, as in `CAR 1 to zero or more DRIVER`, are drawn as the
///   connector.
/// - `subgraph id [Title]` up to its `end` draws a frame round the entities it names first, as in
///   a flowchart. A relationship may join a frame.
/// - `direction TD|TB|BT|LR|RL` chooses the flow direction (default `TD`).
/// - `accTitle`, `accDescr`, `classDef`, `class`, `style` and `:::` classes are skipped.
///
/// ```
/// use apollinaire_ascii::diagram::er_diagram;
/// let chart = er_diagram("erDiagram\n  CUSTOMER ||--o{ ORDER : places")?;
/// assert!(chart.text().contains("CUSTOMER"));
/// assert!(chart.text().contains("||--o{ places"));
/// assert!(chart.text().contains("ORDER"));
/// # Ok::<(), String>(())
/// ```
pub fn er_diagram(source: &str) -> Result<Frame> {
    super::with_front_title(source, er_diagram_fitted)
}

pub(super) fn er_diagram_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The ER diagram exceeds the 16 MiB input limit".into());
    }
    let mut reader = Reader::default();
    super::mermaid_lines(source, |number, line| reader.line(number, line))?;
    let (graph, groups) = reader.finish()?;
    layout_grouped(&graph, &groups, max_width)
}

#[derive(Default)]
struct Reader {
    started: bool,
    flow: Option<Flow>,
    ids: HashMap<String, usize>,
    nodes: Vec<BoxNode>,
    links: Vec<Edge>,
    entries: usize,
    /// The entities with an alias, and the id of each subgraph.
    aliased: HashSet<usize>,
    subgraphs: HashSet<String>,
    /// Currently open `ENTITY {` block: (entity id, opening line number).
    open_block: Option<(usize, usize)>,
    /// Subgraphs not yet ended, the outermost first, and those that are.
    open: Vec<Open>,
    groups: Nesting,
    accessibility: Accessibility,
}

/// A `subgraph` before its `end`.
struct Open {
    name: String,
    title: Vec<String>,
    flow: Option<Flow>,
    /// Every entity and subgraph named inside so far.
    named: Vec<usize>,
    line: usize,
}

/// `text` after `word` in any letter case, unless `word` only starts a longer one.
fn after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let (start, rest) = text.split_at_checked(word.len())?;
    let whole = !word.ends_with(|c: char| c.is_ascii_alphanumeric())
        || !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
    (whole && start.eq_ignore_ascii_case(word)).then(|| rest.trim_start())
}

/// The first of `words` that `text` starts with, and the text after it.
fn one_of<'a, T: Copy>(text: &'a str, words: &[(&str, T)]) -> Option<(T, &'a str)> {
    words
        .iter()
        .find_map(|(word, value)| Some((*value, after(text, word)?)))
}

/// An entity's name at the start of `text`, whether it is in quotes, and the text after it.
fn name(text: &str) -> Option<(&str, bool, &str)> {
    let (name, quoted, rest) = if let Some(text) = text.strip_prefix('"') {
        let (name, rest) = text.split_once('"')?;
        (name, true, rest)
    } else {
        let end = text.find(|c: char| {
            !(c.is_ascii_alphanumeric()
                || matches!(c, '_' | '-' | '*' | '.')
                || characters::is_held(c))
        });
        let (name, rest) = text.split_at(end.unwrap_or(text.len()));
        (name, false, rest)
    };
    (!name.trim().is_empty()).then(|| (name.trim(), quoted, rest.trim_start()))
}

/// The lines a name is drawn as.
fn label(number: usize, name: &str, quoted: bool) -> Result<Vec<String>> {
    if !quoted {
        return Ok(vec![characters::name(number, name)?]);
    }
    if name.contains(['*', '`']) {
        return Err(format!(
            "Line {number}: Markdown in a name is not drawn; leave out the {} in \"{name}\"",
            if name.contains('*') { '*' } else { '`' }
        ));
    }
    text_lines(number, name)
}

/// `text` after any `:::` classes at its start; `None` where they are not names.
fn skip_classes(text: &str) -> Option<&str> {
    let Some(text) = text.strip_prefix(":::") else {
        return Some(text);
    };
    let (_, _, mut rest) = name(text.trim_start())?;
    while let Some(more) = rest.strip_prefix(',') {
        rest = name(more.trim_start())?.2;
    }
    Some(rest)
}

impl Reader {
    fn line(&mut self, number: usize, line: &str) -> Result<()> {
        if line.trim_start().starts_with("%%") {
            return Ok(());
        }
        for raw in split_statements(line) {
            let stmt = raw.trim();
            if stmt.is_empty() {
                continue;
            }
            if let Some((entity_id, _)) = self.open_block {
                let (inner, closed) = block_part(stmt);
                if let Some(inner) = inner {
                    self.add_attr(number, entity_id, inner)?;
                }
                if closed {
                    self.open_block = None;
                }
                continue;
            }
            let mut stmt = stmt;
            if !self.started {
                // Mermaid reads a statement after it on its line, so `LR` there is an entity.
                let rest = stmt.strip_prefix("erDiagram");
                let rest = rest.filter(|rest| rest.is_empty() || rest.starts_with([' ', '\t']));
                let rest = rest
                    .ok_or_else(|| format!("Line {number}: an ER diagram starts with erDiagram"))?;
                self.started = true;
                stmt = rest.trim_start();
            }
            let Some(stmt) = self
                .accessibility
                .strip(number, stmt, timeline::accessibility)
            else {
                return Ok(());
            };
            if !stmt.is_empty() {
                self.statement(number, stmt)?;
            }
        }
        Ok(())
    }

    fn entity_id(&mut self, number: usize, name: &str, quoted: bool) -> Result<usize> {
        let id = if let Some(&id) = self.ids.get(name) {
            id
        } else {
            if self.nodes.len() == MAX_NODES {
                return Err(format!(
                    "Line {number}: an ER diagram has at most {MAX_NODES} entities"
                ));
            }
            let id = self.nodes.len();
            self.ids.insert(name.to_owned(), id);
            self.nodes.push(BoxNode::new(label(number, name, quoted)?));
            id
        };
        if let Some(open) = self.open.last_mut() {
            open.named.push(id);
        }
        Ok(id)
    }

    fn add_attr(&mut self, number: usize, entity_id: usize, raw: &str) -> Result<()> {
        count_entry(&mut self.entries, number, "an ER diagram", "attributes")?;
        let attr = text_lines(number, raw)?.join(" ");
        if self.nodes[entity_id].sections.len() == 1 {
            self.nodes[entity_id].sections.push(vec![attr]);
        } else {
            self.nodes[entity_id].sections[1].push(attr);
        }
        Ok(())
    }

    fn statement(&mut self, number: usize, stmt: &str) -> Result<()> {
        if stmt == "}" {
            return Err(format!("Line {number}: }} closes no entity block"));
        }
        let first = stmt.split_whitespace().next().unwrap_or_default();
        if matches!(first, "classDef" | "class" | "style") {
            return Ok(());
        }
        if first == "direction" {
            let flow = Some(direction_statement(number, stmt)?);
            match self.open.last_mut() {
                Some(open) => open.flow = flow,
                None => self.flow = flow,
            }
            return Ok(());
        }
        if let Some(rest) = keyword(stmt, "subgraph") {
            return self.subgraph(number, rest);
        }
        if stmt == "end" {
            return self.end(number);
        }
        self.entity(number, stmt)?.ok_or_else(|| {
            format!("Line {number}: '{stmt}' is not an ER diagram statement this reads")
        })
    }

    fn subgraph(&mut self, number: usize, stmt: &str) -> Result<()> {
        if self.open.len() == MAX_DEPTH {
            return Err(format!(
                "Line {number}: subgraphs nest at most {MAX_DEPTH} deep"
            ));
        }
        let unread = || {
            format!(
                "Line {number}: a subgraph is written subgraph id or subgraph id [Title], with a \
                 name that has spaces in double quotes"
            )
        };
        let (id, quoted, mut rest) = name(stmt).ok_or_else(unread)?;
        let mut title = label(number, id, quoted)?;
        if let Some(inner) = rest.strip_prefix('[') {
            title = Vec::new();
            rest = inner.trim_start();
            while !rest.starts_with(']') {
                let (word, quoted, more) = name(rest).ok_or_else(unread)?;
                let mut lines = label(number, word, quoted)?.into_iter();
                match (title.last_mut(), lines.next()) {
                    (Some(last), Some(line)) => {
                        last.push(' ');
                        last.push_str(&line);
                    }
                    (_, line) => title.extend(line),
                }
                title.extend(lines);
                rest = more;
            }
            rest = &rest[1..];
        }
        if title.is_empty() || !rest.trim().is_empty() {
            return Err(unread());
        }
        if !self.subgraphs.insert(id.to_owned()) {
            return Err(format!(
                "Line {number}: another subgraph has the id {id}; give this one an id of its own"
            ));
        }
        self.open.push(Open {
            name: id.to_owned(),
            title,
            flow: None,
            named: Vec::new(),
            line: number,
        });
        Ok(())
    }

    fn end(&mut self, number: usize) -> Result<()> {
        let open = self
            .open
            .pop()
            .ok_or_else(|| format!("Line {number}: end closes no subgraph"))?;
        let id = self.entity_id(number, &open.name, false)?;
        self.groups.close(id, open.title, open.flow, open.named);
        Ok(())
    }

    /// Read an entity, or a relationship if one follows it; `None` for neither.
    fn entity(&mut self, number: usize, stmt: &str) -> Result<Option<()>> {
        let Some((first, quoted, mut rest)) = name(stmt) else {
            return Ok(None);
        };
        let alias = match rest.strip_prefix('[').map(|rest| name(rest.trim_start())) {
            Some(Some((alias, quoted, more))) if more.starts_with(']') => {
                rest = more[1..].trim_start();
                Some(label(number, alias, quoted)?)
            }
            Some(_) => return Ok(None),
            None => None,
        };
        let Some(rest) = skip_classes(rest) else {
            return Ok(None);
        };
        if rest.is_empty() || rest.starts_with('{') {
            let id = self.entity_id(number, first, quoted)?;
            // As in Mermaid, the first alias stays.
            if let Some(alias) = alias
                && self.aliased.insert(id)
            {
                self.nodes[id].sections[0] = alias;
            }
            if let Some(tail) = rest.strip_prefix('{') {
                let (inner, closed) = block_part(tail.trim());
                if let Some(inner) = inner {
                    self.add_attr(number, id, inner)?;
                }
                if !closed {
                    self.open_block = Some((id, number));
                }
            }
            return Ok(Some(()));
        }
        if alias.is_some() {
            return Ok(None);
        }
        self.relationship(number, (first, quoted), rest)
    }

    fn relationship(
        &mut self,
        number: usize,
        first: (&str, bool),
        rest: &str,
    ) -> Result<Option<()>> {
        let read = || {
            let ((start, _), rest) = one_of(rest, CARDS)?;
            let (dotted, rest) = one_of(rest, LINES)?;
            let ((_, end), rest) = one_of(rest, CARDS)?;
            let (second, quoted, rest) = name(rest)?;
            let rest = skip_classes(rest)?;
            let text = match rest.strip_prefix(':') {
                Some(text) => text.trim(),
                None if rest.is_empty() => "",
                None => return None,
            };
            let line = if dotted { ".." } else { "--" };
            Some((
                format!("{start}{line}{end}"),
                dotted,
                (second, quoted),
                text,
            ))
        };
        let Some((connector, dotted, second, raw_label)) = read() else {
            return Ok(None);
        };
        let from = self.entity_id(number, first.0, first.1)?;
        let to = self.entity_id(number, second.0, second.1)?;
        let unquoted = raw_label
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(raw_label);
        let mut text = text_lines(number, unquoted)?;
        text[0] = format!("{connector} {}", text[0]).trim_end().to_owned();
        if from == to {
            count_entry(&mut self.entries, number, "an ER diagram", "attributes")?;
            self.nodes[from].add_self_loop(&text.join(" "));
            return Ok(Some(()));
        }
        if self.links.len() == MAX_LINKS {
            return Err(format!(
                "Line {number}: an ER diagram has at most {MAX_LINKS} relationships"
            ));
        }
        self.links.push(Edge {
            from,
            to,
            text,
            head: None,
            tail: None,
            dotted,
            length: 1,
            hidden: false,
        });
        Ok(Some(()))
    }

    fn finish(mut self) -> Result<(Graph, Groups)> {
        if !self.started {
            return Err("An ER diagram starts with erDiagram".into());
        }
        if let Some((_, line)) = self.open_block {
            return Err(format!(
                "The entity block opened on line {line} is not closed"
            ));
        }
        if let Some(open) = self.open.last() {
            return Err(format!("Line {}: the subgraph has no end", open.line));
        }
        self.accessibility.finish()?;
        if self.nodes.is_empty() {
            return Err("An ER diagram needs at least one entity".into());
        }
        let nodes = &mut self.nodes;
        let groups = self
            .groups
            .finish(|node, title| nodes[node].sections = vec![title])?;
        let graph = Graph {
            kind: "ER diagram",
            flow: self.flow.unwrap_or(Flow::Down),
            nodes: self.nodes,
            links: self.links,
        };
        Ok((graph, groups))
    }
}
