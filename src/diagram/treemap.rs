// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid treemap diagrams (`treemap-beta` / `treemap`) drawn as nested ASCII boxes with
//! weights and proportional shares; see [`treemap`].

use super::decode;
use crate::{Frame, Result};

const DEFAULT_WIDTH: usize = 80;
const MAX_NESTING: usize = 64;

/// Draw a Mermaid treemap (`treemap-beta` or `treemap`) in printable ASCII.
///
/// Sections contain nested sections or weighted leaves (`"Label": value`), rendered as nested
/// ASCII boxes with each item's weight, share of the total, and a proportional ASCII bar.
///
/// ```
/// use apollinaire_ascii::diagram::treemap;
/// let chart = treemap("treemap-beta\n\"Budget\"\n  \"Eng\": 60\n  \"Ops\": 40")?;
/// assert!(chart.text().contains("Budget"));
/// assert!(chart.text().contains("Eng"));
/// assert!(chart.text().contains("60%"));
/// # Ok::<(), String>(())
/// ```
pub fn treemap(source: &str) -> Result<Frame> {
    super::with_front_title(source, treemap_fitted)
}

pub(super) fn treemap_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut tree = super::IndentTree::<Node>::default();
    super::parse_kind_lines(
        source,
        "treemap",
        &["treemap-beta", "treemap"],
        true,
        |number, indent, trimmed| {
            // Ignore Mermaid classDef / class styling lines.
            if trimmed.starts_with("classDef ") || trimmed.starts_with("class ") {
                return Ok(());
            }
            let (label, value) = parse_entry(number, trimmed)?;
            tree.push(
                indent,
                Node {
                    label,
                    value,
                    children: Vec::new(),
                },
                number,
                "treemap",
                MAX_NESTING,
                |p, c| p.children.push(c),
            )
        },
    )?;
    tree.finish_above(0, |p, c| p.children.push(c));
    if tree.roots.is_empty() {
        return Err("A treemap needs at least one section or leaf".into());
    }
    draw(&tree.roots, max_width)
}

struct Node {
    label: String,
    value: Option<f64>,
    children: Vec<Node>,
}

impl Node {
    fn total(&self) -> f64 {
        if self.children.is_empty() {
            self.value.unwrap_or(0.0)
        } else {
            self.children.iter().map(Node::total).sum()
        }
    }
}

fn parse_entry(number: usize, text: &str) -> Result<(String, Option<f64>)> {
    // Strip optional trailing `:::className`.
    let clean = text.split(":::").next().unwrap_or(text).trim();
    let (raw_label, value) = if let Some(rest) = clean.strip_prefix('"') {
        let Some(end) = rest.find('"') else {
            return Err(format!("Line {number}: unclosed quote in treemap entry"));
        };
        let label = &rest[..end];
        let tail = rest[end + 1..].trim();
        if let Some(num_str) = tail.strip_prefix([':', ',']) {
            (label, Some(parse_weight(number, num_str.trim())?))
        } else {
            (label, None)
        }
    } else if let Some((left, right)) = clean.rsplit_once(':') {
        (left.trim(), Some(parse_weight(number, right.trim())?))
    } else {
        (clean, None)
    };
    let label = decode(number, raw_label.trim())?;
    if label.is_empty() {
        return Err(format!("Line {number}: empty treemap label"));
    }
    Ok((label, value))
}

fn parse_weight(number: usize, raw: &str) -> Result<f64> {
    let v: f64 = raw
        .parse()
        .map_err(|_| format!("Line {number}: invalid treemap weight `{raw}`"))?;
    if !v.is_finite() || v < 0.0 {
        return Err(format!(
            "Line {number}: treemap weight must be non-negative"
        ));
    }
    Ok(v)
}

fn format_num(v: f64) -> String {
    if (v.fract()).abs() < 1e-9 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

fn share_pct(total: f64, grand_total: f64) -> f64 {
    if grand_total > 0.0 {
        (total / grand_total) * 100.0
    } else {
        0.0
    }
}

fn render_node(node: &Node, grand_total: f64, width: usize, out: &mut Vec<String>) {
    let inner = width - 4;
    let total = node.total();
    let pct = share_pct(total, grand_total);
    let title = format!("{} ({}, {:.0}%)", node.label, format_num(total), pct);
    let border = format!("+{}+", "-".repeat(inner + 2));
    out.push(border.clone());
    for part in super::graph::wrap_lines(&title, inner) {
        out.push(format!("| {part:<inner$} |"));
    }
    if node.children.is_empty() {
        let bar_w = inner.saturating_sub(2).min(24);
        if bar_w > 0 {
            let filled = (((pct / 100.0) * bar_w as f64).round() as usize).min(bar_w);
            let bar = format!("[{}{}]", "#".repeat(filled), ".".repeat(bar_w - filled));
            out.push(format!("| {bar:<inner$} |"));
        }
    } else if inner >= 5 {
        for child in &node.children {
            let mut sub = Vec::new();
            render_node(child, grand_total, inner, &mut sub);
            for s in sub {
                out.push(format!("| {s:<inner$} |"));
            }
        }
    } else {
        for child in &node.children {
            render_compact_child(child, grand_total, inner, out);
        }
    }
    out.push(border);
}

fn render_compact_child(node: &Node, grand_total: f64, inner: usize, out: &mut Vec<String>) {
    let total = node.total();
    let pct = share_pct(total, grand_total);
    let line = format!("- {} ({}, {:.0}%)", node.label, format_num(total), pct);
    for part in super::graph::wrap_lines(&line, inner) {
        out.push(format!("| {part:<inner$} |"));
    }
    for child in &node.children {
        render_compact_child(child, grand_total, inner, out);
    }
}

fn draw(roots: &[Node], max_width: Option<usize>) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 5, "treemap")?;
    let width = max_width.map_or(DEFAULT_WIDTH, |_| cap);
    let grand_total: f64 = roots.iter().map(Node::total).sum();
    if !grand_total.is_finite() {
        return Err("The treemap weights overflow finite precision".into());
    }
    let mut lines = Vec::new();
    for (idx, root) in roots.iter().enumerate() {
        if idx > 0 {
            lines.push(String::new());
        }
        render_node(root, grand_total, width, &mut lines);
    }
    super::lines_to_frame(lines, max_width, "treemap")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_nested_treemap_with_weights_and_shares() {
        let src = "\
treemap-beta
%% comment
accTitle: Budget
accDescr {
  Annual split
}
\"Engineering\"
    \"Backend\": 50
    \"Frontend\": 30
\"Operations\"
    \"Infra\": 20:::highlight
classDef highlight fill:#f9f
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        assert!(text.contains("Engineering (80, 80%)"));
        assert!(text.contains("Backend (50, 50%)"));
        assert!(text.contains("[############............]"), "{text}");
        assert!(text.contains("Frontend (30, 30%)"));
        assert!(text.contains("Operations (20, 20%)"));
        assert!(text.contains("Infra (20, 20%)"));
    }

    #[test]
    fn respects_max_width_and_bare_entries() {
        let src = "treemap\nRoot\n  Leaf A: 1.5\n  Leaf B: 1.5";
        let frame = mermaid_with_max_width(src, 30).unwrap();
        assert!(frame.width() <= 30);
        assert!(frame.text().contains("Leaf A (1.5, 50%)"));
    }

    #[test]
    fn rejects_invalid_treemap_inputs() {
        assert!(treemap("flowchart LR\n  A-->B").is_err());
        assert!(treemap("treemap-beta\n").is_err());
        assert!(treemap("treemap-beta\n\"Unclosed").is_err());
        assert!(treemap("treemap-beta\n\"Bad\": -5").is_err());
        assert!(treemap("treemap-beta\n  : 10").is_err());
        assert!(
            treemap("treemap-beta\n  \"Zero\": 0")
                .unwrap()
                .text()
                .contains("0%")
        );
        assert!(treemap("treemap-beta\n\"Bad\": nope").is_err());
        assert!(treemap("treemap-beta\naccDescr {\n\"A\": 1").is_err());
        assert!(treemap("treemap-beta\n\"A\": 1e308\n\"B\": 1e308").is_err());
        let mut deep = String::from("treemap-beta\n");
        for i in 0..70 {
            deep.push_str(&format!("{}\"L{i}\"\n", "  ".repeat(i)));
        }
        assert!(treemap(&deep).is_err());
    }
}
