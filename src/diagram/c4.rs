// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid C4 architecture diagrams (`C4Context`, `C4Container`, `C4Component`, `C4Dynamic`,
//! `C4Deployment`) drawn as compartmented boxes and labelled arrows; see [`c4`].

use std::collections::HashMap;

use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, MAX_NODES, count_entry, count_link, layout_fitted,
};
use super::{clean_quoted_span, parse_title, prepend_title, strip_inline_comment};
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

const BOUNDARIES: &[&str] = &[
    "boundary",
    "enterprise_boundary",
    "system_boundary",
    "container_boundary",
    "deployment_node",
    "node",
    "node_l",
    "node_r",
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
    if !reader.boundaries.is_empty() {
        return Err("Unclosed C4 boundary block".into());
    }
    if reader.nodes.is_empty() {
        return Err("A C4 diagram needs at least one element".into());
    }
    let graph = Graph {
        kind: "C4 diagram",
        flow: Flow::Down,
        nodes: reader.nodes,
        links: reader.links,
    };
    let frame = layout_fitted(&graph, max_width)?;
    prepend_title(frame, reader.title.as_deref(), max_width, "C4 diagram")
}

#[derive(Default)]
struct Reader {
    title: Option<String>,
    ids: HashMap<String, usize>,
    nodes: Vec<BoxNode>,
    links: Vec<Edge>,
    relationships: usize,
    boundaries: Vec<String>,
    entries: usize,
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

fn positional_args(number: usize, raw: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for (part, span) in split_args(number, raw)? {
        if part.starts_with('$') {
            continue;
        }
        out.push(clean_quoted_span(number, &part, span)?);
    }
    Ok(out)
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

fn parse_call(stmt: &str) -> Option<(&str, &str, bool)> {
    let opens = stmt.ends_with('{');
    let body = stmt.strip_suffix('{').unwrap_or(stmt).trim();
    let (name, rest) = body.split_once('(')?;
    let args = rest.strip_suffix(')')?;
    Some((name.trim(), args, opens))
}

fn format_rel_label(base: &str, tech: Option<&String>) -> String {
    match tech.filter(|s| !s.is_empty()) {
        Some(t) => format!("{base} [{t}]"),
        None => base.to_string(),
    }
}

impl Reader {
    fn statement(&mut self, number: usize, raw: &str) -> Result<()> {
        let stmt = strip_inline_comment(raw);
        if stmt == "}" {
            return self
                .boundaries
                .pop()
                .map(|_| ())
                .ok_or_else(|| format!("Line {number}: `}}` closes no C4 boundary"));
        }
        if let Some(rest) = stmt.strip_prefix("title ") {
            self.title = Some(parse_title(number, "C4", rest)?);
            return Ok(());
        }
        let Some((name, args_raw, opens)) = parse_call(stmt) else {
            return Err(format!(
                "Line {number}: `{stmt}` is not a C4 statement this reads"
            ));
        };
        let lower = name.to_ascii_lowercase();
        if opens && !BOUNDARIES.contains(&lower.as_str()) {
            return Err(format!(
                "Line {number}: only a C4 boundary can open a block"
            ));
        }
        if is_style_call(&lower) {
            return Ok(());
        }
        let args = positional_args(number, args_raw)?;
        if BOUNDARIES.contains(&lower.as_str()) {
            return self.add_boundary(number, &args, opens);
        }
        if let Some(kind) = element_kind(&lower) {
            return self.add_element(number, kind, &args);
        }
        if let Some(rel) = rel_direction(&lower) {
            return self.add_relation(number, rel, &args);
        }
        Err(format!("Line {number}: unknown C4 statement `{name}`"))
    }

    fn ensure_node(
        &mut self,
        number: usize,
        alias: &str,
        header: Vec<String>,
        upgrade: bool,
    ) -> Result<usize> {
        if alias.is_empty() {
            return Err(format!("Line {number}: C4 element alias cannot be empty"));
        }
        if let Some(&id) = self.ids.get(alias) {
            if upgrade {
                self.nodes[id].sections[0] = header;
            }
            return Ok(id);
        }
        if self.nodes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: a C4 diagram has at most {MAX_NODES} elements"
            ));
        }
        let id = self.nodes.len();
        self.ids.insert(alias.to_string(), id);
        self.nodes.push(BoxNode {
            sections: vec![header],
            self_loop: None,
            body: Vec::new(),
        });
        Ok(id)
    }

    fn add_boundary(&mut self, number: usize, args: &[String], opens: bool) -> Result<()> {
        if args.len() < 2 {
            return Err(format!(
                "Line {number}: C4 boundary requires alias and label"
            ));
        }
        super::graph::check_boundary(number, &args[1])?;
        self.ensure_node(
            number,
            &args[0],
            vec!["<<Boundary>>".into(), args[1].clone()],
            true,
        )?;
        if opens {
            self.boundaries.push(args[1].clone());
        }
        Ok(())
    }

    fn add_element(&mut self, number: usize, kind: &str, args: &[String]) -> Result<()> {
        if args.len() < 2 {
            return Err(format!("Line {number}: C4 {kind} requires alias and label"));
        }
        let mut header = vec![format!("<<{kind}>>"), args[1].clone()];
        if let Some(scope) = self.boundaries.last() {
            header.push(format!("[{scope}]"));
        }
        let id = self.ensure_node(number, &args[0], header, true)?;
        let details: Vec<String> = args
            .iter()
            .skip(2)
            .filter(|s| !s.is_empty())
            .cloned()
            .collect();
        if !details.is_empty() {
            for _ in &details {
                count_entry(&mut self.entries, number, "a C4 diagram", "detail lines")?;
            }
            self.nodes[id].sections.push(details);
        }
        Ok(())
    }

    fn add_relation(&mut self, number: usize, kind: RelKind, args: &[String]) -> Result<()> {
        let offset = usize::from(kind == RelKind::Indexed);
        if args.len() < offset + 3 {
            return Err(format!(
                "Line {number}: C4 relationship requires source, target and label"
            ));
        }
        count_link(&mut self.relationships, number, "a C4 diagram")?;
        let mut label = format_rel_label(&args[offset + 2], args.get(offset + 3));
        if kind == RelKind::Indexed {
            if args[0].is_empty() {
                return Err(format!("Line {number}: RelIndex requires an index"));
            }
            label = format!("{}. {label}", args[0]);
        }
        let (a, b) = if kind == RelKind::Back {
            (args[offset + 1].as_str(), args[offset].as_str())
        } else {
            (args[offset].as_str(), args[offset + 1].as_str())
        };
        let from = self.ensure_node(number, a, vec![a.to_string()], false)?;
        let to = self.ensure_node(number, b, vec![b.to_string()], false)?;
        if from == to {
            self.nodes[from].add_self_loop(&label);
            return Ok(());
        }
        self.links.push(Edge {
            from,
            to,
            text: (!label.is_empty()).then_some(label).into_iter().collect(),
            head: Some(EndMark::Arrow),
            tail: (kind == RelKind::Bi).then_some(EndMark::Arrow),
            dotted: false,
            length: 1,
            hidden: false,
        });
        Ok(())
    }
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
        assert!(text.contains("[Bank]"));
        assert!(text.contains("Core portal"));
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
        assert!(dyn_text.contains("1. Calls [JSON]"));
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
        let mut reader = Reader::default();
        reader.statement(2, r#"BiRel(a, b, "exchange")"#).unwrap();
        reader.statement(3, r#"Rel(a, b, "request")"#).unwrap();
        assert!(matches!(reader.links[0].tail, Some(EndMark::Arrow)));
        assert!(reader.links[1].tail.is_none());
    }

    #[test]
    fn bounds_empty_fields_during_scanning() {
        let fields = ",".repeat(super::super::graph::MAX_COMPARTMENT_ENTRIES);
        let full = format!("C4Context\nSystem(s,S{fields}last)");
        assert!(c4(&full).unwrap().text().contains("last"));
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
        assert!(c4(&src).unwrap_err().contains("boundary label"));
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
        let loops = format!("C4Context\n{}", "Rel(a, a, \"\")\n".repeat(MAX_LINKS));
        assert!(c4(&loops).is_ok());
        assert!(
            c4(&format!("{loops}Rel(a, b, X)"))
                .unwrap_err()
                .contains("links")
        );

        let mut details = String::from("C4Context\n");
        for i in 0..=512 {
            details.push_str(&format!(
                "  System(s{i}, \"S{i}\", \"d1\", \"d2\", \"d3\", \"d4\", \"d5\", \"d6\", \"d7\", \"d8\")\n"
            ));
        }
        assert!(c4(&details).unwrap_err().contains("detail lines"));
    }
}
