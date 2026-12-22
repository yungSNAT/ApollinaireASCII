// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid UML use case diagrams (`usecase-beta` / `usecase`) drawn as actor and use-case boxes
//! with directed associations and `<<include>>`/`<<extend>>` links; see [`usecase`].

use std::collections::HashMap;

use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, MAX_LINKS, MAX_NODES, direction_statement, layout_fitted,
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
    usecase_fitted(source, None)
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
    ids: HashMap<String, usize>,
    nodes: Vec<BoxNode>,
    links: Vec<Edge>,
    boundaries: Vec<String>,
}

fn strip_suffixes(text: &str) -> (&str, Option<String>) {
    let no_class = text.split_once(":::").map_or(text, |(a, _)| a).trim();
    let (before_stereo, stereo) = if let Some((a, rest)) = no_class.split_once("<<")
        && let Some((s, _)) = rest.split_once(">>")
    {
        (a.trim(), Some(s.trim().to_string()))
    } else {
        (no_class, None)
    };
    let clean = before_stereo
        .split_once("@{")
        .map_or(before_stereo, |(a, _)| a)
        .trim();
    (clean, stereo)
}

fn parse_id_and_label(number: usize, text: &str) -> Result<(String, String)> {
    let trimmed = text.trim();
    if trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .is_some()
    {
        let label = clean_quoted(number, trimmed)?;
        let id: String = label
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        return Ok((id, label));
    }
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some((id_raw, rest)) = trimmed.split_once(open)
            && let Some(inner) = rest.strip_suffix(close)
        {
            let id = id_raw.trim().to_string();
            let raw_lbl = inner.trim().trim_matches('`');
            let label = clean_quoted(number, raw_lbl)?;
            return Ok((id, label));
        }
    }
    let id = trimmed.to_string();
    Ok((id.clone(), id))
}

fn split_top_level<'a>(text: &'a str, needle: &str) -> Option<(&'a str, &'a str)> {
    let bytes = text.as_bytes();
    let mut in_quote = false;
    let mut depth = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'"' => in_quote = !in_quote,
            b'(' | b'[' if !in_quote => depth += 1,
            b')' | b']' if !in_quote => depth = depth.saturating_sub(1),
            _ if !in_quote && depth == 0 && bytes[i..].starts_with(needle.as_bytes()) => {
                return Some((&text[..i], &text[i + needle.len()..]));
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
            self.boundaries.push(title);
            return Ok(());
        }
        if let Some(rest) = stmt.strip_prefix("actor ") {
            let (clean, stereo) = strip_suffixes(rest);
            let (id, label) = parse_id_and_label(number, clean)?;
            let tag = stereo.unwrap_or_else(|| "actor".into());
            self.upsert_node(number, &id, &label, Some(&tag))?;
            return Ok(());
        }
        if self.try_edge(number, stmt)? {
            return Ok(());
        }
        let (clean, stereo) = strip_suffixes(stmt);
        let (id, label) = parse_id_and_label(number, clean)?;
        if id.contains(char::is_whitespace) {
            return Err(format!(
                "Line {number}: `{stmt}` is not a usecase statement this reads"
            ));
        }
        self.upsert_node(number, &id, &label, stereo.as_deref())?;
        Ok(())
    }

    fn upsert_node(
        &mut self,
        number: usize,
        id: &str,
        label: &str,
        stereo: Option<&str>,
    ) -> Result<usize> {
        if id.is_empty() || label.is_empty() {
            return Err(format!("Line {number}: usecase node name cannot be empty"));
        }
        let mut header = Vec::new();
        if let Some(tag) = stereo {
            header.push(format!("<<{tag}>>"));
        }
        header.push(label.to_string());
        if let Some(boundary) = self.boundaries.last() {
            header.push(format!("[{boundary}]"));
        }
        if let Some(&idx) = self.ids.get(id) {
            self.nodes[idx].sections[0] = header;
            return Ok(idx);
        }
        if self.nodes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: a usecase diagram has at most {MAX_NODES} nodes"
            ));
        }
        let idx = self.nodes.len();
        self.ids.insert(id.to_string(), idx);
        self.nodes.push(BoxNode {
            sections: vec![header],
            self_loop: None,
            body: Vec::new(),
        });
        Ok(idx)
    }

    fn ensure_ref(&mut self, number: usize, raw: &str) -> Result<usize> {
        let (id, label) = parse_id_and_label(number, raw)?;
        if let Some(&idx) = self.ids.get(&id) {
            return Ok(idx);
        }
        self.upsert_node(number, &id, &label, None)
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
            let mut words = rhs
                .strip_prefix(':')
                .into_iter()
                .flat_map(str::split_whitespace);
            let (target, label) = match (words.next(), words.next()) {
                (Some(kind), Some(target)) => (target, Some(format!("<<{kind}>>"))),
                _ => split_colon_label(number, rhs)?,
            };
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
        let from = self.ensure_ref(number, a)?;
        let to = self.ensure_ref(number, b)?;
        let text: Vec<String> = label.filter(|s| !s.is_empty()).into_iter().collect();
        if from == to {
            self.nodes[from].add_self_loop(text.first().map_or("", String::as_str));
            return Ok(());
        }
        if self.links.len() == MAX_LINKS {
            return Err(format!(
                "Line {number}: a usecase diagram has at most {MAX_LINKS} links"
            ));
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

fn split_colon_label(number: usize, rhs: &str) -> Result<(&str, Option<String>)> {
    match rhs.split_once(':') {
        Some((target, label)) => Ok((target.trim(), Some(clean_quoted(number, label.trim())?))),
        None => Ok((rhs, None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn quoted_arrows_and_brackets_do_not_change_the_edge() {
        for left in [r#""A --> B""#, r#"A(") --> label")"#, r#"A["("]"#] {
            let stmt = format!("{left} --> C");
            assert_eq!(split_top_level(&stmt, " --> "), Some((left, "C")));
        }
        assert_eq!(
            strip_inline_comment(r#"A("a \" %% b") %% comment"#),
            r#"A("a \" %% b")"#
        );
        assert_eq!(strip_inline_comment("A '50%%' %% gone"), "A '50%%'");
    }

    #[test]
    fn renders_actors_boundaries_use_cases_and_include_edges() {
        let src = "\
usecase-beta
  %% storefront
  direction LR
  Customer --> Browse
  actor Customer(\"Customer\")@{ type: hollow } %% primary actor
  actor Agent(\"Support\") <<Staff>>:::team
  systemBoundary Storefront[\"Online Store\"]@{ type: package }
    Browse(\"Browse catalogue\"):::team
    Checkout[Place order] <<Core>>
    Login(Two--step)
    Verify[Multi--factor]
  end
  \"Reset--password\"
  \"Reset--password\" --> Checkout
  StepA(Start) --> StepB[Finish]
  StepB[Finish] --> StepB : retry
  Customer -- opens --> Checkout
  Checkout ..> : include Browse
  Agent <-- Checkout : assists
  classDef team stroke:#333
  note for Customer \"Main user\"
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        assert!(text.contains("<<actor>>"));
        assert!(text.contains("Customer"));
        assert!(!text.contains("primary actor"));
        assert!(!text.contains("@{") && !text.contains("hollow"));
        assert!(!text.contains(":::"));
        assert!(text.contains("<<Staff>>") && text.contains("<<Core>>"));
        assert!(text.contains("[Online Store]"));
        assert!(text.contains("Browse catalogue"));
        assert!(text.contains("Place order"));
        assert!(text.contains("Two--step") && text.contains("Multi--factor"));
        assert_eq!(text.matches("Reset--password").count(), 1);
        assert!(text.contains("Start") && text.contains("Finish") && text.contains("retry"));
        assert!(text.contains("opens"));
        assert!(text.contains("<<include>>"));
        assert!(text.contains("assists"));
    }

    #[test]
    fn supports_usecase_alias_direction_dashes_reverse_and_max_width() {
        let dotted = mermaid_with_max_width(
            "usecase\n  actor User\n  Login(\"Sign in\")\n  User ..> Login : auth",
            26,
        )
        .unwrap();
        let dotted_text = dotted.text();
        assert!(dotted.width() <= 26);
        assert!(dotted_text.contains("Sign in") && dotted_text.contains("auth"));
        assert!(dotted_text.contains(':'));

        let solid =
            usecase("usecase-beta\n  actor User\n  Login(\"Sign in\")\n  User --> Login").unwrap();
        let solid_text = solid.text();
        assert!(!solid_text.contains(':') && !solid_text.contains('.'));
        assert!(solid_text.contains('v'));

        let plain = usecase("usecase-beta\n  A(\"Alpha\")\n  B(\"Beta\")\n  A -- B").unwrap();
        assert!(!plain.text().contains('v'));

        let empty_lbl =
            usecase("usecase-beta\n  A(\"Alpha\")\n  B(\"Beta\")\n  A --> B : \"\"").unwrap();
        let with_lbl =
            usecase("usecase-beta\n  A(\"Alpha\")\n  B(\"Beta\")\n  A --> B : go").unwrap();
        assert!(empty_lbl.height() < with_lbl.height());

        let lr = usecase("usecase-beta\n  direction LR\n  A(\"Alpha\")\n  B(\"Beta\")\n  A --> B")
            .unwrap();
        let td = usecase("usecase-beta\n  A(\"Alpha\")\n  B(\"Beta\")\n  A --> B").unwrap();
        assert!(lr.width() > td.width());

        for op in ["<--", "<|--"] {
            let rev = usecase(&format!(
                "usecase-beta\n  A(\"Alpha\")\n  B(\"Beta\")\n  A {op} B"
            ))
            .unwrap();
            let rev_text = rev.text();
            assert!(rev_text.find("Beta").unwrap() < rev_text.find("Alpha").unwrap());
        }
    }

    #[test]
    fn rejects_invalid_usecase_statements_and_limits() {
        for bad in [
            "flowchart LR\n  A-->B",
            "usecase-beta\n",
            "usecase-beta\n  end",
            "usecase-beta\n  systemBoundary \"\"",
            "usecase-beta\n  systemBoundary Store\n    A(\"A\")",
            "usecase-beta\n  actor \"\"",
            "usecase-beta\n  \"\"",
            "usecase-beta\n  actor A(\"\")",
            "usecase-beta\n  actor (\"Label\")",
            "usecase-beta\n  not a valid statement",
        ] {
            assert!(usecase(bad).is_err(), "{bad:?}");
        }
        let mut many = String::from("usecase-beta\n");
        for i in 0..=MAX_NODES {
            many.push_str(&format!("  U{i}(\"Case {i}\")\n"));
        }
        assert!(usecase(&many).unwrap_err().contains("nodes"));

        let mut links = String::from("usecase-beta\n  A(\"A\")\n  B(\"B\")\n");
        for _ in 0..=MAX_LINKS {
            links.push_str("  A --> B\n");
        }
        assert!(usecase(&links).unwrap_err().contains("links"));
    }
}
