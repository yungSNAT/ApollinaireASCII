// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid state diagrams (`stateDiagram-v2` and `stateDiagram`) drawn as state boxes and
//! transitions; see [`state_diagram`].

use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, MAX_DEPTH, MAX_LINKS, MAX_NODES, Note, count_entry,
    direction_statement, layout_fitted,
};
use super::{Accessibility, decode, keyword, split_statements, timeline};
use crate::{Frame, MAX_INPUT_BYTES, Result};
use std::collections::{HashMap, HashSet};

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
/// - `state Id {` (or `state "Display text" as Id {`), statements on the lines after it and `}`
///   make a composite state, drawn as Mermaid lays out one with no transition across its
///   border: its states, with their own `[*]`, laid out on their own (top to bottom unless its
///   own `direction` says otherwise) inside a box titled with its name, which transitions to
///   `Id` meet. Composites nest up to 11 deep, as far as Mermaid lays them out on their own. A
///   statement naming a state of another composite or of the top level, concurrent regions
///   (`--`) and a description or self-transition on a composite are refused.
/// - `note right of Id : text`, or `note right of Id` with the text on the lines after it up to
///   `end note`, draws the note in a box after the state, joined to it by a dotted line;
///   `left of` draws it before the state. Markdown marks in it stay as written.
/// - `classDef`, `class` and `style` statements are skipped because the output has no colour, as
///   are `accTitle` and `accDescr`.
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
    let mut reader = Reader {
        max_width,
        scopes: vec![Scope::default()],
        ..Reader::default()
    };
    super::mermaid_lines(source, |number, line| reader.line(number, line))?;
    layout_fitted(&reader.finish()?, max_width)
}

/// The states and transitions of the top level or of one composite state.
#[derive(Default)]
struct Scope {
    flow: Option<Flow>,
    ids: HashMap<String, usize>,
    nodes: Vec<BoxNode>,
    links: Vec<Edge>,
    /// The composite state this scope draws: its node in the parent scope, name and line.
    owner: Option<(usize, String, usize)>,
}

#[derive(Default)]
struct Reader {
    started: bool,
    max_width: Option<usize>,
    /// Open scopes, the top level first.
    scopes: Vec<Scope>,
    /// The composite state each named state belongs to, `None` for the top level.
    homes: HashMap<String, Option<String>>,
    /// The ids Mermaid gives the `[*]` states drawn so far.
    pseudo: HashSet<String>,
    states: usize,
    transitions: usize,
    entries: usize,
    /// The note being read, its state and whether it comes before that state.
    note: Option<(Note, usize, bool)>,
    accessibility: Accessibility,
}

const COMPOSITE_PLAIN: &str =
    "is a composite state, which is drawn without descriptions or transitions to itself";

fn valid_id(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn place(owner: Option<&str>) -> String {
    owner.map_or_else(
        || "the top level".into(),
        |name| format!("composite state {name}"),
    )
}

impl Reader {
    fn scope(&mut self) -> &mut Scope {
        self.scopes.last_mut().expect("the top level stays open")
    }

    fn owner(&self) -> Option<String> {
        let (_, name, _) = self.scopes.last()?.owner.as_ref()?;
        Some(name.clone())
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
            let stmt = raw.trim();
            if stmt.is_empty() {
                continue;
            }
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
        Ok(())
    }

    fn node(&mut self, number: usize, key: &str, label: &str) -> Result<usize> {
        // `[*]` is local to each composite, as Mermaid names it after the composite; its keys
        // are no state's name.
        if let Some(side) = key.strip_prefix("[*]") {
            let side = if side.is_empty() { "start" } else { "end" };
            let owner = self.owner().unwrap_or_else(|| "root".into());
            self.pseudo.insert(format!("{owner}_{side}"));
        } else if key == "root" {
            return Err(format!(
                "Line {number}: Mermaid keeps the id root for the diagram itself, so it draws no state named root and gives a [*] inside it the top level's id; name the state another way"
            ));
        } else {
            let here = self.owner();
            let home = self.homes.entry(key.to_owned()).or_insert(here.clone());
            if *home != here {
                return Err(format!(
                    "Line {number}: {key} belongs to {}, not {}; naming a state across a composite state's border is not supported",
                    place(home.as_deref()),
                    place(here.as_deref())
                ));
            }
        }
        if let Some(&id) = self.scope().ids.get(key) {
            return Ok(id);
        }
        let id = self.add(number, vec![label.to_owned()])?;
        self.scope().ids.insert(key.to_owned(), id);
        Ok(id)
    }

    /// Add a box of `lines` to the open scope.
    fn add(&mut self, number: usize, lines: Vec<String>) -> Result<usize> {
        if self.states == MAX_NODES {
            return Err(format!(
                "Line {number}: a state diagram has at most {MAX_NODES} states and notes"
            ));
        }
        self.states += 1;
        let nodes = &mut self.scope().nodes;
        nodes.push(BoxNode {
            sections: vec![lines],
            self_loop: None,
            body: Vec::new(),
        });
        Ok(nodes.len() - 1)
    }

    fn link(&mut self, number: usize, link: Edge) -> Result<()> {
        if self.transitions == MAX_LINKS {
            return Err(format!(
                "Line {number}: a state diagram has at most {MAX_LINKS} transitions"
            ));
        }
        self.transitions += 1;
        self.scope().links.push(link);
        Ok(())
    }

    /// Open a note on the side of the state that starts `rest`, or read one on this line alone.
    fn open_note(&mut self, number: usize, before: bool, rest: &str) -> Result<()> {
        let (name, text) = match rest.split_once(':') {
            Some((name, text)) => (name.trim(), Some(text)),
            None => (rest, None),
        };
        if !valid_id(name) {
            return Err(format!(
                "Line {number}: a state is named with ASCII letters, digits and _, not '{name}'"
            ));
        }
        let state = self.node(number, name, name)?;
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
        let (from, to) = if before { (note, state) } else { (state, note) };
        self.link(number, Edge::note(from, to))
    }

    /// Refuse a description or self-transition on a composite state.
    fn plain(&mut self, number: usize, id: usize, name: &str) -> Result<()> {
        let node = &self.scope().nodes[id];
        if node.body.is_empty() {
            return Ok(());
        }
        Err(format!("Line {number}: {name} {COMPOSITE_PLAIN}"))
    }

    fn open(&mut self, number: usize, id: usize, name: &str) -> Result<()> {
        let node = &self.scope().nodes[id];
        if !node.body.is_empty() {
            return Err(format!(
                "Line {number}: composite state {name} is already defined"
            ));
        }
        if node.sections.len() > 1 || node.self_loop.is_some() {
            return Err(format!("Line {number}: {name} {COMPOSITE_PLAIN}"));
        }
        if self.scopes.len() > MAX_DEPTH {
            return Err(format!(
                "Line {number}: composite states nest at most {MAX_DEPTH} deep"
            ));
        }
        self.scopes.push(Scope {
            owner: Some((id, name.to_owned(), number)),
            ..Scope::default()
        });
        Ok(())
    }

    /// Lay out the composite state `}` closes on its own and draw it inside its box.
    fn close(&mut self, number: usize) -> Result<()> {
        let Some((id, name, line)) = self.scope().owner.take() else {
            return Err(format!("Line {number}: }} closes no composite state"));
        };
        let scope = self.scopes.pop().expect("a composite's scope");
        if scope.nodes.is_empty() {
            return Err(format!("Line {line}: composite state {name} has no states"));
        }
        let graph = Graph {
            kind: "state diagram",
            flow: scope.flow.unwrap_or(Flow::Down),
            nodes: scope.nodes,
            links: scope.links,
        };
        // Each enclosing box's border and padding take 4 columns. The drawing takes all the
        // rest before its parent is laid out, so composites side by side under a narrow
        // `--max-width` can be refused where narrower drawings would fit.
        let borders = 4 * self.scopes.len();
        let inner = self
            .max_width
            .map(|width| width.saturating_sub(borders).max(1));
        let frame = layout_fitted(&graph, inner).map_err(|err| match self.max_width {
            Some(width) => {
                format!("Line {line}: composite state {name} cannot fit within {width} columns")
            }
            None => format!("Line {line}: composite state {name}: {err}"),
        })?;
        self.scope().nodes[id].body = frame.text().lines().map(str::to_owned).collect();
        Ok(())
    }

    fn endpoint(&mut self, number: usize, raw: &str, start_side: bool) -> Result<usize> {
        let name = raw.trim();
        if name == "[*]" {
            let key = if start_side { "[*]" } else { "[*] end" };
            return self.node(number, key, "(*)");
        }
        if !valid_id(name) {
            return Err(format!(
                "Line {number}: a state is named with ASCII letters, digits and _, or [*], not '{name}'"
            ));
        }
        self.node(number, name, name)
    }

    fn statement(&mut self, number: usize, stmt: &str) -> Result<()> {
        if stmt == "}" {
            return self.close(number);
        }
        if let Some(rest) = keyword(stmt, "note") {
            for (side, before) in [("left", true), ("right", false)] {
                if let Some(rest) = keyword(rest, side).and_then(|of| keyword(of, "of")) {
                    return self.open_note(number, before, rest);
                }
            }
        }
        let first = stmt.split_whitespace().next().unwrap_or_default();
        if matches!(first, "classDef" | "class" | "style") {
            return Ok(());
        }
        if first == "direction" {
            self.scope().flow = Some(direction_statement(number, stmt)?);
            return Ok(());
        }
        if let Some((left, right)) = stmt.split_once("-->")
            && !(first == "state" && left.contains(['{', '"']))
        {
            return self.transition(number, left, right);
        }
        if stmt.starts_with("--") && self.scopes.len() > 1 {
            return Err(format!(
                "Line {number}: concurrent regions (--) in a composite state are not supported"
            ));
        }
        if first == "state" {
            return self.state_decl(number, stmt[5..].trim());
        }
        if let Some((name, desc)) = stmt.split_once(':')
            && !name.trim().contains(char::is_whitespace)
        {
            let name = name.trim();
            if !valid_id(name) {
                return Err(format!(
                    "Line {number}: a state is named with ASCII letters, digits and _, not '{name}'"
                ));
            }
            let desc = decode(number, desc.trim())?;
            let id = self.node(number, name, name)?;
            self.plain(number, id, name)?;
            if !desc.is_empty() {
                count_entry(&mut self.entries, number, "a state diagram", "descriptions")?;
                let node = &mut self.scope().nodes[id];
                if node.sections.len() == 1 {
                    node.sections.push(vec![desc]);
                } else {
                    node.sections[1].push(desc);
                }
            }
            return Ok(());
        }
        if valid_id(stmt) {
            self.node(number, stmt, stmt)?;
            return Ok(());
        }
        Err(format!(
            "Line {number}: '{stmt}' is not a state diagram statement this reads"
        ))
    }

    fn state_decl(&mut self, number: usize, rest: &str) -> Result<()> {
        let (rest, composite) = match rest.strip_suffix('{') {
            Some(name) => (name.trim_end(), true),
            None => (rest, false),
        };
        // A brace in a quoted description is text.
        let bare = rest
            .strip_prefix('"')
            .and_then(|quoted| quoted.split_once('"'))
            .map_or(rest, |(_, tail)| tail);
        if bare.contains(['{', '}']) {
            return Err(format!(
                "Line {number}: a composite state opens with 'state Name {{' and closes with '}}' on a later line"
            ));
        }
        let (name, id) = self.state_name(number, rest)?;
        if composite {
            self.open(number, id, name)?;
        }
        Ok(())
    }

    fn state_name<'a>(&mut self, number: usize, rest: &'a str) -> Result<(&'a str, usize)> {
        if let Some(after_quote) = rest.strip_prefix('"') {
            let (label, tail) = after_quote
                .split_once('"')
                .ok_or_else(|| format!("Line {number}: state description quote is not closed"))?;
            let tail = tail.trim();
            let name = tail
                .strip_prefix("as")
                .filter(|s| s.starts_with([' ', '\t']))
                .map(str::trim)
                .ok_or_else(|| {
                    format!("Line {number}: expected 'as <state>' after state description")
                })?;
            if !valid_id(name) {
                return Err(format!(
                    "Line {number}: a state is named with ASCII letters, digits and _, not '{name}'"
                ));
            }
            let decoded = decode(number, label)?;
            let id = self.node(number, name, &decoded)?;
            self.scope().nodes[id].sections[0][0] = decoded;
            return Ok((name, id));
        }
        if !valid_id(rest) {
            return Err(format!(
                "Line {number}: a state is named with ASCII letters, digits and _, not '{rest}'"
            ));
        }
        Ok((rest, self.node(number, rest, rest)?))
    }

    fn transition(&mut self, number: usize, left: &str, right: &str) -> Result<()> {
        let (target, label) = match right.split_once(':') {
            Some((target, label)) => (target, decode(number, label.trim())?),
            None => (right, String::new()),
        };
        let from = self.endpoint(number, left, true)?;
        let to = self.endpoint(number, target, false)?;
        if from == to {
            self.plain(number, from, left.trim())?;
            count_entry(&mut self.entries, number, "a state diagram", "descriptions")?;
            self.scope().nodes[from].add_self_loop(&label);
            return Ok(());
        }
        let link = Edge {
            from,
            to,
            text: if label.is_empty() {
                Vec::new()
            } else {
                vec![label]
            },
            head: Some(EndMark::Arrow),
            tail: None,
            dotted: false,
            length: 1,
            hidden: false,
        };
        self.link(number, link)
    }

    fn finish(mut self) -> Result<Graph> {
        if !self.started {
            return Err("A state diagram starts with stateDiagram-v2 or stateDiagram".into());
        }
        if let Some((note, ..)) = &self.note {
            return Err(note.unclosed());
        }
        self.accessibility.finish()?;
        let top = self.scopes.pop().expect("the top level stays open");
        if let Some((_, name, line)) = top.owner {
            return Err(format!(
                "Line {line}: composite state {name} has no closing }}"
            ));
        }
        if top.nodes.is_empty() {
            return Err("A state diagram needs at least one state".into());
        }
        // Mermaid names each `[*]` `<composite or root>_start` or `_end` and keeps the first node
        // of an id, so a state of that name beside that `[*]` is one state with it.
        if let Some(key) = self
            .homes
            .keys()
            .filter(|key| self.pseudo.contains(*key))
            .min()
        {
            return Err(format!(
                "{key} is the id Mermaid gives a [*] state in this diagram, so Mermaid draws {key} and that [*] as one state; name the state another way"
            ));
        }
        Ok(Graph {
            kind: "state diagram",
            flow: top.flow.unwrap_or(Flow::Down),
            nodes: top.nodes,
            links: top.links,
        })
    }
}
