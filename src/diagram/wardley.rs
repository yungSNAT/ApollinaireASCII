// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Wardley maps (`wardley-beta` / `wardley`) rendered as a 2D ASCII visibility-vs-evolution
//! plot with value-chain dependencies and evolution targets; see [`wardley`].

use std::collections::{HashMap, HashSet};

use super::{clean_quoted, parse_title, split_unquoted, strip_inline_comment};
use crate::{Frame, Result};

const PLOT_W: usize = 48;
const PLOT_H: usize = 13;
const MAX_NODES: usize = 64;
const MAX_LINKS: usize = 256;
const MARKERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// Draw a Mermaid Wardley map (`wardley-beta` or `wardley`) in printable ASCII.
///
/// Plots `anchor` and `component` items by `[visibility, evolution]` (each `0.0..=1.0`) across the
/// 4 evolution stages (`Genesis`, `Custom`, `Product`, `Commodity` or custom `evolution` labels),
/// along with value-chain links (`->`, `+>`, `+<`, `+<>`, `-.->`) and `evolve` movements.
/// Declare a pipeline parent before its block so children inherit its visibility. Without a
/// preceding parent declaration, single-coordinate children use the midpoint (0.50).
///
/// ```
/// use apollinaire_ascii::diagram::wardley;
/// let chart = wardley(
///     "wardley-beta\n  title Tea Shop\n  anchor Customer [0.95, 0.65]\n  component Kettle [0.45, 0.35]\n  Customer -> Kettle\n  evolve Kettle 0.62",
/// )?;
/// assert!(chart.text().contains("Tea Shop"));
/// assert!(chart.text().contains("Kettle"));
/// # Ok::<(), String>(())
/// ```
pub fn wardley(source: &str) -> Result<Frame> {
    super::with_front_title(source, wardley_fitted)
}

pub(super) fn wardley_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    super::characters::named_by_text();
    let mut reader = Reader::new();
    let headers = &["wardley-beta", "wardley"];
    // A component named "title index" can be linked before its declaration.
    let mut names = HashSet::new();
    super::parse_kind_lines(source, "wardley map", headers, true, |number, _, stmt| {
        let stmt = strip_inline_comment(stmt);
        if let Some(rest) = stmt
            .strip_prefix("component ")
            .or_else(|| stmt.strip_prefix("anchor "))
            && parse_link(number, stmt)?.is_none()
            && let Some((raw, _)) = split_unquoted(rest, "[")
        {
            if names.len() == MAX_NODES {
                return Err(format!(
                    "Line {number}: wardley map exceeds {MAX_NODES} components"
                ));
            }
            names.insert(component_name(number, raw)?);
        }
        Ok(())
    })?;
    super::parse_kind_lines(source, "wardley map", headers, true, |number, _, stmt| {
        reader.statement(number, stmt, &names)
    })?;
    if !reader.pipelines.is_empty() {
        return Err("Unclosed pipeline block in wardley map".into());
    }
    if reader.nodes.is_empty() {
        return Err("A wardley map needs at least one anchor or component".into());
    }
    draw(&reader, max_width)
}

struct Node {
    name: String,
    visibility: f64,
    evolution: f64,
    anchor: bool,
    evolve_to: Option<(f64, Option<String>)>,
    pipeline: Option<(f64, f64)>,
}

struct Link {
    from: String,
    arrow: &'static str,
    to: String,
    label: Option<String>,
}

struct Reader {
    title: Option<String>,
    stages: [String; 4],
    nodes: Vec<Node>,
    index: HashMap<String, usize>,
    links: Vec<Link>,
    pipelines: Vec<f64>,
}

fn is_ignored_directive(word: &str) -> bool {
    matches!(
        word,
        "size"
            | "note"
            | "annotation"
            | "annotations"
            | "accelerator"
            | "deaccelerator"
            | "market"
            | "ecosystem"
            | "style"
    )
}

impl Reader {
    fn new() -> Self {
        Self {
            title: None,
            stages: [
                "Genesis".into(),
                "Custom".into(),
                "Product".into(),
                "Commodity".into(),
            ],
            nodes: Vec::new(),
            index: HashMap::new(),
            links: Vec::new(),
            pipelines: Vec::new(),
        }
    }

    fn statement(&mut self, number: usize, raw: &str, names: &HashSet<String>) -> Result<()> {
        let stmt = strip_inline_comment(raw);
        if stmt == "}" {
            return self
                .pipelines
                .pop()
                .map(|_| ())
                .ok_or_else(|| format!("Line {number}: `}}` closes no pipeline block"));
        }
        let link = match parse_link(number, stmt)? {
            Some(link) if names.contains(&link.from) => {
                return self.add_link(number, link);
            }
            other => other,
        };
        if let Some(rest) = stmt.strip_prefix("title ") {
            self.title = Some(parse_title(number, "wardley", rest)?);
            return Ok(());
        }
        if let Some(rest) = stmt.strip_prefix("evolution ") {
            return self.set_stages(number, rest);
        }
        if let Some(rest) = stmt.strip_prefix("anchor ") {
            return self.add_node(number, rest, true);
        }
        if let Some(rest) = stmt.strip_prefix("component ") {
            return self.add_node(number, rest, false);
        }
        if let Some(rest) = stmt.strip_prefix("evolve ") {
            return self.add_evolve(number, rest);
        }
        if let Some(rest) = stmt.strip_prefix("pipeline ") {
            return self.open_pipe(number, rest);
        }
        if let Some(link) = link {
            return self.add_link(number, link);
        }
        if is_ignored_directive(stmt.split_whitespace().next().unwrap_or("")) {
            return Ok(());
        }
        Err(format!(
            "Line {number}: `{stmt}` is not a wardley map statement this reads"
        ))
    }

    fn add_link(&mut self, number: usize, link: Link) -> Result<()> {
        if self.links.len() == MAX_LINKS {
            return Err(format!(
                "Line {number}: wardley map exceeds {MAX_LINKS} links"
            ));
        }
        self.links.push(link);
        Ok(())
    }

    fn set_stages(&mut self, number: usize, mut rest: &str) -> Result<()> {
        let invalid = || format!("Line {number}: evolution requires 4 nonempty stage names");
        for stage in &mut self.stages[..3] {
            let (name, tail) = split_unquoted(rest, "->").ok_or_else(invalid)?;
            *stage = clean_quoted(number, name)?;
            rest = tail;
        }
        self.stages[3] = clean_quoted(number, rest)?;
        if split_unquoted(rest, "->").is_some() || self.stages.iter().any(String::is_empty) {
            return Err(invalid());
        }
        Ok(())
    }

    fn open_pipe(&mut self, number: usize, rest: &str) -> Result<()> {
        if let Some(head) = rest.strip_suffix('{') {
            let parent = component_name(number, head)?;
            let vis = self
                .index
                .get(&parent)
                .map(|&i| self.nodes[i].visibility)
                .unwrap_or(0.5);
            self.pipelines.push(vis);
        } else {
            let (name, range) = split_unquoted(rest, "[")
                .and_then(|(name, tail)| tail.strip_suffix(']').map(|range| (name, range)))
                .ok_or_else(|| format!("Line {number}: expected a pipeline block or range"))?;
            let parent = component_name(number, name)?;
            let &idx = self
                .index
                .get(&parent)
                .ok_or_else(|| format!("Line {number}: unknown pipeline component {parent:?}"))?;
            let (start, end) = pair(number, range)?;
            self.nodes[idx].pipeline = Some((parse_unit(number, start)?, parse_unit(number, end)?));
        }
        Ok(())
    }

    fn add_node(&mut self, number: usize, rest: &str, anchor: bool) -> Result<()> {
        if self.nodes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: wardley map exceeds {MAX_NODES} components"
            ));
        }
        let (name_raw, bracket_rest) = split_unquoted(rest, "[")
            .ok_or_else(|| format!("Line {number}: expected `[visibility, evolution]`"))?;
        let (coords, suffix) = bracket_rest
            .split_once(']')
            .ok_or_else(|| format!("Line {number}: unclosed coordinate bracket"))?;
        let name = component_name(number, name_raw)?;
        let tags = component_tags(number, suffix)?;
        let (visibility, evolution) = match coords.split_once(',') {
            Some((v, e)) => (parse_unit(number, v)?, parse_unit(number, e)?),
            None => {
                let vis = self.pipelines.last().copied().ok_or_else(|| {
                    format!("Line {number}: single coordinate requires an open pipeline")
                })?;
                (vis, parse_unit(number, coords)?)
            }
        };
        let idx = self.nodes.len();
        let display = if tags.is_empty() {
            name.clone()
        } else {
            format!("{name} {tags}")
        };
        if self.index.insert(name, idx).is_some() {
            return Err(format!("Line {number}: duplicate component name"));
        }
        self.nodes.push(Node {
            name: display,
            visibility,
            evolution,
            anchor,
            evolve_to: None,
            pipeline: None,
        });
        Ok(())
    }

    fn add_evolve(&mut self, number: usize, rest: &str) -> Result<()> {
        let head = match split_unquoted(rest, "[") {
            Some((before, _)) => {
                let target = before
                    .trim_end()
                    .strip_suffix("label")
                    .ok_or_else(|| format!("Line {number}: expected label before the offset"))?;
                let tail = after_offset(number, &rest[before.len()..])?;
                if !tail.is_empty() {
                    return Err(format!(
                        "Line {number}: unexpected text after an evolve label"
                    ));
                }
                target.trim()
            }
            _ => rest.trim(),
        };
        let (left, right) = head
            .rsplit_once(char::is_whitespace)
            .ok_or_else(|| format!("Line {number}: expected `evolve <name> <evolution>`"))?;
        let target = parse_unit(number, right)?;
        let (name_part, rename) = match split_unquoted(left, "->") {
            Some((from, to)) => (from, Some(component_name(number, to)?)),
            None => (left, None),
        };
        let name = component_name(number, name_part)?;
        let Some(&idx) = self.index.get(&name) else {
            return Err(format!(
                "Line {number}: evolve references unknown component `{name}`"
            ));
        };
        self.nodes[idx].evolve_to = Some((target, rename));
        Ok(())
    }
}

fn component_name(number: usize, raw: &str) -> Result<String> {
    let name = clean_quoted(number, raw)?;
    if name.is_empty() {
        return Err(format!("Line {number}: component name cannot be empty"));
    }
    Ok(name)
}

fn pair(number: usize, text: &str) -> Result<(&str, &str)> {
    text.split_once(',')
        .ok_or_else(|| format!("Line {number}: expected two coordinates"))
}

fn after_offset(number: usize, text: &str) -> Result<&str> {
    let (offset, rest) = text
        .trim_start()
        .strip_prefix('[')
        .and_then(|s| s.split_once(']'))
        .ok_or_else(|| format!("Line {number}: expected a bracketed label offset"))?;
    let (x, y) = pair(number, offset)?;
    for value in [x, y] {
        value
            .trim()
            .parse::<i32>()
            .map_err(|_| format!("Line {number}: invalid label offset"))?;
    }
    Ok(rest.trim())
}

fn component_tags(number: usize, suffix: &str) -> Result<&str> {
    let tags = match suffix.trim().strip_prefix("label") {
        Some(offset) => after_offset(number, offset)?,
        None => suffix.trim(),
    };
    for tag in tags.split_whitespace() {
        if !matches!(
            tag,
            "(build)" | "(buy)" | "(market)" | "(outsource)" | "(inertia)"
        ) {
            let tag = super::characters::restored(tag);
            return Err(format!("Line {number}: invalid component suffix {tag:?}"));
        }
    }
    Ok(tags)
}

fn parse_unit(number: usize, text: &str) -> Result<f64> {
    let val: f64 = text.trim().parse().map_err(|_| {
        format!(
            "Line {number}: invalid wardley coordinate `{}`",
            text.trim()
        )
    })?;
    if !(0.0..=1.0).contains(&val) {
        return Err(format!(
            "Line {number}: wardley coordinates must be in 0.0..=1.0"
        ));
    }
    Ok(val)
}

fn parse_link(number: usize, stmt: &str) -> Result<Option<Link>> {
    let (body, note) = match split_unquoted(stmt, ";") {
        Some((b, n)) => (b.trim(), Some(clean_quoted(number, n.trim())?)),
        None => (stmt, None),
    };
    for (op, arrow) in [
        ("-.->", "-.->"),
        ("-->", "->"),
        ("+<>", "<->"),
        ("+>", "->"),
        ("+<", "<-"),
        ("->", "->"),
    ] {
        if let Some((a, b)) = split_unquoted(body, op) {
            let from = clean_quoted(number, a.trim())?;
            let to = clean_quoted(number, b.trim())?;
            if !from.is_empty() && !to.is_empty() {
                return Ok(Some(Link {
                    from,
                    arrow,
                    to,
                    label: note.filter(|s| !s.is_empty()),
                }));
            }
        }
    }
    if let Some((a, rest)) = split_unquoted(body, "+'")
        && let Some((lbl, b)) = rest.split_once("'>")
    {
        let from = clean_quoted(number, a.trim())?;
        let to = clean_quoted(number, b.trim())?;
        let label = clean_quoted(number, lbl.trim())?;
        if !from.is_empty() && !to.is_empty() {
            return Ok(Some(Link {
                from,
                arrow: "->",
                to,
                label: match (label.is_empty(), note.filter(|s| !s.is_empty())) {
                    (true, note) => note,
                    (false, None) => Some(label),
                    (false, Some(note)) => Some(format!("{label} / {note}")),
                },
            }));
        }
    }
    Ok(None)
}

fn build_plot(r: &Reader, inner_w: usize) -> (Vec<Vec<char>>, Vec<String>) {
    let mut grid = vec![vec![' '; inner_w]; PLOT_H];
    for q in 1..4 {
        let col = (q * inner_w) / 4;
        for row in &mut grid {
            row[col] = ':';
        }
    }
    let mut legend = Vec::with_capacity(r.nodes.len());
    for (idx, node) in r.nodes.iter().enumerate() {
        let mark = MARKERS.get(idx).copied().map_or('*', char::from);
        // Coordinates have already been checked to lie in 0..=1.
        let col = (node.evolution * (inner_w - 1) as f64).round() as usize;
        let row = ((1.0 - node.visibility) * (PLOT_H - 1) as f64).round() as usize;
        grid[row][col] = mark;
        if let Some((target, _)) = &node.evolve_to {
            let tcol = (target * (inner_w - 1) as f64).round() as usize;
            // Only a forward move has distinct start and end cells.
            if let Some([_, path @ .., end]) = grid[row].get_mut(col..=tcol) {
                for cell in path {
                    if *cell == ' ' || *cell == ':' {
                        *cell = '-';
                    }
                }
                if matches!(*end, ' ' | ':' | '-') {
                    *end = '>';
                }
            }
        }
        let tag = if node.anchor { " [anchor]" } else { "" };
        let evo = match &node.evolve_to {
            Some((t, Some(name))) => format!(" -> {t:.2} ({name})"),
            Some((t, None)) => format!(" -> {t:.2}"),
            None => String::new(),
        };
        legend.push(format!(
            "{mark}: {}{tag} ({:.2}, {:.2}){evo}",
            node.name, node.visibility, node.evolution
        ));
        if let Some((start, end)) = node.pipeline {
            legend.push(format!("  Pipeline {mark}: {start:.2} to {end:.2}"));
        }
    }
    (grid, legend)
}

fn draw(r: &Reader, max_width: Option<usize>) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 3, "wardley map")?;
    let inner_w = PLOT_W.min(cap - 2);
    let (grid, legend) = build_plot(r, inner_w);
    let mut lines = Vec::new();
    if let Some(title) = &r.title {
        super::push_wrapped(&mut lines, title, cap);
    }
    super::push_wrapped(&mut lines, "^ Visible", cap);
    let border = format!("+{}+", "-".repeat(inner_w));
    lines.push(border.clone());
    for row in grid {
        let text: String = row.into_iter().collect();
        lines.push(format!("|{text}|"));
    }
    lines.push(border);
    super::push_wrapped(&mut lines, &format!("  {} ->", r.stages.join(" | ")), cap);
    for entry in legend {
        super::push_wrapped(&mut lines, &entry, cap);
    }
    if !r.links.is_empty() {
        super::push_wrapped(&mut lines, "Dependencies:", cap);
        for Link {
            from,
            arrow,
            to,
            label,
        } in &r.links
        {
            let line = match label {
                Some(text) => format!("  {from} {arrow} {to} ({text})"),
                None => format!("  {from} {arrow} {to}"),
            };
            super::push_wrapped(&mut lines, &line, cap);
        }
    }
    super::lines_to_frame(lines, max_width, "wardley map")
}

#[cfg(test)]
mod tests;
