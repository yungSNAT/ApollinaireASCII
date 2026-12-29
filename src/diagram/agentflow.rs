// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Agentflow diagrams (`agentflow` / `agentflow-beta`) drawn as typed agent/tool/task
//! boxes with nested `flow` containers, `connector` nodes, `@{ ... }` metadata and sequence,
//! reference (`-.-`) and failure (`--x`) arrows; see [`agentflow`].

use std::collections::{HashMap, HashSet};

use super::graph::{BoxNode, Flow, Graph, MAX_NODES, direction_statement, layout_fitted};
use super::lane_syntax::{
    Links, ParsedLink, find_data_end, is_style_stmt, parse_edge_chain, parse_flow_header_lines,
    parse_node_expr, resolve_fan, split_label_lines, split_top_level,
};
use super::{clean_quoted, split_unquoted};
use crate::{Frame, Result};

/// How deep flows nest.
const MAX_NESTING: usize = 64;

/// Draw a Mermaid Agentflow diagram (`agentflow` or `agentflow-beta`) in printable ASCII.
///
/// ```
/// use apollinaire_ascii::diagram::agentflow;
/// let chart = agentflow(concat!(
///     "agentflow TB\n  flow review[\"Review Agent\"]\n",
///     "    diff[\"Analyse diff\"]@{ shape: task }\n",
///     "    lint[\"run_linter\"]@{ shape: tool }\n",
///     "    diff --> lint\n  end",
/// ))?;
/// assert!(chart.text().contains("<<task>>"));
/// assert!(chart.text().contains("<<tool>>"));
/// # Ok::<(), String>(())
/// ```
pub fn agentflow(source: &str) -> Result<Frame> {
    super::with_front_title(source, agentflow_fitted)
}

pub(super) fn agentflow_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut reader = Reader::default();
    let header_flow = parse_flow_header_lines(
        source,
        "agentflow diagram",
        &["agentflow", "agentflow-beta"],
        |number, stmt| reader.statement(number, stmt),
    )?;
    if reader.meta_depth > 0 {
        return Err(format!(
            "The `@{{ ... }}` opened on line {} is not closed",
            reader.meta_line
        ));
    }
    if let Some((line, _)) = reader.containers.last() {
        return Err(format!(
            "The `flow` or `global` block opened on line {line} is not closed"
        ));
    }
    if reader.nodes.is_empty() {
        return Err("An agentflow diagram needs at least one node".into());
    }
    reader.collapse();
    for (node, meta) in reader.nodes.iter_mut().zip(reader.meta) {
        node.sections.push(meta.into_header(&reader.flows));
    }
    let graph = Graph {
        kind: "agentflow diagram",
        flow: reader.flow.unwrap_or(header_flow),
        nodes: reader.nodes,
        links: reader.links.edges,
    };
    layout_fitted(&graph, max_width)
}

#[derive(Clone)]
enum Container {
    Global,
    Flow(String),
}

/// A flow's label and the flow it is in.
struct FlowBlock {
    label: String,
    parent: Option<String>,
}

/// The flow `id` and those it is in, from the innermost.
fn enclosing<'a>(
    flows: &'a HashMap<String, FlowBlock>,
    id: &'a str,
) -> impl Iterator<Item = (&'a str, &'a FlowBlock)> {
    let find = |id: &'a str| flows.get(id).map(|flow| (id, flow));
    std::iter::successors(find(id), move |(_, flow)| find(flow.parent.as_deref()?))
        .take(MAX_NESTING)
}

struct NodeMeta {
    shape: Option<String>,
    container: Option<Container>,
    label: Vec<String>,
    collapsed: bool,
}

impl NodeMeta {
    fn update(
        &mut self,
        container: Option<&Container>,
        label: Option<Vec<String>>,
        shape: Option<&str>,
        standalone: bool,
    ) {
        // A declaration takes precedence over an earlier link in another flow.
        match (&self.container, container) {
            (None, _) | (_, Some(Container::Global)) => self.container = container.cloned(),
            (Some(Container::Flow(_)), Some(_))
                if standalone || label.is_some() || shape.is_some() =>
            {
                self.container = container.cloned();
            }
            _ => {}
        }
        if let Some(lines) = label {
            self.label = lines;
        }
        if let Some(shape) = shape {
            self.shape = Some(shape.to_string());
        }
    }

    fn into_header(self, flows: &HashMap<String, FlowBlock>) -> Vec<String> {
        let mut header = Vec::new();
        if let Some(shape) = &self.shape {
            header.push(format!("<<{shape}>>"));
        }
        header.extend(self.label);
        if let Some(Container::Flow(id)) = self.container {
            let mut labels: Vec<&str> = enclosing(flows, &id)
                .map(|(_, flow)| flow.label.as_str())
                .collect();
            labels.reverse();
            header.push(format!("[{}]", labels.join(" / ")));
        }
        if self.collapsed {
            header.push("[collapsed]".to_string());
        }
        header
    }
}

#[derive(Default)]
struct Reader {
    flow: Option<Flow>,
    ids: HashMap<String, usize>,
    meta: Vec<NodeMeta>,
    nodes: Vec<BoxNode>,
    links: Links,
    /// The blocks open here, each with its line.
    containers: Vec<(usize, Container)>,
    flows: HashMap<String, FlowBlock>,
    /// The flows that hold something.
    filled: HashSet<String>,
    last_id: Option<String>,
    meta_buf: String,
    meta_depth: usize,
    meta_line: usize,
}

fn meta_value<'a>(body: &'a str, key: &str) -> Option<&'a str> {
    for seg in split_top_level(body, b",\n") {
        if let Some((k, val)) = seg.split_once(':')
            && k.trim() == key
        {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn metadata_line<'a>(number: usize, text: &'a str, depth: &mut usize) -> Result<&'a str> {
    let Some(end) = find_data_end(text, depth) else {
        return Ok(text);
    };
    if !text[end + 1..].trim().is_empty() {
        return Err(format!("Line {number}: unexpected text after metadata"));
    }
    Ok(&text[..end])
}

fn split_inline_meta(number: usize, expr: &str) -> Result<(&str, Option<&str>)> {
    let Some((head, rest)) = split_unquoted(expr, "@{") else {
        return Ok((expr, None));
    };
    let mut depth = 1;
    let body = metadata_line(number, rest, &mut depth)?;
    if depth != 0 {
        return Err(format!("Line {number}: unclosed metadata"));
    }
    Ok((head.trim(), Some(body)))
}

impl Reader {
    fn statement(&mut self, number: usize, stmt: &str) -> Result<()> {
        if self.meta_depth > 0 {
            return self.continue_meta(number, stmt);
        }
        if let Some((head, tail)) = split_unquoted(stmt, "@{") {
            let mut depth = 1;
            if find_data_end(tail, &mut depth).is_none() {
                self.last_id = None;
                self.dispatch_stmt(number, head.trim())?;
                self.meta_buf = tail.to_string();
                self.meta_depth = depth;
                self.meta_line = number;
                return Ok(());
            }
        }
        self.dispatch_stmt(number, stmt)
    }

    fn dispatch_stmt(&mut self, number: usize, stmt: &str) -> Result<()> {
        if stmt == "end" {
            let (_, block) = self
                .containers
                .pop()
                .ok_or_else(|| format!("Line {number}: `end` closes no flow or global block"))?;
            // A flow that holds nothing is a box of its own.
            if let Container::Flow(id) = block
                && !self.filled.contains(&id)
            {
                self.ensure_node(number, &id, None, Some("flow"), false)?;
            }
            return Ok(());
        }
        if stmt == "global" {
            self.containers.push((number, Container::Global));
            return Ok(());
        }
        let first = stmt.split_whitespace().next().unwrap_or("");
        if is_style_stmt(first) {
            return Ok(());
        }
        if first == "direction" {
            self.flow = Some(direction_statement(number, stmt)?);
            return Ok(());
        }
        if first == "flow" {
            return self.open_flow(number, stmt[first.len()..].trim());
        }
        if first == "connector" {
            self.upsert_node_part(number, stmt[first.len()..].trim(), Some("connector"), true)?;
            return Ok(());
        }
        if let Some(hops) = parse_edge_chain(number, stmt)? {
            return self.add_hops(number, hops);
        }
        self.upsert_node_part(number, stmt, None, true)?;
        Ok(())
    }

    fn continue_meta(&mut self, number: usize, stmt: &str) -> Result<()> {
        let line = metadata_line(number, stmt, &mut self.meta_depth)?;
        self.meta_buf.push('\n');
        self.meta_buf.push_str(line);
        if self.meta_depth == 0 {
            let id = self
                .last_id
                .take()
                .ok_or_else(|| format!("Line {number}: metadata needs a node or flow"))?;
            let body = std::mem::take(&mut self.meta_buf);
            self.apply_meta(number, &id, &body)?;
        }
        Ok(())
    }

    fn open_flow(&mut self, number: usize, rest: &str) -> Result<()> {
        let (head, inline_meta) = split_inline_meta(number, rest)?;
        let (id, label_lines) = parse_node_expr(number, head)?;
        let label = label_lines.map_or_else(|| id.clone(), |v| v.join(" / "));
        super::graph::check_boundary(number, &id)?;
        super::graph::check_boundary(number, &label)?;
        let outer = self.containers.last().map(|(_, block)| block.clone());
        let outer = outer.unwrap_or(Container::Global);
        if let Some(&idx) = self.ids.get(&id) {
            let meta = &mut self.meta[idx];
            meta.update(Some(&outer), Some(vec![label.clone()]), Some("flow"), true);
        }
        let parent = match outer {
            Container::Flow(parent) => Some(parent),
            Container::Global => None,
        };
        self.filled.extend(parent.clone());
        if self.containers.len() == MAX_NESTING {
            return Err(format!(
                "Line {number}: flows nest at most {MAX_NESTING} deep"
            ));
        }
        self.flows.insert(id.clone(), FlowBlock { label, parent });
        self.containers.push((number, Container::Flow(id.clone())));
        self.last_id = Some(id.clone());
        if let Some(body) = inline_meta {
            self.apply_meta(number, &id, body)?;
        }
        Ok(())
    }

    fn upsert_node_part(
        &mut self,
        number: usize,
        raw: &str,
        forced_shape: Option<&str>,
        standalone: bool,
    ) -> Result<usize> {
        let (expr, inline_meta) = split_inline_meta(number, raw)?;
        let (id, label_lines) = parse_node_expr(number, expr)?;
        let idx = self.ensure_node(number, &id, label_lines, forced_shape, standalone)?;
        if let Some(body) = inline_meta {
            self.apply_meta(number, &id, body)?;
        }
        self.last_id = Some(id);
        Ok(idx)
    }

    fn ensure_node(
        &mut self,
        number: usize,
        id: &str,
        label_lines: Option<Vec<String>>,
        forced_shape: Option<&str>,
        standalone: bool,
    ) -> Result<usize> {
        if let Some(lines) = &label_lines
            && let Some(flow) = self.flows.get_mut(id)
        {
            flow.label = lines.join(" / ");
            super::graph::check_boundary(number, &flow.label)?;
        }
        let within = self.containers.last().map(|(_, block)| block.clone());
        if let Some(Container::Flow(flow)) = &within
            && flow != id
        {
            self.filled.insert(flow.clone());
        }
        if let Some(&idx) = self.ids.get(id) {
            self.meta[idx].update(within.as_ref(), label_lines, forced_shape, standalone);
            return Ok(idx);
        }
        self.add_node(number, id, label_lines, forced_shape)
    }

    fn add_node(
        &mut self,
        number: usize,
        id: &str,
        label_lines: Option<Vec<String>>,
        forced_shape: Option<&str>,
    ) -> Result<usize> {
        if self.nodes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: an agentflow diagram has at most {MAX_NODES} nodes"
            ));
        }
        let (shape, default_label, container) = match self.flows.get(id) {
            Some(flow) => (
                Some("flow".to_string()),
                vec![flow.label.clone()],
                Some(match &flow.parent {
                    Some(parent) => Container::Flow(parent.clone()),
                    None => Container::Global,
                }),
            ),
            None => (
                forced_shape.map(str::to_string),
                vec![id.to_string()],
                self.containers.last().map(|(_, block)| block.clone()),
            ),
        };
        let meta = NodeMeta {
            shape,
            container,
            label: label_lines.unwrap_or(default_label),
            collapsed: false,
        };
        let idx = self.nodes.len();
        self.ids.insert(id.to_string(), idx);
        self.nodes.push(BoxNode {
            sections: Vec::new(),
            self_loop: None,
            body: Vec::new(),
        });
        self.meta.push(meta);
        Ok(idx)
    }

    fn apply_meta(&mut self, number: usize, id: &str, body: &str) -> Result<()> {
        let shape = meta_value(body, "shape")
            .map(|s| clean_quoted(number, s))
            .transpose()?;
        let label = meta_value(body, "label")
            .map(|l| clean_quoted(number, l).and_then(|d| split_label_lines(number, &d)))
            .transpose()?;
        let collapsed = meta_value(body, "view")
            .map(|v| clean_quoted(number, v))
            .transpose()?
            .as_deref()
            == Some("collapsed");
        if shape.is_none() && label.is_none() && !collapsed {
            return Ok(());
        }
        let idx = self.ensure_node(number, id, label, shape.as_deref(), false)?;
        if collapsed {
            self.meta[idx].collapsed = true;
        }
        Ok(())
    }

    /// Draw each collapsed flow as its box alone, with the links to and from what it holds.
    fn collapse(&mut self) {
        let collapsed = |id: &str| {
            let at = self.ids.get(id).copied();
            at.filter(|&at| self.meta[at].collapsed)
        };
        // Each node's box: its own, or that of the outermost collapsed flow it is in.
        let boxes: Vec<usize> = (0..self.nodes.len())
            .map(|at| match &self.meta[at].container {
                Some(Container::Flow(id)) => enclosing(&self.flows, id)
                    .filter_map(|(id, _)| collapsed(id))
                    .last()
                    .unwrap_or(at),
                _ => at,
            })
            .collect();
        let mut kept = 0;
        let places: Vec<usize> = (boxes.iter().enumerate())
            .map(|(at, own)| {
                kept += usize::from(at == *own);
                kept.saturating_sub(1)
            })
            .collect();
        let mut at = 0..;
        self.nodes
            .retain(|_| at.next().is_some_and(|at| boxes[at] == at));
        let mut at = 0..;
        self.meta
            .retain(|_| at.next().is_some_and(|at| boxes[at] == at));
        self.links.edges.retain_mut(|link| {
            let hidden = (boxes[link.from], boxes[link.to]) != (link.from, link.to);
            (link.from, link.to) = (boxes[link.from], boxes[link.to]);
            let inside = hidden && link.from == link.to;
            (link.from, link.to) = (places[link.from], places[link.to]);
            !inside
        });
    }

    fn add_hops(&mut self, number: usize, hops: Vec<ParsedLink>) -> Result<()> {
        for mut hop in hops {
            if hop.cross {
                hop.label = Some(match hop.label {
                    Some(text) => format!("failure ({text})"),
                    None => "failure".into(),
                });
            }
            let lefts = resolve_fan(&hop.lhs, |p| self.upsert_node_part(number, p, None, false))?;
            let rights = resolve_fan(&hop.rhs, |p| self.upsert_node_part(number, p, None, false))?;
            self.links.push_hop(
                number,
                "an agentflow diagram",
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
mod tests;
