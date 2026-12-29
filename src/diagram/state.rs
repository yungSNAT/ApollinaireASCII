// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid state diagrams (`stateDiagram-v2` and `stateDiagram`) drawn as state boxes and
//! transitions; see [`state_diagram`].

use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, Group, Groups, MAX_DEPTH, MAX_LINKS, MAX_NODES, Note,
    count_entry, direction_statement, layout_grouped,
};
use super::{
    Accessibility, characters, keyword, names_target, split_statements, text_lines, timeline,
};
use crate::{Frame, MAX_INPUT_BYTES, Result};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Draw a Mermaid state diagram (`stateDiagram-v2` or `stateDiagram`) as boxes and arrows in
/// printable ASCII.
///
/// The source starts with `stateDiagram-v2` (or `stateDiagram`) and may sit inside one Markdown
/// code block fenced with ```` ``` ```` or `~~~`. Statements end at a line end or `;`; lines
/// starting `%%` are comments.
///
/// - `[*]` on the left of `-->` is the start state and on the right is the end state, each drawn
///   as `(*)`.
/// - Transitions `A --> B` and `A --> B : label` join states with arrows; a self-transition
///   `A --> A : label` loops back to the state box.
/// - `state "Display text" as Id`, `state Id` and `Id : description` name and describe states.
/// - `direction TD|TB|BT|LR|RL` chooses the flow direction (default `TD`).
/// - `state Id <<choice>>`, `<<fork>>` or `<<join>>` (or `[[fork]]` and so on) draws a box holding
///   that word, unless the state is named before it.
/// - `state Id {` (or `state "Display text" as Id {`), its statements and `}` make a composite
///   state: a frame round its states and its own `[*]`, titled with its description if it has 1,
///   or its name. As in Mermaid, a state belongs to the last composite that names it, and a
///   composite is laid out top to bottom unless its own `direction` says otherwise or a transition
///   crosses its border. Composites nest up to 11 deep.
/// - `--` in a composite splits it into concurrent regions, each in a frame of its own.
/// - `note right of Id : text`, or `note right of Id` with the text on the lines after it up to
///   `end note`, draws the note in a box after the state, joined to it by a dotted line;
///   `left of` draws it before the state. Markdown marks in it stay as written.
/// - `classDef`, `class`, `style`, `:::`, `click`, `hide empty description` and `scale` change
///   nothing drawn and are skipped, as are `accTitle`, `accDescr`, a note with no state and a
///   comment after `%%` or ` #`.
///
/// ```
/// use apollinaire_ascii::diagram::state_diagram;
/// let chart = state_diagram("stateDiagram-v2\n  [*] --> Idle\n  Idle --> Done : finish")?;
/// assert!(chart.text().contains("| (*) |"));
/// assert!(chart.text().contains("| Idle |"));
/// assert!(chart.text().contains("finish"));
/// # Ok::<(), String>(())
/// ```
pub fn state_diagram(source: &str) -> Result<Frame> {
    super::with_front_title(source, state_diagram_fitted)
}

pub(super) fn state_diagram_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The state diagram exceeds the 16 MiB input limit".into());
    }
    let mut reader = Reader::default();
    super::mermaid_lines(source, |number, line| reader.line(number, line))?;
    let (graph, groups) = reader.finish()?;
    layout_grouped(&graph, &groups, max_width)
}

/// A composite state being read.
struct Scope {
    node: usize,
    line: usize,
    /// The region being read, once `--` has split the composite.
    region: Option<usize>,
    /// The line of a `--` with nothing after it yet.
    split: Option<usize>,
    /// The states named so far, until a `--` puts them in the first region.
    named: Vec<usize>,
}

/// A composite state or one of its regions.
struct Composite {
    flow: Option<Flow>,
    /// Empty for a region.
    name: String,
    line: usize,
}

fn too_deep(line: usize) -> String {
    format!("Line {line}: composite states and their regions nest at most {MAX_DEPTH} deep")
}

#[derive(Default)]
struct Reader {
    started: bool,
    flow: Option<Flow>,
    /// Open composites, the outermost first.
    scopes: Vec<Scope>,
    nodes: Vec<BoxNode>,
    links: Vec<Edge>,
    /// Each state's node by its name, and each `[*]`'s by `[*]` and the id Mermaid gives it.
    ids: HashMap<String, usize>,
    /// The composite or region each node is directly inside.
    homes: Vec<Option<usize>>,
    /// How many descriptions each node has under its title.
    described: Vec<usize>,
    /// The nodes whose title is a description, not their name.
    titled: HashSet<usize>,
    composites: BTreeMap<usize, Composite>,
    /// Each note and its state.
    notes: Vec<(usize, usize)>,
    entries: usize,
    /// The note being read, its state and whether it comes before that state.
    note: Option<(Note, usize, bool)>,
    /// The state `state Id` named in the last statement, which `{` may open.
    declared: Option<(usize, String)>,
    accessibility: Accessibility,
}

/// The name `text` starts with and what follows it and its `:::` class.
fn state_id(text: &str) -> Option<(&str, &str)> {
    let name = |text: &str| {
        let end = text.find(|c: char| {
            !(c.is_ascii_alphanumeric() || "_./()+=',?!@$|".contains(c) || characters::is_held(c))
        });
        end.unwrap_or(text.len())
    };
    let text = text.trim_start();
    let end = if text.starts_with("[*]") {
        3
    } else {
        name(text)
    };
    let (id, rest) = text.split_at(end);
    let rest = match rest.trim_start().strip_prefix(":::") {
        Some(class) => &class[class.len() - class.trim_start().len()..],
        None => return (end > 0).then(|| (id, rest.trim_start())),
    };
    let class = rest.find(|c: char| c.is_whitespace() || ":-{%".contains(c));
    let (class, rest) = rest.split_at(class.unwrap_or(rest.len()));
    (end > 0 && !class.is_empty()).then(|| (id, rest.trim_start()))
}

/// `statement` without a comment after it, and whether it had one. In a label or quotes the marks
/// are text.
fn uncommented(statement: &str) -> (&str, bool) {
    let bytes = statement.as_bytes();
    let (mut quoted, mut at) = (false, 0);
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'"' => quoted = !quoted,
            _ if quoted => {}
            b':' if bytes[at..].starts_with(b":::") => at += 2,
            b':' => break,
            b'%' if bytes[at..].starts_with(b"%%") => return (&statement[..at], true),
            b'#' if at == 0 || bytes[at - 1].is_ascii_whitespace() => {
                return (&statement[..at], true);
            }
            _ => {}
        }
        at += 1;
    }
    (statement, false)
}

impl Reader {
    /// The composite or region statements are read into.
    fn inside(&self) -> Option<usize> {
        let scope = self.scopes.last()?;
        Some(scope.region.unwrap_or(scope.node))
    }

    fn line(&mut self, number: usize, line: &str) -> Result<()> {
        if line.trim_start().starts_with("%%") {
            return Ok(());
        }
        if let Some((mut note, state, before)) = self.note.take() {
            if keyword(line.trim(), "end").is_some_and(|rest| rest.eq_ignore_ascii_case("note")) {
                return self.end_note(number, note, state, before);
            }
            note.add(number, line)?;
            self.note = Some((note, state, before));
            return Ok(());
        }
        for raw in split_statements(line) {
            let (stmt, last) = uncommented(raw.trim());
            let stmt = stmt.trim();
            if !stmt.is_empty() {
                if !self.started {
                    if !matches!(stmt, "stateDiagram-v2" | "stateDiagram") {
                        return Err(format!(
                            "Line {number}: a state diagram starts with stateDiagram-v2 or stateDiagram"
                        ));
                    }
                    self.started = true;
                    continue;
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
            if last {
                break;
            }
        }
        Ok(())
    }

    /// The node of the state or `[*]` with the id `key`, drawn as `label` if it is new. It moves to
    /// the composite being read, unless that is the state itself or inside it.
    fn node(&mut self, number: usize, key: &str, label: &str) -> Result<usize> {
        if key == "root" {
            return Err(format!(
                "Line {number}: Mermaid keeps the id root for the diagram itself, so it draws no state named root and gives a [*] inside it the top level's id; name the state another way"
            ));
        }
        let id = match self.ids.get(key) {
            Some(&id) => id,
            None => {
                let id = self.add(number, vec![label.to_owned()])?;
                self.ids.insert(key.to_owned(), id);
                id
            }
        };
        let home = self.inside();
        let mut outer = home;
        while let Some(group) = outer.filter(|&group| group != id) {
            outer = self.homes[group];
        }
        if home.is_some() && outer.is_none() {
            self.homes[id] = home;
            if let Some(scope) = self.scopes.last_mut() {
                scope.named.push(id);
            }
        }
        Ok(id)
    }

    /// Add a box of `lines`.
    fn add(&mut self, number: usize, lines: Vec<String>) -> Result<usize> {
        if self.nodes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: a state diagram has at most {MAX_NODES} states and notes"
            ));
        }
        self.nodes.push(BoxNode::new(lines));
        self.homes.push(None);
        self.described.push(0);
        Ok(self.nodes.len() - 1)
    }

    fn link(&mut self, number: usize, link: Edge) -> Result<()> {
        if self.links.len() == MAX_LINKS {
            return Err(format!(
                "Line {number}: a state diagram has at most {MAX_LINKS} transitions"
            ));
        }
        self.links.push(link);
        Ok(())
    }

    /// Open a note on the side of the state that starts `rest`, or read one on this line alone.
    fn open_note(&mut self, number: usize, before: bool, rest: &str) -> Result<()> {
        let (name, text) = match rest.split_once(':') {
            Some((name, text)) => (name.trim(), Some(text)),
            None => (rest, None),
        };
        let state = self.named(number, name)?;
        let mut note = Note::new(number);
        if let Some(text) = text {
            note.add(number, text)?;
            return self.end_note(number, note, state, before);
        }
        self.note = Some((note, state, before));
        Ok(())
    }

    fn end_note(&mut self, number: usize, note: Note, state: usize, before: bool) -> Result<()> {
        let note = self.add(number, note.finish()?)?;
        self.notes.push((note, state));
        let (from, to) = if before { (note, state) } else { (state, note) };
        self.link(number, Edge::note(from, to))
    }

    /// The node of the state `name`, which must be all of it.
    fn named(&mut self, number: usize, name: &str) -> Result<usize> {
        match state_id(name) {
            Some((id, "")) if id != "[*]" => self.node(number, id, &characters::name(number, id)?),
            _ => Err(format!(
                "Line {number}: a state is named with letters, digits and _./()+=',?!@$|, not '{name}'"
            )),
        }
    }

    /// Refuse a composite or region more than [`MAX_DEPTH`] deep.
    fn check_depth(&self, group: usize) -> Result<()> {
        let outer = std::iter::successors(Some(group), |&inner| self.homes[inner]);
        if outer.take(MAX_DEPTH + 1).count() > MAX_DEPTH {
            return Err(too_deep(self.composites[&group].line));
        }
        Ok(())
    }

    fn open(&mut self, number: usize, node: usize, name: String) -> Result<()> {
        self.composites.entry(node).or_insert(Composite {
            flow: None,
            name,
            line: number,
        });
        self.scopes.push(Scope {
            node,
            line: number,
            region: None,
            split: None,
            named: Vec::new(),
        });
        // A composite opened again inside itself is no deeper, but is read as deep.
        if self.scopes.len() > MAX_DEPTH {
            return Err(too_deep(number));
        }
        self.check_depth(node)
    }

    /// Start a region of the innermost composite, on `line`.
    fn region(&mut self, line: usize) -> Result<usize> {
        let node = self.add(line, vec![String::new()])?;
        let outer = self.scopes.last().map(|scope| scope.node);
        self.homes[node] = outer;
        let name = String::new();
        self.composites.insert(
            node,
            Composite {
                flow: None,
                name,
                line,
            },
        );
        self.check_depth(node)?;
        Ok(node)
    }

    /// Split the innermost composite at the `--` on `line`.
    fn split(&mut self, line: usize) -> Result<()> {
        let scope = self.scopes.last_mut().expect("a composite is open");
        let (outer, first) = (scope.node, scope.region.is_none());
        let named = std::mem::take(&mut scope.named);
        if first {
            let region = self.region(line)?;
            for node in named {
                if self.homes[node] == Some(outer) {
                    self.homes[node] = Some(region);
                }
            }
            let flow = self
                .composites
                .get_mut(&outer)
                .and_then(|outer| outer.flow.take());
            self.composites.get_mut(&region).expect("just added").flow = flow;
        }
        self.end_stars(outer);
        let region = self.region(line)?;
        self.scopes.last_mut().expect("still open").region = Some(region);
        Ok(())
    }

    /// Forget the `[*]` states of the region of `outer` being read: each region has its own.
    fn end_stars(&mut self, outer: usize) {
        let name = &self.composites[&outer].name;
        for side in ["start", "end"] {
            self.ids.remove(&format!("[*]{name}_{side}"));
        }
    }

    fn close(&mut self, number: usize) -> Result<()> {
        let scope = self
            .scopes
            .pop()
            .ok_or_else(|| format!("Line {number}: }} closes no composite state"))?;
        if scope.region.is_some() {
            self.end_stars(scope.node);
        }
        Ok(())
    }

    /// The node of one end of a transition, and what follows it.
    fn endpoint<'a>(
        &mut self,
        number: usize,
        raw: &'a str,
        side: &str,
    ) -> Result<(usize, &'a str)> {
        let Some((name, rest)) = state_id(raw) else {
            return Err(format!(
                "Line {number}: a state is named with letters, digits and _./()+=',?!@$|, or [*], not '{}'",
                raw.trim()
            ));
        };
        if name == "[*]" {
            let outer = self.scopes.last();
            let outer = outer.map_or("root", |scope| &self.composites[&scope.node].name);
            let key = format!("[*]{outer}_{side}");
            return Ok((self.node(number, &key, "(*)")?, rest));
        }
        Ok((self.named(number, name)?, rest))
    }

    fn statement(&mut self, number: usize, stmt: &str) -> Result<()> {
        let declared = self.declared.take();
        // `}` may end the line of the last statement in a composite.
        let (mut inner, mut ends) = (stmt, 0);
        while let Some(text) = inner.strip_suffix('}')
            && (text.is_empty() || text.ends_with(char::is_whitespace))
        {
            (inner, ends) = (text.trim_end(), ends + 1);
        }
        if ends > 0 && !inner.replace(":::", "").contains(':') {
            if !inner.is_empty() {
                self.statement(number, inner)?;
            }
            return (0..ends).try_for_each(|_| self.close(number));
        }
        if stmt == "--"
            && let Some(scope) = self.scopes.last_mut()
        {
            scope.split = Some(number);
            return Ok(());
        }
        if let Some(line) = self.scopes.last_mut().and_then(|scope| scope.split.take()) {
            self.split(line)?;
        }
        if let Some((node, name)) = declared
            && let Some(rest) = stmt.strip_prefix('{')
        {
            self.open(number, node, name)?;
            return self.after_open(number, rest);
        }
        if let Some(rest) = keyword(stmt, "note") {
            // Mermaid draws no note that stands alone.
            let alone = rest.strip_prefix('"').and_then(|rest| rest.split_once('"'));
            if alone.is_some_and(|(_, after)| keyword(after.trim_start(), "as").is_some()) {
                return Ok(());
            }
            for (side, before) in [("left", true), ("right", false)] {
                if let Some(rest) = keyword(rest, side).and_then(|of| keyword(of, "of")) {
                    return self.open_note(number, before, rest);
                }
            }
        }
        let first = stmt.split_whitespace().next().unwrap_or_default();
        let scale = keyword(stmt, "scale").and_then(|rest| rest.strip_suffix("width"));
        let names =
            matches!(first, "classDef" | "class" | "style") || first.eq_ignore_ascii_case("click");
        if names && names_target(stmt)
            || scale.is_some_and(|size| size.trim().parse::<u32>().is_ok())
            || stmt.eq_ignore_ascii_case("hide empty description")
        {
            return Ok(());
        }
        if first == "direction" {
            let flow = Some(direction_statement(number, stmt)?);
            match self
                .inside()
                .and_then(|group| self.composites.get_mut(&group))
            {
                Some(composite) => composite.flow = flow,
                None => self.flow = flow,
            }
            return Ok(());
        }
        if first == "state" && !stmt[5..].trim_start().starts_with("--") {
            return self.state_decl(number, stmt[5..].trim());
        }
        if let Some((name, rest)) = state_id(stmt) {
            if let Some(right) = rest.strip_prefix("-->") {
                return self.transition(number, stmt, right);
            }
            let desc = rest.strip_prefix(':');
            if name != "[*]" && (rest.is_empty() || desc.is_some()) {
                let id = self.named(number, name)?;
                let desc = desc.unwrap_or_default().trim();
                if !desc.is_empty() {
                    self.describe(number, id, desc)?;
                }
                return Ok(());
            }
        }
        Err(format!(
            "Line {number}: '{stmt}' is not a state diagram statement this reads"
        ))
    }

    /// Add a description under the title of a state.
    fn describe(&mut self, number: usize, id: usize, text: &str) -> Result<()> {
        count_entry(&mut self.entries, number, "a state diagram", "descriptions")?;
        self.described[id] += 1;
        let lines = text_lines(number, text)?;
        match self.nodes[id].sections.get_mut(1) {
            Some(section) => section.extend(lines),
            None => self.nodes[id].sections.push(lines),
        }
        Ok(())
    }

    /// Read what follows a composite's `{` on its line.
    fn after_open(&mut self, number: usize, rest: &str) -> Result<()> {
        match rest.trim() {
            "" => Ok(()),
            rest => self.statement(number, rest),
        }
    }

    fn state_decl(&mut self, number: usize, rest: &str) -> Result<()> {
        // A brace in a quoted description is text.
        let quoted = rest.strip_prefix('"').map(|text| {
            text.split_once('"')
                .ok_or_else(|| format!("Line {number}: state description quote is not closed"))
        });
        let quoted = quoted.transpose()?;
        let (label, rest) = quoted.map_or((None, rest), |(label, rest)| (Some(label), rest));
        let (name, body) = match rest.split_once('{') {
            Some((name, body)) => (name.trim(), Some(body)),
            None => (rest.trim(), None),
        };
        let name = match label {
            Some(_) => keyword(name, "as").ok_or_else(|| {
                format!("Line {number}: expected 'as <state>' after state description")
            })?,
            None => name,
        };
        let known = self.nodes.len();
        let kind = ["choice", "fork", "join"].into_iter().find_map(|kind| {
            [format!("<<{kind}>>"), format!("[[{kind}]]")]
                .iter()
                .find_map(|mark| {
                    let at = name.len().checked_sub(mark.len())?;
                    let end = name.get(at..)?;
                    end.eq_ignore_ascii_case(mark).then(|| (&name[..at], kind))
                })
        });
        if let Some((name, kind)) = kind
            && label.is_none()
            && body.is_none()
        {
            let id = self.named(number, name.trim())?;
            if id == known {
                self.nodes[id].sections[0][0] = format!("<<{kind}>>");
            }
            return Ok(());
        }
        // A `:` after a quoted description starts another, but `:::` names a class.
        let colon = |text: &str| text.replace(":::", "   ").find(':');
        let (name, more) = match colon(name).filter(|_| label.is_some()) {
            Some(at) => (name[..at].trim_end(), name[at + 1..].trim()),
            None => (name, ""),
        };
        let id = self.named(number, name)?;
        if let Some(label) = label {
            if self.titled.insert(id) {
                self.nodes[id].sections[0] = text_lines(number, label)?;
            } else {
                self.describe(number, id, label)?;
            }
        }
        if !more.is_empty() {
            self.describe(number, id, more)?;
        }
        let name = name.to_owned();
        if let Some(body) = body {
            self.open(number, id, name)?;
            return self.after_open(number, body);
        }
        self.declared = Some((id, name));
        Ok(())
    }

    fn transition(&mut self, number: usize, left: &str, right: &str) -> Result<()> {
        let (from, _) = self.endpoint(number, left, "start")?;
        let (to, rest) = self.endpoint(number, right, "end")?;
        let label = match rest.strip_prefix(':') {
            Some(label) if label.trim().is_empty() => Vec::new(),
            Some(label) => text_lines(number, label)?,
            None if rest.is_empty() => Vec::new(),
            None => {
                return Err(format!(
                    "Line {number}: expected : and a label after the transition, not '{rest}'"
                ));
            }
        };
        if from == to {
            count_entry(&mut self.entries, number, "a state diagram", "descriptions")?;
            self.nodes[from].add_self_loop(&label.join(" "));
            return Ok(());
        }
        let link = Edge {
            from,
            to,
            text: label,
            head: Some(EndMark::Arrow),
            tail: None,
            dotted: false,
            length: 1,
            hidden: false,
        };
        self.link(number, link)
    }

    fn finish(mut self) -> Result<(Graph, Groups)> {
        if !self.started {
            return Err("A state diagram starts with stateDiagram-v2 or stateDiagram".into());
        }
        if let Some((note, ..)) = &self.note {
            return Err(note.unclosed());
        }
        self.accessibility.finish()?;
        if let Some(Scope { node, line, .. }) = self.scopes.last() {
            return Err(format!(
                "Line {line}: composite state {} has no closing }}",
                self.composites[node].name
            ));
        }
        if self.nodes.is_empty() {
            return Err("A state diagram needs at least one state".into());
        }
        // Mermaid names each `[*]` `<composite or root>_start` or `_end` and keeps the first node
        // of an id, so a state of that name beside that `[*]` is one state with it.
        if let Some(key) = self
            .ids
            .keys()
            .filter_map(|key| key.strip_prefix("[*]"))
            .filter(|key| self.ids.contains_key(*key))
            .min()
        {
            return Err(format!(
                "{key} is the id Mermaid gives a [*] state in this diagram, so Mermaid draws {key} and that [*] as one state; name the state another way"
            ));
        }
        for &(note, state) in &self.notes {
            self.homes[note] = self.homes[state];
        }
        let mut groups = Groups::new();
        for (node, home) in self.homes.iter().enumerate() {
            let Some(home) = home else { continue };
            let group = groups.entry(*home).or_insert_with(|| Group {
                flow: Some(self.composites[home].flow.unwrap_or(Flow::Down)),
                members: Vec::new(),
            });
            group.members.push(node);
        }
        for (&node, Composite { name, line, .. }) in &self.composites {
            self.check_depth(node)?;
            // A composite's description is its title.
            let sections = &mut self.nodes[node].sections;
            if sections.len() > 1 {
                if self.described[node] > 1 || self.titled.contains(&node) {
                    return Err(format!(
                        "Line {line}: composite state {name} has more than 1 description"
                    ));
                }
                sections.remove(0);
            }
        }
        let graph = Graph {
            kind: "state diagram",
            flow: self.flow.unwrap_or(Flow::Down),
            nodes: self.nodes,
            links: self.links,
        };
        Ok((graph, groups))
    }
}
