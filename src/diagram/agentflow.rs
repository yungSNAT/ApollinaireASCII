// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Agentflow diagrams (`agentflow` / `agentflow-beta`) drawn as typed agent/tool/task
//! boxes with nested `flow` containers, `connector` nodes, `@{ ... }` metadata and sequence,
//! reference (`-.-`) and failure (`--x`) arrows; see [`agentflow`].

use std::collections::HashMap;

use super::graph::{BoxNode, Flow, Graph, MAX_NODES, direction_statement, layout_fitted};
use super::lane_syntax::{
    Links, ParsedLink, find_data_end, is_style_stmt, parse_edge_chain, parse_flow_header_lines,
    parse_node_expr, resolve_fan, split_label_lines, split_top_level,
};
use super::{clean_quoted, split_unquoted};
use crate::{Frame, Result};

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
        return Err("Unclosed `@{ ... }` metadata block in agentflow diagram".into());
    }
    if !reader.containers.is_empty() {
        return Err("Unclosed `flow` or `global` block in agentflow diagram".into());
    }
    if reader.nodes.is_empty() {
        return Err("An agentflow diagram needs at least one node".into());
    }
    for (node, meta) in reader.nodes.iter_mut().zip(reader.meta) {
        node.sections.push(meta.into_header(&reader.flow_labels));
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

    fn into_header(self, flow_labels: &HashMap<String, String>) -> Vec<String> {
        let mut header = Vec::new();
        if let Some(shape) = &self.shape {
            header.push(format!("<<{shape}>>"));
        }
        header.extend(self.label);
        if let Some(Container::Flow(id)) = self.container {
            header.push(format!("[{}]", flow_labels[&id]));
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
    containers: Vec<Container>,
    flow_labels: HashMap<String, String>,
    last_id: Option<String>,
    meta_buf: String,
    meta_depth: usize,
}

fn meta_value(body: &str, key: &str) -> Option<String> {
    for seg in split_top_level(body, b",\n") {
        if let Some((k, val)) = seg.split_once(':')
            && k.trim() == key
        {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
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
                return Ok(());
            }
        }
        self.dispatch_stmt(number, stmt)
    }

    fn dispatch_stmt(&mut self, number: usize, stmt: &str) -> Result<()> {
        if stmt == "end" {
            return self
                .containers
                .pop()
                .map(|_| ())
                .ok_or_else(|| format!("Line {number}: `end` closes no flow or global block"));
        }
        if stmt == "global" {
            self.containers.push(Container::Global);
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
        if let Some(&idx) = self.ids.get(&id) {
            let meta = &mut self.meta[idx];
            meta.update(
                Some(&Container::Global),
                Some(vec![label.clone()]),
                Some("flow"),
                true,
            );
        }
        self.flow_labels.insert(id.clone(), label);
        self.containers.push(Container::Flow(id.clone()));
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
            && let Some(label) = self.flow_labels.get_mut(id)
        {
            *label = lines.join(" / ");
            super::graph::check_boundary(number, label)?;
        }
        if let Some(&idx) = self.ids.get(id) {
            self.meta[idx].update(
                self.containers.last(),
                label_lines,
                forced_shape,
                standalone,
            );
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
        let (shape, default_label, container) = match self.flow_labels.get(id) {
            Some(lbl) => (
                Some("flow".to_string()),
                vec![lbl.clone()],
                Some(Container::Global),
            ),
            None => (
                forced_shape.map(str::to_string),
                vec![id.to_string()],
                self.containers.last().cloned(),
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
            .map(|s| clean_quoted(number, &s))
            .transpose()?;
        let label = meta_value(body, "label")
            .map(|l| clean_quoted(number, &l).and_then(|d| split_label_lines(number, &d)))
            .transpose()?;
        let collapsed = meta_value(body, "view")
            .map(|v| clean_quoted(number, &v))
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
