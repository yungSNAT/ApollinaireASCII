// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid C4 architecture diagrams (`C4Context`, `C4Container`, `C4Component`, `C4Dynamic`,
//! `C4Deployment`) drawn as compartmented boxes and labelled arrows; see [`c4`].

use std::collections::HashMap;

use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, Group, Groups, MAX_DEPTH, MAX_NODES, count_entry,
    count_link, direction_statement, layout_grouped,
};
use super::{
    clean_quoted_span, decode_span, parse_title, prepend_title, split_breaks, strip_inline_comment,
    unquoted,
};
use crate::{Frame, Result};

const HEADERS: &[&str] = &[
    "C4Context",
    "C4Container",
    "C4Component",
    "C4Dynamic",
    "C4Deployment",
];

const ELEMENTS: &[(&str, &str)] = &[
    ("person", "Person"),
    ("person_ext", "Person Ext"),
    ("system", "System"),
    ("systemdb", "SystemDb"),
    ("systemqueue", "SystemQueue"),
    ("system_ext", "System Ext"),
    ("systemdb_ext", "SystemDb Ext"),
    ("systemqueue_ext", "SystemQueue Ext"),
    ("container", "Container"),
    ("containerdb", "ContainerDb"),
    ("containerqueue", "ContainerQueue"),
    ("container_ext", "Container Ext"),
    ("containerdb_ext", "ContainerDb Ext"),
    ("containerqueue_ext", "ContainerQueue Ext"),
    ("component", "Component"),
    ("componentdb", "ComponentDb"),
    ("componentqueue", "ComponentQueue"),
    ("component_ext", "Component Ext"),
    ("componentdb_ext", "ComponentDb Ext"),
    ("componentqueue_ext", "ComponentQueue Ext"),
];

/// The calls that open a frame, and the type Mermaid writes for one that names none.
const BOUNDARIES: &[(&str, &str)] = &[
    ("boundary", "system"),
    ("enterprise_boundary", "ENTERPRISE"),
    ("system_boundary", "SYSTEM"),
    ("container_boundary", "CONTAINER"),
    ("deployment_node", "node"),
    ("node", "node"),
    ("node_l", "node"),
    ("node_r", "node"),
];

/// Draw a Mermaid C4 diagram (`C4Context`, `C4Container`, `C4Component`, `C4Dynamic` or
/// `C4Deployment`) in printable ASCII.
///
/// ```
/// use apollinaire_ascii::diagram::c4;
/// let chart = c4(
///     "C4Context\n  Person(user, \"User\")\n  System(app, \"Web App\")\n  Rel(user, app, \"Uses\", \"HTTPS\")",
/// )?;
/// assert!(chart.text().contains("Web App"));
/// assert!(chart.text().contains("Uses"));
/// # Ok::<(), String>(())
/// ```
pub fn c4(source: &str) -> Result<Frame> {
    super::with_front_title(source, c4_fitted)
}

pub(super) fn c4_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    super::characters::named_by_text();
    let mut reader = Reader::default();
    super::parse_kind_lines(source, "C4 diagram", HEADERS, true, |number, _, trimmed| {
        reader.statement(number, trimmed)
    })?;
    if let Some((_, line)) = reader.open.last() {
        return Err(format!(
            "The C4 boundary opened on line {line} is not closed"
        ));
    }
    if reader.nodes.is_empty() {
        return Err("A C4 diagram needs at least one element".into());
    }
    let title = reader.title.take();
    let dynamic =
        super::content_lines(source).any(|(_, line)| line.trim_start().starts_with("C4Dynamic"));
    let (graph, groups) = reader.finish(dynamic)?;
    let frame = layout_grouped(&graph, &groups, max_width)?;
    prepend_title(frame, title.as_deref(), max_width, "C4 diagram")
}

#[derive(Default)]
struct Reader {
    title: Option<String>,
    flow: Option<Flow>,
    nodes: Vec<BoxNode>,
    /// The node of each element and of each boundary, by alias.
    elements: HashMap<String, usize>,
    boundaries: HashMap<String, usize>,
    /// The boundary each node is directly inside.
    homes: Vec<Option<usize>>,
    /// The boundaries not closed yet, and the line of each.
    open: Vec<(usize, usize)>,
    /// A boundary whose `{` may be on the next line, and its line.
    waiting: Option<(usize, usize)>,
    flows: HashMap<usize, Flow>,
    relations: Vec<Relation>,
    links: usize,
    entries: usize,
}

struct Relation {
    line: usize,
    from: String,
    to: String,
    text: Vec<String>,
    both: bool,
}

// One alias, one label and at most a diagram's worth of detail fields.
const MAX_COMMAS: usize = super::graph::MAX_COMPARTMENT_ENTRIES + 1;

fn split_args(number: usize, raw: &str) -> Result<Vec<(String, &str)>> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut seg_start = 0;
    let mut in_quote = false;
    let mut escaped = false;
    for (at, ch) in raw.char_indices() {
        if escaped {
            if !matches!(ch, '"' | '\\') {
                cur.push('\\');
            }
            cur.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quote => escaped = true,
            '"' => {
                in_quote = !in_quote;
                cur.push(ch);
            }
            ',' if !in_quote => {
                if args.len() == MAX_COMMAS {
                    return Err(format!("Line {number}: too many C4 arguments"));
                }
                args.push((cur.trim().to_string(), raw[seg_start..at].trim()));
                cur.clear();
                seg_start = at + 1;
            }
            _ => cur.push(ch),
        }
    }
    if in_quote {
        return Err(format!("Line {number}: unclosed quoted C4 argument"));
    }
    if !cur.trim().is_empty() {
        args.push((cur.trim().to_string(), raw[seg_start..].trim()));
    }
    Ok(args)
}

/// The arguments of a call: those written in order, and those written `$name=value`.
struct Args<'a> {
    number: usize,
    placed: Vec<(String, &'a str)>,
    named: Vec<(String, &'a str)>,
}

impl<'a> Args<'a> {
    fn read(number: usize, raw: &'a str) -> Result<Self> {
        let (named, placed) = split_args(number, raw)?
            .into_iter()
            .partition(|(text, _)| text.starts_with('$'));
        Ok(Self {
            number,
            placed,
            named,
        })
    }

    /// The argument called `name`, or the one in place `at`, and the source it is from.
    fn get(&self, at: usize, name: &str) -> Option<(&str, &'a str)> {
        let named = self.named.iter().rev().find_map(|(text, source)| {
            let (key, value) = text[1..].split_once('=')?;
            (key.trim() == name).then_some((value, *source))
        });
        named.or_else(|| {
            let (text, source) = self.placed.get(at)?;
            Some((text, *source))
        })
    }

    fn alias(&self, at: usize, name: &str) -> Result<Option<String>> {
        let Some((text, source)) = self.get(at, name) else {
            return Ok(None);
        };
        clean_quoted_span(self.number, text, source).map(Some)
    }

    /// The lines of an argument, none when it is blank or not given.
    fn lines(&self, at: usize, name: &str) -> Result<Vec<String>> {
        let Some((text, source)) = self.get(at, name) else {
            return Ok(Vec::new());
        };
        let text = unquoted(text);
        if text.trim().is_empty() {
            return Ok(Vec::new());
        }
        split_breaks(self.number, text)?
            .into_iter()
            .map(|line| decode_span(self.number, line.trim(), source))
            .collect()
    }
}

fn element_kind(lower: &str) -> Option<&'static str> {
    ELEMENTS.iter().find(|&&(k, _)| k == lower).map(|&(_, v)| v)
}

fn is_style_call(lower: &str) -> bool {
    matches!(
        lower,
        "updateelementstyle"
            | "updaterelstyle"
            | "updatelayoutconfig"
            | "addelementtag"
            | "addreltag"
    )
}

/// The name and arguments of a call, and what is after it.
fn parse_call(stmt: &str) -> Option<(&str, &str, &str)> {
    let (name, rest) = stmt.split_once('(')?;
    let (mut quoted, mut escaped, mut depth) = (false, false, 0);
    let end = rest.find(|c| {
        match c {
            _ if escaped => {}
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            _ => {}
        }
        escaped = c == '\\' && quoted && !escaped;
        depth < 0
    });
    // An argument whose quotes do not close is refused as it is read.
    let (args, after) = rest.split_at(end.or_else(|| rest.rfind(')'))?);
    Some((name.trim(), args, after[1..].trim()))
}

/// `lines` with `[kind]` after the last, as Mermaid writes a type or a technology.
fn with_kind(mut lines: Vec<String>, kind: &str) -> Vec<String> {
    match lines.last_mut() {
        _ if kind.is_empty() => {}
        Some(last) => last.push_str(&format!(" [{kind}]")),
        None => lines.push(format!("[{kind}]")),
    }
    lines
}

impl Reader {
    fn statement(&mut self, number: usize, raw: &str) -> Result<()> {
        let stmt = strip_inline_comment(raw);
        let waiting = self.waiting.take();
        if stmt == "{"
            && let Some(boundary) = waiting
        {
            self.open.push(boundary);
            return Ok(());
        }
        if stmt == "}" {
            return self
                .open
                .pop()
                .map(|_| ())
                .ok_or_else(|| format!("Line {number}: `}}` closes no C4 boundary"));
        }
        if let Some(rest) = stmt.strip_prefix("title ") {
            self.title = Some(parse_title(number, "C4", rest)?);
            return Ok(());
        }
        if stmt.split_whitespace().next() == Some("direction") {
            let flow = direction_statement(number, stmt)?;
            match self.open.last() {
                Some((boundary, _)) => _ = self.flows.insert(*boundary, flow),
                None => self.flow = Some(flow),
            }
            return Ok(());
        }
        let Some((name, args, after)) = parse_call(stmt) else {
            return Err(format!(
                "Line {number}: `{stmt}` is not a C4 statement this reads"
            ));
        };
        let opens = after == "{";
        if !opens && !after.is_empty() {
            return Err(format!(
                "Line {number}: '{after}' follows a C4 statement; put it on a line of its own"
            ));
        }
        let lower = name.to_ascii_lowercase();
        let boundary = BOUNDARIES.iter().find(|known| known.0 == lower);
        if opens && boundary.is_none() {
            return Err(format!(
                "Line {number}: only a C4 boundary can open a block"
            ));
        }
        if is_style_call(&lower) {
            return Ok(());
        }
        let args = Args::read(number, args)?;
        if let Some((call, kind)) = boundary {
            return self.add_boundary(&args, call, kind, opens);
        }
        if let Some(kind) = element_kind(&lower) {
            return self.add_element(kind, &args);
        }
        if let Some(kind) = rel_direction(&lower) {
            return self.add_relation(kind, &args);
        }
        Err(format!("Line {number}: unknown C4 statement `{name}`"))
    }

    /// Draw node `known`, or a new one, as `node` inside the innermost open boundary.
    fn place(&mut self, number: usize, known: Option<usize>, node: BoxNode) -> Result<usize> {
        if let Some(id) = known {
            self.nodes[id] = node;
            return Ok(id);
        }
        if self.nodes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: a C4 diagram has at most {MAX_NODES} elements"
            ));
        }
        self.nodes.push(node);
        self.homes.push(self.open.last().map(|open| open.0));
        Ok(self.nodes.len() - 1)
    }

    fn add_boundary(&mut self, args: &Args, call: &str, kind: &str, opens: bool) -> Result<()> {
        let number = args.number;
        let (Some(alias), Some(_)) = (args.alias(0, "alias")?, args.get(1, "label")) else {
            return Err(format!(
                "Line {number}: C4 boundary requires alias and label"
            ));
        };
        check_alias(number, &alias)?;
        let node = call.contains("node");
        let mut given = Vec::new();
        if node || call == "boundary" {
            given = args.lines(2, "type")?;
        }
        let given = given.join(" ");
        let kind = if given.is_empty() { kind } else { &given };
        let mut title = with_kind(args.lines(1, "label")?, kind);
        if node {
            title.extend(args.lines(3, "descr")?);
        }
        let known = self.boundaries.get(&alias).copied();
        if self.open.iter().any(|open| Some(open.0) == known) {
            return Err(format!(
                "Line {number}: C4 boundary {alias} is inside itself"
            ));
        }
        let id = self.place(number, known, BoxNode::new(title))?;
        let depth = std::iter::successors(self.homes[id], |home| self.homes[*home]).count();
        if depth == MAX_DEPTH {
            return Err(format!(
                "Line {number}: C4 boundaries nest at most {MAX_DEPTH} deep"
            ));
        }
        self.boundaries.insert(alias, id);
        if opens {
            self.open.push((id, number));
        } else {
            self.waiting = Some((id, number));
        }
        Ok(())
    }

    fn add_element(&mut self, kind: &str, args: &Args) -> Result<()> {
        let number = args.number;
        let (Some(alias), Some(_)) = (args.alias(0, "alias")?, args.get(1, "label")) else {
            return Err(format!("Line {number}: C4 {kind} requires alias and label"));
        };
        check_alias(number, &alias)?;
        let mut header = vec![format!("<<{kind}>>")];
        header.extend(args.lines(1, "label")?);
        let mut details = Vec::new();
        let mut at = 2;
        if kind.starts_with("Co") {
            details = args.lines(2, "techn")?;
            at = 3;
        }
        details.extend(args.lines(at, "descr")?);
        for _ in &details {
            count_entry(&mut self.entries, number, "a C4 diagram", "detail lines")?;
        }
        let mut node = BoxNode::new(header);
        if !details.is_empty() {
            node.sections.push(details);
        }
        let known = self.elements.get(&alias).copied();
        let id = self.place(number, known, node)?;
        self.homes[id] = self.open.last().map(|open| open.0);
        self.elements.insert(alias, id);
        Ok(())
    }

    fn add_relation(&mut self, kind: RelKind, args: &Args) -> Result<()> {
        let number = args.number;
        let at = usize::from(kind == RelKind::Indexed);
        if at == 1 && args.placed.first().is_none_or(|index| index.0.is_empty()) {
            return Err(format!("Line {number}: RelIndex requires an index"));
        }
        let ends = (args.alias(at, "from")?, args.alias(at + 1, "to")?);
        let (Some(from), Some(to), Some(_)) = (ends.0, ends.1, args.get(at + 2, "label")) else {
            return Err(format!(
                "Line {number}: C4 relationship requires source, target and label"
            ));
        };
        check_alias(number, &from)?;
        check_alias(number, &to)?;
        count_link(&mut self.links, number, "a C4 diagram")?;
        let techn = args.lines(at + 3, "techn")?.join(" ");
        let mut text = with_kind(args.lines(at + 2, "label")?, &techn);
        text.extend(args.lines(at + 4, "descr")?);
        let (from, to) = if kind == RelKind::Back {
            (to, from)
        } else {
            (from, to)
        };
        self.relations.push(Relation {
            line: number,
            from,
            to,
            text,
            both: kind == RelKind::Bi,
        });
        Ok(())
    }

    /// The node a relation names: an element, else a boundary, else a box for an alias that no
    /// line declares.
    fn end(&mut self, line: usize, alias: String) -> Result<usize> {
        let known = self.elements.get(&alias).or(self.boundaries.get(&alias));
        if let Some(id) = known {
            return Ok(*id);
        }
        let id = self.place(line, None, BoxNode::new(vec![alias.clone()]))?;
        self.elements.insert(alias, id);
        Ok(id)
    }

    /// The chart to draw. The relations of a `dynamic` one are numbered in order.
    fn finish(mut self, dynamic: bool) -> Result<(Graph, Groups)> {
        let mut links = Vec::new();
        for (at, relation) in std::mem::take(&mut self.relations).into_iter().enumerate() {
            let from = self.end(relation.line, relation.from)?;
            let to = self.end(relation.line, relation.to)?;
            let mut text = relation.text;
            if dynamic {
                match text.first_mut() {
                    Some(first) => first.insert_str(0, &format!("{}: ", at + 1)),
                    None => text.push(format!("{}:", at + 1)),
                }
            }
            if from == to {
                self.nodes[from].add_self_loop(&text.join(" "));
                continue;
            }
            links.push(Edge {
                from,
                to,
                text,
                head: Some(EndMark::Arrow),
                tail: relation.both.then_some(EndMark::Arrow),
                dotted: false,
                length: 1,
                hidden: false,
            });
        }
        let mut groups = Groups::new();
        for (node, home) in self.homes.iter().enumerate() {
            let Some(home) = home else { continue };
            let group = groups.entry(*home).or_insert_with(|| Group {
                flow: self.flows.get(home).copied(),
                members: Vec::new(),
            });
            group.members.push(node);
        }
        let graph = Graph {
            kind: "C4 diagram",
            flow: self.flow.unwrap_or(Flow::Down),
            nodes: self.nodes,
            links,
        };
        Ok((graph, groups))
    }
}

fn check_alias(number: usize, alias: &str) -> Result<()> {
    if alias.is_empty() {
        return Err(format!("Line {number}: C4 element alias cannot be empty"));
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RelKind {
    Forward,
    Bi,
    Back,
    Indexed,
}

fn rel_direction(lower: &str) -> Option<RelKind> {
    match lower {
        "rel" | "rel_u" | "rel_up" | "rel_d" | "rel_down" | "rel_l" | "rel_left" | "rel_r"
        | "rel_right" => Some(RelKind::Forward),
        "birel" => Some(RelKind::Bi),
        "rel_back" => Some(RelKind::Back),
        "relindex" => Some(RelKind::Indexed),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::graph::MAX_LINKS;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_c4_context_boundaries_elements_and_relationships() {
        let src = "\
C4Context
  %% banking context
  title Banking Context
  Rel(user, app, \"Signs in\", \"HTTPS\")
  Boundary(plain, \"Flat\")
  Enterprise_Boundary(b0, \"Bank\") {
    Person(user, \"Bob \\\"%%\\\" B\", \"Uses online, mobile banking\", ) %% trailing comment
    System(app, \"Web App\", \"\", \"Core portal\", $sprite=\"browser\")
    SystemDb_Ext(db, Core\\DB)
  }
  BiRel(app, db, \"Syncs\")
  Rel(app, app, \"Retries\")
  Rel(plain, app, \"Reads\", \"\")
  UpdateElementStyle(user, $bgColor=\"grey\")
  UpdateRelStyle(user, app, $offsetY=\"-10\")
  UpdateLayoutConfig($c4ShapeInRow=\"3\")
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        assert!(text.contains("Banking Context"));
        assert!(text.contains("<<Person>>"));
        assert!(text.contains("Bob \"%%\" B"));
        assert!(text.contains("Uses online, mobile banking"));
        assert!(!text.contains("trailing comment"));
        assert!(!text.contains("$sprite") && !text.contains("browser"));
        assert!(text.contains("+- Bank [ENTERPRISE] -"));
        assert!(!text.contains("Core portal"));
        assert!(text.contains("<<SystemDb Ext>>") && text.contains("Core\\DB"));
        assert!(text.contains("Signs in [HTTPS]"));
        assert!(text.contains("Syncs") && text.contains('^'));
        assert!(text.contains("Retries"));
        assert!(!text.contains("Reads []"));
        let no_detail = c4("C4Context\n  System(s, \"Solo\", \"\")").unwrap();
        assert_eq!(no_detail.height(), 4);
        let unlabelled =
            c4("C4Context\n  System(a, \"A\")\n  System(b, \"B\")\n  Rel(a, b, \"\")").unwrap();
        let labelled =
            c4("C4Context\n  System(a, \"A\")\n  System(b, \"B\")\n  Rel(a, b, \"Calls\")")
                .unwrap();
        assert!(unlabelled.height() < labelled.height());
    }

    #[test]
    fn renders_dynamic_back_deployment_and_respects_max_width() {
        let dyn_src = "\
C4Dynamic
  Container(spa, \"SPA\", \"JS\")
  Component(api, \"API\", \"Rust\")
  RelIndex(1, spa, api, \"Calls\", \"JSON\")
";
        let dyn_frame = c4(dyn_src).unwrap();
        let dyn_text = dyn_frame.text();
        assert!(dyn_text.contains("1: Calls [JSON]"));
        assert!(!dyn_text.contains("api [Calls]") && !dyn_text.contains("| 1 |"));

        let back = c4("C4Context\n  Person(a, \"Alpha\")\n  System(b, \"Beta\")\n  Rel_Back(a, b, \"Notifies\")")
            .unwrap();
        let back_text = back.text();
        assert!(back_text.find("Beta").unwrap() < back_text.find("Alpha").unwrap());

        let dep_src = "\
C4Deployment
  title Very Long Production Deployment Architecture Title
  Deployment_Node(srv, \"Server\", \"Linux\") {
    Container(web, \"Web\")
  }
  Rel_D(web, srv, \"Runs on\")
";
        let dep_frame = mermaid_with_max_width(dep_src, 30).unwrap();
        let dep_text = dep_frame.text();
        assert!(dep_frame.width() <= 30);
        for word in ["Very Long Production", "Deployment Architecture Title"] {
            assert!(dep_text.contains(word), "missing {word:?} in {dep_text}");
        }
    }

    #[test]
    fn only_bidirectional_relations_have_two_arrowheads() {
        let heads = |relation: &str| {
            let source = format!("C4Context\nSystem(a, A)\nSystem(b, B)\n{relation}(a, b, x)");
            let text = c4(&source).unwrap().text();
            (text.matches('v').count(), text.matches('^').count())
        };
        assert_eq!(heads("BiRel"), (1, 1));
        assert_eq!(heads("Rel"), (1, 0));
    }

    #[test]
    fn bounds_empty_fields_during_scanning() {
        let fields = ",".repeat(super::super::graph::MAX_COMPARTMENT_ENTRIES);
        let full = format!("C4Context\nSystem(s,S{fields}last)");
        assert!(c4(&full).is_ok());
        let extra = format!("C4Context\nSystem(s,S{fields},last)");
        assert!(c4(&extra).unwrap_err().contains("too many C4 arguments"));
    }

    #[test]
    fn preserves_paths_alongside_escaped_quotes() {
        assert_eq!(
            split_args(1, r"s, \\server\share, app").unwrap(),
            [
                ("s".to_owned(), "s"),
                (r"\\server\share".to_owned(), r"\\server\share"),
                ("app".to_owned(), "app"),
            ]
        );
        assert_eq!(strip_inline_comment("Bob's %% gone"), "Bob's");
        assert_eq!(strip_inline_comment("A '50%%' %% gone"), "A '50%%'");
        let text = c4(r#"C4Context
            System(s, "Core\DB", "One \\ and \"two\"")
        "#)
        .unwrap()
        .text();
        assert!(text.contains(r"Core\DB"));
        assert!(text.contains(r#"One \ and "two""#));
    }

    #[test]
    fn checks_boundary_width_before_copying_it_into_child_boxes() {
        let name = "x".repeat(crate::MAX_WIDTH);
        assert!(super::super::graph::check_boundary(1, &name).is_ok());
        let src = format!("C4Context\nBoundary(a, \"{name}x\") {{\nPerson(b, Bob)\n}}");
        assert_eq!(
            c4(&src).unwrap().text().matches('x').count(),
            crate::MAX_WIDTH + 1
        );
    }

    #[test]
    fn rejects_invalid_c4_statements_and_limits() {
        for bad in [
            "flowchart LR\n  A-->B",
            "C4Context\n",
            "C4Context\n  title \"\"",
            "C4Context\n  }",
            "C4Context\n  System_Boundary(b, \"B\") {",
            "C4Context\n  Boundary(b)",
            "C4Context\n  Boundary(\"\", \"No alias\")",
            "C4Context\n  Person(p)",
            "C4Context\n  Person(p, \"Pat)",
            "C4Context\n  Person(p, \"Pat\") {",
            "C4Context\n  Person(p, \"Pat\")\n  UpdateLayoutConfig(2) {",
            "C4Context\n  Person(\"\", \"Empty\")",
            "C4Context\n  Rel(a, b)",
            "C4Dynamic\n  RelIndex(1, spa, api)",
            "C4Dynamic\n  RelIndex(, spa, api, Calls)",
            "C4Context\n  UnknownCall(a, b)",
            "C4Context\n  not a call",
        ] {
            assert!(c4(bad).is_err(), "{bad:?}");
        }
        let mut many = String::from("C4Container\n");
        for i in 0..=MAX_NODES {
            many.push_str(&format!("  System(s{i}, \"S{i}\")\n"));
        }
        assert!(c4(&many).unwrap_err().contains("elements"));

        let mut links = String::from("C4Component\n  Component(a, \"A\")\n  Component(b, \"B\")\n");
        for _ in 0..=MAX_LINKS {
            links.push_str("  Rel(a, b, \"x\")\n");
        }
        assert!(c4(&links).unwrap_err().contains("links"));
        let loops = format!(
            "C4Context\nSystem(a, A)\nSystem(b, B)\n{}",
            "Rel(a, a, \"\")\n".repeat(MAX_LINKS)
        );
        assert!(c4(&loops).is_ok());
        assert!(
            c4(&format!("{loops}Rel(a, b, X)"))
                .unwrap_err()
                .contains("links")
        );

        let mut details = String::from("C4Context\n");
        for i in 0..=512 {
            details.push_str(&format!(
                "  System(s{i}, \"S{i}\", \"1<br>2<br>3<br>4<br>5<br>6<br>7<br>8\")\n"
            ));
        }
        assert!(c4(&details).unwrap_err().contains("detail lines"));
    }
}
