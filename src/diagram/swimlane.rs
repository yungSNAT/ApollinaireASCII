// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid swimlane diagrams (`swimlane-beta` / `swimlane`) drawn with lane-tagged boxes and
//! cross-lane arrows; see [`swimlane`].

use std::collections::HashMap;

use super::clean_quoted;
use super::graph::{BoxNode, Flow, Graph, MAX_NODES, direction_statement, layout_fitted};
use super::lane_syntax::{
    Links, ParsedLink, is_style_stmt, parse_edge_chain, parse_flow_header_lines, parse_node_expr,
    resolve_fan,
};
use crate::{Frame, Result};

/// Draw a Mermaid swimlane diagram (`swimlane-beta` or `swimlane`) in printable ASCII.
///
/// ```
/// use apollinaire_ascii::diagram::swimlane;
/// let chart = swimlane(concat!(
///     "swimlane-beta LR\n  subgraph Customer\n    Browse[Browse]\n  end\n",
///     "  subgraph Store\n    Ship[Ship]\n  end\n  Browse --> Ship",
/// ))?;
/// assert!(chart.text().contains("[Customer]"));
/// assert!(chart.text().contains("[Store]"));
/// # Ok::<(), String>(())
/// ```
pub fn swimlane(source: &str) -> Result<Frame> {
    super::with_front_title(source, swimlane_fitted)
}

pub(super) fn swimlane_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut reader = Reader::default();
    let header_flow = parse_flow_header_lines(
        source,
        "swimlane diagram",
        &["swimlane-beta", "swimlane"],
        |number, stmt| reader.statement(number, stmt),
    )?;
    if !reader.lanes.is_empty() {
        return Err("Unclosed subgraph lane in swimlane diagram".into());
    }
    if reader.nodes.is_empty() {
        return Err("A swimlane diagram needs at least one node".into());
    }
    let graph = Graph {
        kind: "swimlane diagram",
        flow: reader.flow.unwrap_or(header_flow),
        nodes: reader.nodes,
        links: reader.links.edges,
    };
    layout_fitted(&graph, max_width)
}

#[derive(Default)]
struct Reader {
    flow: Option<Flow>,
    ids: HashMap<String, usize>,
    node_lane: Vec<Option<String>>,
    nodes: Vec<BoxNode>,
    links: Links,
    lanes: Vec<String>,
}

fn parse_subgraph_title(number: usize, rest: &str) -> Result<String> {
    let trimmed = rest.trim();
    if let Some((_, bracket)) = trimmed.split_once('[')
        && let Some(inner) = bracket.strip_suffix(']')
    {
        return clean_quoted(number, inner.trim());
    }
    clean_quoted(number, trimmed)
}

impl Reader {
    fn statement(&mut self, number: usize, stmt: &str) -> Result<()> {
        if stmt == "end" {
            return self
                .lanes
                .pop()
                .map(|_| ())
                .ok_or_else(|| format!("Line {number}: `end` closes no subgraph lane"));
        }
        let first = stmt.split_whitespace().next().unwrap_or("");
        if is_style_stmt(first) {
            return Ok(());
        }
        if first == "direction" {
            self.flow = Some(direction_statement(number, stmt)?);
            return Ok(());
        }
        if first == "subgraph" {
            let title = parse_subgraph_title(number, stmt[first.len()..].trim())?;
            if title.is_empty() {
                return Err(format!("Line {number}: subgraph lane needs a name"));
            }
            self.lanes.push(title);
            return Ok(());
        }
        if let Some(hops) = parse_edge_chain(number, stmt)? {
            return self.add_hops(number, hops);
        }
        self.upsert_expr(number, stmt)?;
        Ok(())
    }

    fn upsert_expr(&mut self, number: usize, expr: &str) -> Result<usize> {
        let (id, label_lines) = parse_node_expr(number, expr)?;
        let lane = (!self.lanes.is_empty()).then(|| self.lanes.join(" / "));
        if let Some(title) = &lane {
            super::graph::check_boundary(number, title)?;
        }
        if let Some(&idx) = self.ids.get(&id) {
            if self.node_lane[idx].is_none()
                && let Some(l) = lane
            {
                self.node_lane[idx] = Some(l.clone());
                self.nodes[idx].sections[0].insert(0, format!("[{l}]"));
            }
            if let Some(lines) = label_lines {
                let mut header = Vec::new();
                if let Some(l) = &self.node_lane[idx] {
                    header.push(format!("[{l}]"));
                }
                header.extend(lines);
                self.nodes[idx].sections[0] = header;
            }
            return Ok(idx);
        }
        if self.nodes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: a swimlane diagram has at most {MAX_NODES} nodes"
            ));
        }
        let mut header = Vec::new();
        if let Some(l) = &lane {
            header.push(format!("[{l}]"));
        }
        header.extend(label_lines.unwrap_or_else(|| vec![id.clone()]));
        let idx = self.nodes.len();
        self.ids.insert(id, idx);
        self.node_lane.push(lane);
        self.nodes.push(BoxNode {
            sections: vec![header],
            self_loop: None,
            body: Vec::new(),
        });
        Ok(idx)
    }

    fn add_hops(&mut self, number: usize, hops: Vec<ParsedLink>) -> Result<()> {
        for hop in hops {
            let lefts = resolve_fan(&hop.lhs, |p| self.upsert_expr(number, p))?;
            let rights = resolve_fan(&hop.rhs, |p| self.upsert_expr(number, p))?;
            self.links.push_hop(
                number,
                "a swimlane diagram",
                &mut self.nodes,
                &lefts,
                &rights,
                &hop,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::graph::MAX_LINKS;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn keeps_cross_endpoint_labels_and_rejects_partial_chains() {
        let text = swimlane("swimlane-beta\nA --x|cancelled| B")
            .unwrap()
            .text();
        assert!(text.contains("cancelled") && !text.contains("failure"));
        for stmt in [
            "A:::hi --> B -->",
            "A:::hi -- unclosed",
            "A:::hi -->|open",
            "A --> B:::hi -> C",
            "A --> B[Done] -> C[Lost]",
            "A:::",
        ] {
            let err = swimlane(&format!("swimlane-beta\n{stmt}")).unwrap_err();
            assert!(err.contains("Line 2"), "{err}");
        }
    }

    #[test]
    fn checks_fan_out_limits_including_self_links() {
        let title = "x".repeat(crate::MAX_WIDTH);
        let src = format!("swimlane-beta\nsubgraph {title}\nsubgraph Team\nA\nend\nend");
        assert!(swimlane(&src).unwrap_err().contains("boundary label"));
        let fans = vec!["A"; 64].join(" & ");
        let src = format!("swimlane-beta\n{fans} --> {fans}");
        assert!(swimlane(&src).is_ok());
        assert!(
            swimlane(&format!("{src}\nA --> A"))
                .unwrap_err()
                .contains("links")
        );
        let label = "x".repeat(crate::MAX_WIDTH);
        let mut links = Links::default();
        let mut nodes = [BoxNode::new(vec!["A".into()])];
        for (s, ok) in [(&label, true), (&format!("{label}x"), false)] {
            let hops = parse_edge_chain(1, &format!("A -->|{s}| A"))
                .unwrap()
                .unwrap();
            assert_eq!(
                links
                    .push_hop(1, "swimlane", &mut nodes, &[0], &[0], &hops[0])
                    .is_ok(),
                ok
            );
        }
    }

    #[test]
    fn renders_swimlanes_with_shapes_nested_lanes_apostrophes_and_labels() {
        let src = "\
swimlane-beta LR
  accTitle: Support flow
  accDescr {
    Cross-lane support process.
  }
  subgraph\tCustomer
    1([User's Start])
    2[R & D <br/> Request]:::hi
  end
  subgraph ops [Operations Team]
    subgraph inner [Triage]
      3{Approved?}
    end
    4((Done))
  end
  1 --> 2 -->|sent| 3
  3 --Yes--> 4; 3 --No--> 2
  3 -.-> 4
  1 --- 2
  4 -->|retry| 4
  classDef hi fill:#fff;
  class 2 hi;
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        assert!(text.contains("[Customer]"));
        assert!(text.contains("User's Start"));
        assert!(text.contains("R & D"));
        assert!(text.contains("Request"));
        assert!(text.contains("[Operations Team / Triage]"));
        assert!(text.contains("Approved?"));
        assert!(text.contains("[Operations Team]"));
        assert!(text.contains("Done"));
        assert!(text.contains("sent"));
        assert!(text.contains("Yes"));
        assert!(text.contains("No"));
        assert!(text.contains("retry"));
        assert!(!text.contains(":::hi"));
    }

    #[test]
    fn supports_swimlane_alias_fan_out_direction_and_first_lane_retention() {
        let src = "\
swimlane
  direction LR
  A --> B & C
  subgraph Lane1
    A[Alpha]
    B
  end
  subgraph Lane2
    B
    C[Gamma]
  end
";
        let lr = mermaid(src).unwrap();
        let td = mermaid(&src.replace("direction LR", "direction TD")).unwrap();
        assert!(lr.width() > td.width());
        let text = lr.text();
        assert!(text.contains("[Lane1]"));
        assert_eq!(text.matches("[Lane2]").count(), 1);
        assert!(text.contains("Alpha"));
        assert!(text.contains("Gamma"));
        let narrow = mermaid_with_max_width(src, 32).unwrap();
        assert!(narrow.width() <= 32);
    }

    #[test]
    fn rejects_invalid_swimlane_inputs_and_limits() {
        for bad in [
            "flowchart LR\n  A-->B",
            "swimlane-beta\n",
            "swimlane-beta LR extra\n  A",
            "swimlane-beta\n  direction BAD\n  A",
            "swimlane-beta\n  end",
            "swimlane-beta\n  subgraph",
            "swimlane-beta\n  subgraph \"\"",
            "swimlane-beta\n  subgraph Open\n  A",
            "swimlane-beta\n  accDescr {\n  unclosed",
            "swimlane-beta\n  bad node name",
        ] {
            assert!(swimlane(bad).is_err(), "{bad:?}");
        }
        let mut many = String::from("swimlane-beta\n");
        for i in 0..=MAX_NODES {
            many.push_str(&format!("  N{i}[Node {i}]\n"));
        }
        assert!(swimlane(&many).unwrap_err().contains("nodes"));

        let mut links = String::from("swimlane-beta\n  A\n  B\n");
        for _ in 0..=MAX_LINKS {
            links.push_str("  A --> B\n");
        }
        assert!(swimlane(&links).unwrap_err().contains("links"));
    }
}
