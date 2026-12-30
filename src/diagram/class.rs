// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid class diagrams (`classDiagram`) drawn as compartmented class boxes and UML
//! relationships; see [`class_diagram`].

use super::characters::alike;
use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, Group, Groups, MAX_DEPTH, MAX_LINKS, MAX_NODES, Note,
    block_part, count_entry, direction_statement, layout_grouped,
};
use super::{
    Accessibility, case_sensitive_accessibility, decode, names_target, split_statements, text_lines,
};
use crate::{Frame, MAX_INPUT_BYTES, Result};
use std::collections::HashMap;

/// The marks that start and end a relationship's line, longest first so a shorter one never
/// matches part of a longer one.
const MARKS: [(&str, &str, EndMark); 5] = [
    ("()", "()", EndMark::Circle),
    ("<|", "|>", EndMark::Arrow),
    ("<", ">", EndMark::Arrow),
    ("*", "*", EndMark::Composition),
    ("o", "o", EndMark::Aggregation),
];

struct Relation<'a> {
    left: &'a str,
    symbol: &'a str,
    right: &'a str,
    tail: Option<EndMark>,
    head: Option<EndMark>,
}

/// Draw a Mermaid class diagram (`classDiagram`) as compartmented class boxes and relationship
/// connectors in printable ASCII.
///
/// The source starts with `classDiagram` (or `classDiagram-v2`) and may sit inside one Markdown
/// code block fenced with ```` ``` ```` or `~~~`. Statements end at a line end or `;`; lines
/// starting `%%` are comments.
///
/// - Classes may be declared with `class Name { ... }`, `class Name["Label"]`, `class Name`,
///   `Name : member`, `<<stereotype>> Name` or implicitly in relationships. A name in backticks
///   may hold spaces and any punctuation but `;` and `["`.
/// - Members containing `(` and `)` sit in the methods compartment; other members sit in fields.
/// - Relationships are `--` or `..` with any of the marks `<|`, `<`, `*` and `o` at the start and
///   `|>`, `>`, `*` and `o` at the end, optional quoted multiplicities and `: label`.
///   Multiplicities at both ends are drawn as `1 to *`. Dotted connectors draw with `.` and `:`.
/// - `note "text"` draws a note in a box and `note for Name "text"` joins it to a class by a
///   dotted line. The text may run over several lines, and Markdown marks in it stay as written.
/// - `namespace Name {`, class and note statements on the lines after it and `}` draw a frame
///   round those classes. Each `.` in the name opens a frame inside the last.
/// - `direction TD|TB|BT|LR|RL` chooses the flow direction (default `TD`).
/// - `A ()-- B` and `A --() B` join a class to an interface, the name beside the `()`, which is
///   drawn as a box of its own each time with an `o` where the line meets it.
/// - `accTitle` and `accDescr` are skipped, as are `click`, `link` and `callback`, which change
///   nothing drawn, and a class's name alone, for which Mermaid draws nothing either.
///
/// ```
/// use apollinaire_ascii::diagram::class_diagram;
/// let chart = class_diagram("classDiagram\n  class Animal {\n    +name: String\n    +speak()\n  }\n  Animal <|-- Dog")?;
/// assert!(chart.text().contains("Animal"));
/// assert!(chart.text().contains("+name: String"));
/// assert!(chart.text().contains("+speak()"));
/// # Ok::<(), String>(())
/// ```
pub fn class_diagram(source: &str) -> Result<Frame> {
    super::with_front_title(source, class_diagram_fitted)
}

pub(super) fn class_diagram_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The class diagram exceeds the 16 MiB input limit".into());
    }
    let mut reader = Reader::default();
    super::mermaid_lines(source, |number, line| reader.line(number, line))?;
    let (graph, groups) = reader.finish()?;
    layout_grouped(&graph, &groups, max_width)
}

#[derive(Default)]
struct ClassEntry {
    /// The namespace this is directly inside.
    home: Option<usize>,
    label: Vec<String>,
    /// Its type parameter with the `~` marks, kept when it is given a label.
    generic: String,
    stereotypes: Vec<String>,
    fields: Vec<String>,
    methods: Vec<String>,
    self_loop: Option<String>,
}

impl ClassEntry {
    fn into_box(self) -> BoxNode {
        let mut header = self.stereotypes;
        header.extend(self.label);
        let mut sections = vec![header];
        if !self.fields.is_empty() {
            sections.push(self.fields);
        }
        if !self.methods.is_empty() {
            sections.push(self.methods);
        }
        BoxNode {
            sections,
            self_loop: self.self_loop,
            body: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Reader {
    started: bool,
    flow: Option<Flow>,
    ids: HashMap<String, usize>,
    /// The name behind each name drawn.
    drawn: HashMap<String, String>,
    /// The classes, notes and namespaces, each drawn as a box or a frame.
    classes: Vec<ClassEntry>,
    /// Namespaces by the one each is in and its name there.
    namespaces: HashMap<(Option<usize>, String), usize>,
    /// The namespaces being read, the innermost last, with their lines.
    open_namespaces: Vec<(usize, usize)>,
    /// The note being read and its class.
    note: Option<(Note, Option<String>)>,
    /// The notes for a class: the note, the class and the line.
    notes: Vec<(usize, String, usize)>,
    links: Vec<Edge>,
    entries: usize,
    /// Currently open `class Name {` block: (class id, opening line number).
    open_block: Option<(usize, usize)>,
    accessibility: Accessibility,
}

/// Whether `name` is words joined by dots, then at most 1 type parameter between `~` marks, which
/// may hold any other character.
fn valid_class_name(name: &str) -> bool {
    let (name, generic) = name.split_once('~').unwrap_or((name, "~"));
    let plain = |b: u8| {
        b.is_ascii_alphanumeric()
            || matches!(b, b'_' | b'-')
            || super::characters::is_held(char::from(b))
    };
    let word = |part: &str| !part.is_empty() && part.bytes().all(plain) && !part.contains("--");
    let closed = generic
        .strip_suffix('~')
        .is_some_and(|generic| !generic.contains('~'));
    closed && name.split('.').all(word)
}

/// Where `text` is outside quoted text, names in backticks and type parameters.
fn unquoted(text: &str) -> impl Iterator<Item = usize> {
    let mut quote = None;
    text.bytes().enumerate().filter_map(move |(at, b)| {
        if quote.is_some() {
            quote = quote.filter(|q| *q != b);
            return None;
        }
        quote = matches!(b, b'"' | b'`' | b'~').then_some(b);
        quote.is_none().then_some(at)
    })
}

fn is_method(member: &str) -> bool {
    member.contains('(') && member.contains(')')
}

impl Reader {
    fn line(&mut self, number: usize, line: &str) -> Result<()> {
        if line.trim_start().starts_with("%%") {
            return Ok(());
        }
        if let Some((note, class)) = self.note.take() {
            return self.note_text(number, note, class, line);
        }
        for raw in split_statements(line) {
            let stmt = raw.trim();
            if stmt.is_empty() {
                continue;
            }
            if let Some((class_id, _)) = self.open_block {
                let (inner, closed) = block_part(stmt);
                if let Some(inner) = inner {
                    self.add_member(number, class_id, inner)?;
                }
                if closed {
                    self.open_block = None;
                }
                continue;
            }
            if !self.started {
                if !matches!(stmt, "classDiagram" | "classDiagram-v2") {
                    return Err(format!(
                        "Line {number}: a class diagram starts with classDiagram"
                    ));
                }
                self.started = true;
                continue;
            }
            let Some(stmt) = self
                .accessibility
                .strip(number, stmt, case_sensitive_accessibility)
            else {
                return Ok(());
            };
            if !stmt.is_empty() {
                self.statement(number, stmt)?;
            }
        }
        Ok(())
    }

    /// What tells the class called `raw` apart, and the name as given. As in Mermaid, a type
    /// parameter is no part of the first.
    fn class_key(number: usize, raw: &str) -> Result<(&str, &str)> {
        let raw = raw.trim();
        let quoted = raw
            .strip_prefix('`')
            .and_then(|name| name.strip_suffix('`'));
        let name = quoted.unwrap_or(raw);
        if !quoted.map_or_else(|| valid_class_name(raw), |name| !name.is_empty()) {
            return Err(format!(
                "Line {number}: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not '{raw}'"
            ));
        }
        match name.split_once('~') {
            Some((key, _)) if !key.is_empty() => Ok((key, name)),
            _ => Ok((name, name)),
        }
    }

    fn class_id(&mut self, number: usize, name: &str) -> Result<usize> {
        let (key, name) = Self::class_key(number, name)?;
        if let Some(&id) = self.ids.get(key) {
            return Ok(id);
        }
        let label = decode(number, name)?;
        if let Some(other) = self.drawn.insert(label.clone(), name.to_owned()) {
            return Err(format!("Line {number}: {}", alike(&other, name, &label)));
        }
        let generic = label.find('~').map_or("", |at| &label[at..]).to_owned();
        let id = self.add(number, None, vec![label])?;
        self.classes[id].generic = generic;
        self.ids.insert(key.to_owned(), id);
        Ok(id)
    }

    /// Add a box or a frame, inside the namespace `home`.
    fn add(&mut self, number: usize, home: Option<usize>, label: Vec<String>) -> Result<usize> {
        if self.classes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: a class diagram has at most {MAX_NODES} classes, notes and namespaces"
            ));
        }
        self.classes.push(ClassEntry {
            home,
            label,
            ..ClassEntry::default()
        });
        Ok(self.classes.len() - 1)
    }

    fn link(&mut self, number: usize, link: Edge) -> Result<()> {
        if self.links.len() == MAX_LINKS {
            return Err(format!(
                "Line {number}: a class diagram has at most {MAX_LINKS} relationships"
            ));
        }
        self.links.push(link);
        Ok(())
    }

    fn home(&self) -> Option<usize> {
        self.open_namespaces.last().map(|open| open.0)
    }

    fn open_namespace(&mut self, number: usize, rest: &str) -> Result<()> {
        let header = rest.strip_suffix('{').ok_or_else(|| {
            format!("Line {number}: a namespace opens with 'namespace Name {{' and closes with '}}' on a later line")
        })?;
        let (name, label) = parse_class_header(number, header.trim_end())?;
        let mut home = self.home();
        for part in name.trim().split('.') {
            if part.contains('~') || !valid_class_name(part) {
                return Err(format!(
                    "Line {number}: a namespace is named with letters, digits, _ and -, not '{part}'"
                ));
            }
            if std::iter::successors(home, |&id| self.classes[id].home).count() == MAX_DEPTH {
                return Err(format!(
                    "Line {number}: namespaces nest at most {MAX_DEPTH} deep"
                ));
            }
            let key = (home, part.to_owned());
            let id = match self.namespaces.get(&key) {
                Some(&id) => id,
                None => {
                    let label = super::characters::name(number, part)?;
                    self.add(number, home, vec![label])?
                }
            };
            self.namespaces.insert(key, id);
            home = Some(id);
        }
        let id = home.expect("split gives at least one part");
        if let Some(label) = label {
            self.classes[id].label = label;
        }
        self.open_namespaces.push((id, number));
        Ok(())
    }

    fn open_note(&mut self, number: usize, rest: &str) -> Result<()> {
        let usage =
            || format!("Line {number}: a note is written note \"text\" or note for Class \"text\"");
        let (class, text) = rest.split_once('"').ok_or_else(usage)?;
        let class = match class.trim() {
            "" => None,
            class => {
                let name = class.strip_prefix("for ").ok_or_else(usage)?;
                Some(Self::class_key(number, name)?.0.to_owned())
            }
        };
        self.note_text(number, Note::new(number), class, text)
    }

    /// Read a line of a note's text, up to the quote that closes it.
    fn note_text(
        &mut self,
        number: usize,
        mut note: Note,
        class: Option<String>,
        line: &str,
    ) -> Result<()> {
        let Some((text, after)) = line.split_once('"') else {
            note.add(number, line)?;
            self.note = Some((note, class));
            return Ok(());
        };
        if !after.trim().is_empty() {
            return Err(format!("Line {number}: unexpected text after the note"));
        }
        note.add(number, text)?;
        let line = note.line;
        let id = self.add(number, self.home(), note.finish()?)?;
        self.notes.extend(class.map(|class| (id, class, line)));
        Ok(())
    }

    fn add_member(&mut self, number: usize, class_id: usize, raw: &str) -> Result<()> {
        count_entry(&mut self.entries, number, "a class diagram", "members")?;
        // The marks round a stereotype's name are part of no tag.
        let raw = raw.trim();
        let name = raw
            .strip_prefix("<<")
            .and_then(|raw| raw.strip_suffix(">>"));
        let mut lines = text_lines(number, name.unwrap_or(raw))?;
        if name.is_some() {
            lines[0].insert_str(0, "<<");
            lines
                .last_mut()
                .expect("text has at least 1 line")
                .push_str(">>");
        }
        let member = lines.join(" ");
        let syntax = super::characters::syntax(raw, &member);
        let class = &mut self.classes[class_id];
        if syntax.starts_with("<<") && syntax.ends_with(">>") {
            class.stereotypes.extend(lines);
        } else if is_method(syntax) {
            class.methods.extend(lines);
        } else {
            class.fields.extend(lines);
        }
        Ok(())
    }

    fn statement(&mut self, number: usize, stmt: &str) -> Result<()> {
        if stmt == "}" {
            let Some((id, _)) = self.open_namespaces.pop() else {
                return Err(format!("Line {number}: }} closes no class block"));
            };
            if !self.classes.iter().any(|class| class.home == Some(id)) {
                return Err(format!("Line {number}: the namespace holds no class"));
            }
            return Ok(());
        }
        let first = stmt.split_whitespace().next().unwrap_or_default();
        if !self.open_namespaces.is_empty() && !matches!(first, "class" | "namespace" | "note") {
            return Err(format!(
                "Line {number}: a namespace holds only class, note and namespace statements"
            ));
        }
        if matches!(
            first,
            "classDef" | "style" | "cssClass" | "click" | "link" | "callback"
        ) && names_target(stmt)
        {
            return Ok(());
        }
        if first == "direction" {
            self.flow = Some(direction_statement(number, stmt)?);
            return Ok(());
        }
        if first == "class" {
            return self.class_decl(number, stmt[5..].trim());
        }
        if first == "namespace" {
            return self.open_namespace(number, stmt[9..].trim());
        }
        if first == "note" {
            return self.open_note(number, stmt[4..].trim());
        }
        if stmt.starts_with("<<")
            && let Some(end) = stmt.find(">>")
        {
            let class_name = stmt[end + 2..].trim();
            let id = self.class_id(number, class_name)?;
            return self.add_member(number, id, &stmt[..end + 2]);
        }
        if self.try_relation(number, stmt)? {
            return Ok(());
        }
        if let Some((name, member)) = split_outside_quotes(stmt, b':') {
            let id = self.class_id(number, name)?;
            let member = member.trim();
            if !member.is_empty() {
                self.add_member(number, id, member)?;
            }
            return Ok(());
        }
        // Mermaid draws nothing for a name alone.
        if valid_class_name(stmt) {
            return Ok(());
        }
        Err(format!(
            "Line {number}: '{stmt}' is not a class diagram statement this reads"
        ))
    }

    fn class_decl(&mut self, number: usize, rest: &str) -> Result<()> {
        let (header, body) = match split_outside_quotes(rest, b'{') {
            Some((head, tail)) => (head.trim(), Some(tail.trim())),
            None => (rest, None),
        };
        let (header, stereotype) = match header.find("<<") {
            Some(at) if header.ends_with(">>") => header.split_at(at),
            _ => (header, ""),
        };
        // A style's name draws nothing here.
        let header = match header.rsplit_once(":::") {
            Some((name, style)) if valid_class_name(style.trim()) => name.trim(),
            _ => header.trim(),
        };
        let (name, display) = parse_class_header(number, header)?;
        let id = self.class_id(number, name)?;
        let home = self.home();
        let class = &mut self.classes[id];
        if class.home.is_some() && home.is_some() && class.home != home {
            return Err(format!(
                "Line {number}: {name} is already in another namespace"
            ));
        }
        class.home = home.or(class.home);
        if let Some(mut label) = display {
            let last = label.last_mut().expect("text has at least 1 line");
            last.push_str(&class.generic);
            class.label = label;
        }
        if !stereotype.is_empty() {
            self.add_member(number, id, stereotype)?;
        }
        if let Some(tail) = body {
            let (inner, closed) = block_part(tail);
            if let Some(inner) = inner {
                self.add_member(number, id, inner)?;
            }
            if !closed {
                self.open_block = Some((id, number));
            }
        }
        Ok(())
    }

    fn try_relation(&mut self, number: usize, stmt: &str) -> Result<bool> {
        let (rel_part, label_part) = match split_outside_quotes(stmt, b':') {
            Some((r, l)) => (r.trim(), Some(l.trim())),
            None => (stmt, None),
        };
        let Some(relation) = find_relation(rel_part) else {
            return Ok(false);
        };
        let (left_name, card_left) = split_left_card(relation.left.trim());
        let (card_right, right_name) = split_right_card(relation.right.trim());
        let card = |card: Option<&str>| card.map(|card| decode(number, card)).transpose();
        let (card_left, card_right) = (card(card_left)?, card(card_right)?);
        // A `()` at 1 end only makes the name there an interface, drawn anew each time.
        let circle = |mark: Option<EndMark>| mark == Some(EndMark::Circle);
        let ends = (circle(relation.tail), circle(relation.head));
        let mut end = |name: &str, interface: bool| {
            if !interface {
                return self.class_id(number, name);
            }
            let (_, name) = Self::class_key(number, name)?;
            let label = super::characters::name(number, name)?;
            self.add(number, None, vec![label])
        };
        let from = end(left_name, ends == (true, false))?;
        let to = end(right_name, ends == (false, true))?;
        let mut text = text_lines(number, label_part.unwrap_or_default())?;
        // An arrowhead does not show an extension's triangle, so its symbol says it.
        let tag = relation.symbol.contains('|').then_some(relation.symbol);
        text[0] = compose_edge_label(tag, card_left, card_right, &text[0]);
        if from == to {
            count_entry(&mut self.entries, number, "a class diagram", "members")?;
            let mut node = BoxNode {
                sections: Vec::new(),
                self_loop: self.classes[from].self_loop.take(),
                body: Vec::new(),
            };
            node.add_self_loop(&text.join(" "));
            self.classes[from].self_loop = node.self_loop;
            return Ok(true);
        }
        let link = Edge {
            from,
            to,
            text: if text == [""] { Vec::new() } else { text },
            head: relation.head,
            tail: relation.tail,
            dotted: relation.symbol.contains('.'),
            length: 1,
            hidden: false,
        };
        self.link(number, link)?;
        Ok(true)
    }

    fn finish(mut self) -> Result<(Graph, Groups)> {
        if !self.started {
            return Err("A class diagram starts with classDiagram".into());
        }
        if let Some((_, line)) = self.open_block {
            return Err(format!(
                "The class block opened on line {line} is not closed"
            ));
        }
        if let Some((note, _)) = &self.note {
            return Err(note.unclosed());
        }
        if let Some((_, line)) = self.open_namespaces.last() {
            return Err(format!("The namespace opened on line {line} is not closed"));
        }
        self.accessibility.finish()?;
        if self.classes.is_empty() {
            return Err("A class diagram needs at least one class".into());
        }
        for (note, class, line) in std::mem::take(&mut self.notes) {
            let Some(&id) = self.ids.get(&class) else {
                return Err(format!(
                    "Line {line}: the note is for {class}, which no other statement names"
                ));
            };
            self.link(line, Edge::note(note, id))?;
        }
        let mut groups = Groups::new();
        for (id, class) in self.classes.iter().enumerate() {
            if let Some(home) = class.home {
                let group = Group {
                    flow: None,
                    members: Vec::new(),
                };
                groups.entry(home).or_insert(group).members.push(id);
            }
        }
        let graph = Graph {
            kind: "class diagram",
            flow: self.flow.unwrap_or(Flow::Down),
            nodes: self.classes.into_iter().map(ClassEntry::into_box).collect(),
            links: self.links,
        };
        Ok((graph, groups))
    }
}

fn split_outside_quotes(text: &str, needle: u8) -> Option<(&str, &str)> {
    let at = unquoted(text).find(|&at| text.as_bytes()[at] == needle)?;
    Some((&text[..at], &text[at + 1..]))
}

fn parse_class_header(number: usize, header: &str) -> Result<(&str, Option<Vec<String>>)> {
    if let Some((name, rest)) = header.split_once("[\"") {
        let label = rest
            .strip_suffix("\"]")
            .ok_or_else(|| format!("Line {number}: class label bracket is not closed"))?;
        return Ok((name.trim(), Some(text_lines(number, label)?)));
    }
    Ok((header, None))
}

/// The first relationship in `text`: `--` or `..` and the marks that touch it.
fn find_relation(text: &str) -> Option<Relation<'_>> {
    let line = |at: &usize| matches!(text.as_bytes()[*at..], [b'-', b'-', ..] | [b'.', b'.', ..]);
    let at = unquoted(text).find(line)?;
    let (before, after) = (&text[..at], &text[at + 2..]);
    // The `o` that ends or starts a name is no mark.
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let tail = MARKS.iter().find(|(mark, ..)| {
        let name = before.strip_suffix(mark);
        name.is_some_and(|name| *mark != "o" || !name.ends_with(word))
    });
    let head = MARKS.iter().find(|(_, mark, _)| {
        let name = after.strip_prefix(mark);
        name.is_some_and(|name| *mark != "o" || !name.starts_with(word))
    });
    let start = at - tail.map_or(0, |mark| mark.0.len());
    let end = at + 2 + head.map_or(0, |mark| mark.1.len());
    Some(Relation {
        left: &text[..start],
        symbol: &text[start..end],
        right: &text[end..],
        tail: tail.map(|mark| mark.2),
        head: head.map(|mark| mark.2),
    })
}

fn split_left_card(text: &str) -> (&str, Option<&str>) {
    if let Some(rest) = text.strip_suffix('"')
        && let Some((name, card)) = rest.rsplit_once('"')
    {
        return (name.trim(), Some(card));
    }
    (text, None)
}

fn split_right_card(text: &str) -> (Option<&str>, &str) {
    if let Some(rest) = text.strip_prefix('"')
        && let Some((card, name)) = rest.split_once('"')
    {
        return (Some(card), name.trim());
    }
    (None, text)
}

fn compose_edge_label(
    tag: Option<&str>,
    card_left: Option<String>,
    card_right: Option<String>,
    label: &str,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(tag) = tag {
        parts.push(tag.to_owned());
    }
    match (card_left, card_right) {
        (Some(l), Some(r)) => parts.push(format!("{l} to {r}")),
        (Some(c), None) | (None, Some(c)) => parts.push(c),
        (None, None) => {}
    }
    if !label.is_empty() {
        parts.push(label.to_owned());
    }
    parts.join(" ")
}
