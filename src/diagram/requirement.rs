// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid requirement diagrams (`requirementDiagram`) drawn as compartmented SysML requirement
//! and element boxes with typed relationship arrows; see [`requirement_diagram`].

use std::collections::HashMap;

use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, MAX_LINKS, MAX_NODES, count_entry, direction_statement,
    layout_fitted,
};
use super::{decode_marked, hold_codes, split_statements, timeline, unquoted};
use crate::{Frame, MAX_INPUT_BYTES, Result};

const REQ_TYPES: &[(&str, &str)] = &[
    ("requirement", "requirement"),
    ("functionalrequirement", "functionalRequirement"),
    ("interfacerequirement", "interfaceRequirement"),
    ("performancerequirement", "performanceRequirement"),
    ("physicalrequirement", "physicalRequirement"),
    ("designconstraint", "designConstraint"),
    ("element", "element"),
];

const REL_TYPES: &[(&str, bool)] = &[
    ("contains", false),
    ("copies", true),
    ("derives", false),
    ("satisfies", false),
    ("verifies", false),
    ("refines", true),
    ("traces", true),
];

/// Draw a Mermaid requirement diagram (`requirementDiagram`) in printable ASCII.
///
/// Supports SysML requirement and element blocks (`requirement`, `functionalRequirement`,
/// `interfaceRequirement`, `performanceRequirement`, `physicalRequirement`, `designConstraint`,
/// `element`) and typed relationships (`contains`, `copies`, `derives`, `satisfies`, `verifies`,
/// `refines`, `traces`) with `direction TD|TB|BT|LR|RL`.
///
/// ```
/// use apollinaire_ascii::diagram::requirement_diagram;
/// let chart = requirement_diagram(
///     "requirementDiagram\n\
///      requirement auth {\n  id: 1\n  text: Login required\n}\n\
///      element app {\n  type: service\n}\n\
///      app - satisfies -> auth",
/// )?;
/// assert!(chart.text().contains("auth"));
/// assert!(chart.text().contains("satisfies"));
/// # Ok::<(), String>(())
/// ```
pub fn requirement_diagram(source: &str) -> Result<Frame> {
    super::with_front_title(source, requirement_fitted)
}

pub(super) fn requirement_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    super::characters::named_by_text();
    if source.len() > MAX_INPUT_BYTES {
        return Err("The requirement diagram exceeds the 16 MiB input limit".into());
    }
    let mut reader = Reader::default();
    super::mermaid_lines(source, |number, line| reader.line(number, line))?;
    layout_fitted(&reader.finish()?, max_width)
}

#[derive(Default)]
struct Reader {
    started: bool,
    in_acc_block: Option<usize>,
    flow: Option<Flow>,
    ids: HashMap<String, usize>,
    nodes: Vec<BoxNode>,
    links: Vec<Edge>,
    entries: usize,
    open_block: Option<(usize, usize)>,
}

fn strip_class_suffix(text: &str) -> &str {
    text.split_once(":::")
        .map_or(text, |(before, _)| before)
        .trim()
}

fn canonical_block_kind(word: &str) -> Option<&'static str> {
    let lower = word.to_ascii_lowercase();
    REQ_TYPES
        .iter()
        .find(|&&(k, _)| k == lower)
        .map(|&(_, label)| label)
}

fn parse_rel_kind(word: &str) -> Option<(&'static str, bool)> {
    let lower = word.trim().to_ascii_lowercase();
    REL_TYPES.iter().copied().find(|&(k, _)| k == lower)
}

impl Reader {
    fn line(&mut self, number: usize, raw: &str) -> Result<()> {
        let trimmed = raw.trim();
        if self.in_acc_block.is_some() {
            if trimmed.contains('}') {
                self.in_acc_block = None;
            }
            return Ok(());
        }
        for part in split_statements(raw) {
            let stmt = part.trim();
            if stmt.is_empty() || stmt.starts_with("%%") || stmt.starts_with('#') {
                continue;
            }
            if !self.started {
                let kind = stmt.split("%%").next().unwrap_or_default().trim();
                if !kind.eq_ignore_ascii_case("requirementDiagram") {
                    return Err(format!(
                        "Line {number}: a requirement diagram starts with requirementDiagram"
                    ));
                }
                self.started = true;
                continue;
            }
            if let Some(opens_block) = timeline::accessibility(stmt) {
                if opens_block && !stmt.contains('}') {
                    self.in_acc_block = Some(number);
                }
                continue;
            }
            if let Some((node_id, _)) = self.open_block {
                if let Some(before) = stmt.strip_suffix('}') {
                    let inner = before.trim();
                    if !inner.is_empty() {
                        self.add_field(number, node_id, inner)?;
                    }
                    self.open_block = None;
                } else {
                    self.add_field(number, node_id, stmt)?;
                }
                continue;
            }
            self.statement(number, stmt)?;
        }
        Ok(())
    }

    fn ensure_node(
        &mut self,
        number: usize,
        name: &str,
        stereotype: Option<&str>,
    ) -> Result<usize> {
        let name = strip_class_suffix(name);
        let shown = decode_marked(number, unquoted(name))?;
        // The name as written, as 2 with other marks are 2 names.
        let clean = hold_codes(unquoted(name), &['#', '&'])?;
        if shown.is_empty() {
            return Err(format!(
                "Line {number}: requirement node name cannot be empty"
            ));
        }
        if let Some(&id) = self.ids.get(&clean) {
            if let Some(kind) = stereotype {
                self.nodes[id].sections[0] = vec![format!("<<{kind}>>"), shown];
            }
            return Ok(id);
        }
        if self.nodes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: a requirement diagram has at most {MAX_NODES} nodes"
            ));
        }
        let id = self.nodes.len();
        self.ids.insert(clean, id);
        let header = match stereotype {
            Some(kind) => vec![format!("<<{kind}>>"), shown],
            None => vec![shown],
        };
        self.nodes.push(BoxNode {
            sections: vec![header],
            self_loop: None,
            body: Vec::new(),
        });
        Ok(id)
    }

    fn add_field(&mut self, number: usize, node_id: usize, raw: &str) -> Result<()> {
        let Some((key, value)) = raw.split_once(':') else {
            return Err(format!(
                "Line {number}: expected `field: value` inside requirement block"
            ));
        };
        let key_trim = key.trim().to_ascii_lowercase();
        let canonical = match key_trim.as_str() {
            "id" => "id",
            "text" => "text",
            "risk" => "risk",
            "verifymethod" => "verify",
            "type" => "type",
            "docref" => "docref",
            _ => {
                return Err(format!(
                    "Line {number}: unknown requirement field `{}`",
                    key.trim()
                ));
            }
        };
        let value = decode_marked(number, unquoted(value))?;
        count_entry(&mut self.entries, number, "a requirement diagram", "fields")?;
        let row = format!("{canonical}: {value}");
        if self.nodes[node_id].sections.len() == 1 {
            self.nodes[node_id].sections.push(vec![row]);
        } else {
            self.nodes[node_id].sections[1].push(row);
        }
        Ok(())
    }

    fn statement(&mut self, number: usize, stmt: &str) -> Result<()> {
        if stmt == "}" {
            return Err(format!("Line {number}: `}}` closes no requirement block"));
        }
        let first = stmt.split_whitespace().next().unwrap_or("");
        if matches!(first, "classDef" | "class" | "style") {
            return Ok(());
        }
        if first == "direction" {
            self.flow = Some(direction_statement(number, stmt)?);
            return Ok(());
        }
        if let Some((head, tail)) = stmt.split_once('{') {
            let mut words = head.split_whitespace();
            let kw = words.next().unwrap_or("");
            let Some(kind) = canonical_block_kind(kw) else {
                return Err(format!("Line {number}: unknown requirement type `{kw}`"));
            };
            let rest = head[kw.len()..].trim();
            let id = self.ensure_node(number, rest, Some(kind))?;
            let tail = tail.trim();
            if let Some(inner) = tail.strip_suffix('}') {
                if !inner.trim().is_empty() {
                    self.add_field(number, id, inner)?;
                }
            } else {
                if !tail.is_empty() {
                    self.add_field(number, id, tail)?;
                }
                self.open_block = Some((id, number));
            }
            return Ok(());
        }
        if self.try_relation(number, stmt)? {
            return Ok(());
        }
        if let Some((node, cls)) = stmt.split_once(":::")
            && !node.is_empty()
            && !cls.is_empty()
            && !stmt.contains(char::is_whitespace)
        {
            return Ok(());
        }
        Err(format!(
            "Line {number}: `{stmt}` is not a requirement diagram statement this reads"
        ))
    }

    fn try_relation(&mut self, number: usize, stmt: &str) -> Result<bool> {
        let (src_raw, rel_raw, dst_raw) = if let Some((left, dst)) = stmt.split_once("->") {
            let Some((src, rel)) = left.rsplit_once('-') else {
                return Ok(false);
            };
            (src, rel, dst)
        } else if let Some((dst, right)) = stmt.split_once("<-") {
            let Some((rel, src)) = right.split_once('-') else {
                return Ok(false);
            };
            (src, rel, dst)
        } else {
            return Ok(false);
        };
        let Some((rel_name, dotted)) = parse_rel_kind(rel_raw) else {
            return Err(format!(
                "Line {number}: unknown requirement relationship `{}`",
                rel_raw.trim()
            ));
        };
        let from = self.ensure_node(number, src_raw, None)?;
        let to = self.ensure_node(number, dst_raw, None)?;
        if from == to {
            count_entry(&mut self.entries, number, "a requirement diagram", "fields")?;
            self.nodes[from].add_self_loop(rel_name);
            return Ok(true);
        }
        if self.links.len() == MAX_LINKS {
            return Err(format!(
                "Line {number}: a requirement diagram has at most {MAX_LINKS} relationships"
            ));
        }
        self.links.push(Edge {
            from,
            to,
            text: vec![rel_name.to_owned()],
            head: Some(EndMark::Arrow),
            tail: None,
            dotted,
            length: 1,
            hidden: false,
        });
        Ok(true)
    }

    fn finish(self) -> Result<Graph> {
        if !self.started {
            return Err("A requirement diagram starts with requirementDiagram".into());
        }
        if let Some(line) = self.in_acc_block {
            return Err(format!("Line {line}: accDescr block is not closed"));
        }
        if let Some((_, line)) = self.open_block {
            return Err(format!("Line {line}: requirement block is not closed"));
        }
        if self.nodes.is_empty() {
            return Err("A requirement diagram needs at least one requirement or element".into());
        }
        Ok(Graph {
            kind: "requirement diagram",
            flow: self.flow.unwrap_or(Flow::Down),
            nodes: self.nodes,
            links: self.links,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_requirements_elements_directions_and_relationships() {
        let src = "\
requirementDiagram
  %% SysML example
  # hash comment
  accTitle: Security Spec
  accDescr {
    Multi-line note
  }
  direction LR
  classDef critical fill:#f96
  class auth_svc critical
  style auth_svc fill:#fff
  accDescr { Inline note }
  functionalRequirement \"Login Policy\" {
    id: 1.1
    text: Require MFA
    risk: high
    verifymethod: test
  }
  designConstraint \"Latency\" { text: Under 50ms }
  performanceRequirement \"Throughput\" { id: 1.2 }
  physicalRequirement \"Rack\" { id: 1.3 }
  element auth_svc:::critical { type: service
    docref: docs/auth.md
  }
  auth_svc - satisfies -> \"Login Policy\"
  \"Login Policy\" <- traces - \"Latency\"
  \"Latency\" - contains -> \"Throughput\"
  \"Throughput\" - copies -> \"Rack\"
  auth_svc - verifies -> auth_svc
  auth_svc:::critical
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        for expected in [
            "<<functionalRequirement>>",
            "Login Policy",
            "id: 1.1",
            "text: Require MFA",
            "risk: high",
            "verify: test",
            "<<designConstraint>>",
            "Latency",
            "<<performanceRequirement>>",
            "<<physicalRequirement>>",
            "<<element>>",
            "auth_svc",
            "type: service",
            "docref: docs/auth.md",
            "satisfies",
            "traces",
            "contains",
            "copies",
            "verifies",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        assert!(!text.contains(":::"), "{text}");

        // Direction LR must lay out wider than default TD; dotted vs solid edges must differ.
        let td = requirement_diagram(
            "requirementDiagram\n  requirement A { id: 1 }\n  requirement B { id: 2 }\n  A - satisfies -> B",
        )
        .unwrap();
        let lr = requirement_diagram(
            "requirementDiagram\n  direction LR\n  requirement A { id: 1 }\n  requirement B { id: 2 }\n  A - traces -> B",
        )
        .unwrap();
        let rev = requirement_diagram(
            "requirementDiagram\n  direction LR\n  requirement A { id: 1 }\n  requirement B { id: 2 }\n  A <- traces - B",
        )
        .unwrap();
        assert!(lr.width() > td.width());
        let lr_text = lr.text();
        let rev_t = rev.text();
        let td_text = td.text();
        assert!(lr_text.contains(".traces>"), "{lr_text}");
        assert!(lr_text.find("id: 1") < lr_text.find("id: 2"), "{lr_text}");
        assert!(rev_t.find("id: 2") < rev_t.find("id: 1"), "{rev_t}");
        assert!(!td_text.contains('.'), "{td_text}");

        // Upgrading an implicitly declared node from a relationship preserves the node id.
        let upgrade = requirement_diagram(
            "requirementDiagram\n  app - derives -> req\n  requirement req {\n    id: 2\n  }",
        )
        .unwrap();
        let u = upgrade.text();
        assert!(u.contains("<<requirement>>") && u.contains("id: 2"), "{u}");
    }

    #[test]
    fn fits_within_max_width_and_handles_inline_comments_and_single_line_blocks() {
        let src = "\
requirementDiagram
  accDescr: One-line description
  interfaceRequirement api { id: 3 };; %% trailing comment
  element cli {
    type: bin
    docref: cli.md }
  cli - refines -> api
";
        let fitted = mermaid_with_max_width(src, 32).unwrap();
        let fit_text = fitted.text();
        assert!(fitted.width() <= 32);
        assert!(fit_text.contains("<<interfaceRequirement>>"), "{fit_text}");
        assert!(fit_text.contains("docref: cli.md"), "{fit_text}");
    }

    #[test]
    fn rejects_invalid_or_unclosed_requirement_diagrams() {
        for bad in [
            "",
            "flowchart LR\n  A-->B",
            "requirementDiagram\n",
            "requirementDiagram\n  }",
            "requirementDiagram\n  accDescr {\n  unclosed",
            "requirementDiagram\n  requirement a {\n    id: 1",
            "requirementDiagram\n  requirement a {\n    missing_colon\n  }",
            "requirementDiagram\n  requirement a {\n    bogus: 1\n  }",
            "requirementDiagram\n  bogusType a {}",
            "requirementDiagram\n  requirement \"\" {}",
            "requirementDiagram\n  requirement r {}\n  a - bogus -> b",
            "requirementDiagram\n  requirement r {}\n  a -> b",
            "requirementDiagram\n  requirement r {}\n  a <- b",
            "requirementDiagram\n  requirement r {}\n  a -> b:::cls",
            "requirementDiagram\n  requirement r {}\n  :::cls",
            "requirementDiagram\n  requirement r {}\n  auth_svc:::",
            "requirementDiagram\n  requirement r {}\n  not a valid line",
        ] {
            assert!(requirement_diagram(bad).is_err(), "{bad:?}");
        }
        let mut exact_limit = String::from("requirementDiagram\nrequirement a {}\n");
        exact_limit.push_str(&" ".repeat(MAX_INPUT_BYTES - exact_limit.len()));
        assert!(requirement_diagram(&exact_limit).is_ok());

        let oversized = exact_limit + " ";
        assert!(requirement_diagram(&oversized).is_err());

        let mut too_many_nodes = String::from("requirementDiagram\n");
        for i in 0..=MAX_NODES {
            too_many_nodes.push_str(&format!("requirement n{i} {{}}\n"));
        }
        assert!(requirement_diagram(&too_many_nodes).is_err());

        let mut too_many_links = String::from("requirementDiagram\n");
        for _ in 0..=MAX_LINKS {
            too_many_links.push_str("a - traces -> b\n");
        }
        assert!(requirement_diagram(&too_many_links).is_err());
    }
}
