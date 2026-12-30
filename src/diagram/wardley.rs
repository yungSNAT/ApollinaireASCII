// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Wardley maps (`wardley-beta` / `wardley`) rendered as a 2D ASCII visibility-vs-evolution
//! plot with value-chain dependencies and evolution targets; see [`wardley`].

use std::collections::{HashMap, HashSet};

use super::{Name, clean_name, clean_quoted, parse_title, split_unquoted, strip_inline_comment};
use crate::{Frame, Result};

const PLOT_W: usize = 48;
const PLOT_H: usize = 13;
const MAX_NODES: usize = 64;
const MAX_LINKS: usize = 256;
const MARKERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const MAX_STAGES: usize = 16;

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
    if let Some((line, _)) = reader.pipelines.last() {
        return Err(format!("The pipeline opened on line {line} is not closed"));
    }
    if reader.nodes.is_empty() {
        return Err("A wardley map needs at least one anchor or component".into());
    }
    // An evolve may come before its component, and so may a pipeline.
    for (number, name, target) in std::mem::take(&mut reader.evolves) {
        let Some(&idx) = reader.index.get(&name) else {
            return Err(format!(
                "Line {number}: evolve references unknown component `{name}`"
            ));
        };
        reader.nodes[idx].evolve_to = Some(target);
    }
    for at in 0..reader.nodes.len() {
        if let (Some(parent), true) = (&reader.nodes[at].within, reader.nodes[at].level) {
            let parent = reader
                .index
                .get(parent)
                .map(|&at| reader.nodes[at].visibility);
            reader.nodes[at].visibility = parent.unwrap_or(0.5);
        }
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
    /// The component whose pipeline this is in.
    within: Option<Name>,
    /// Whether it is as visible as that component.
    level: bool,
}

/// A note, accelerator, deaccelerator or annotation.
struct Remark {
    text: String,
    visibility: f64,
    evolution: f64,
    /// The way it pushes.
    push: &'static str,
}

/// A stage of evolution, and where it ends if the map says so.
struct Stage {
    name: String,
    end: Option<f64>,
}

struct Link {
    from: Name,
    arrow: &'static str,
    to: Name,
    label: Option<String>,
}

struct Reader {
    title: Option<String>,
    stages: Vec<Stage>,
    nodes: Vec<Node>,
    remarks: Vec<Remark>,
    index: HashMap<Name, usize>,
    links: Vec<Link>,
    /// The line and component of each pipeline block open here.
    pipelines: Vec<(usize, Name)>,
    /// The line of each `evolve`, its component, and where that goes and is called there.
    evolves: Vec<(usize, Name, (f64, Option<String>))>,
}

impl Reader {
    fn new() -> Self {
        Self {
            title: None,
            stages: ["Genesis", "Custom", "Product", "Commodity"]
                .map(|name| Stage {
                    name: name.into(),
                    end: None,
                })
                .into(),
            remarks: Vec::new(),
            nodes: Vec::new(),
            index: HashMap::new(),
            links: Vec::new(),
            pipelines: Vec::new(),
            evolves: Vec::new(),
        }
    }

    fn statement(&mut self, number: usize, raw: &str, names: &HashSet<Name>) -> Result<()> {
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
        let (word, rest) = stmt.split_once(char::is_whitespace).unwrap_or((stmt, ""));
        match word {
            // Where the list of annotations goes, and how large Mermaid's picture is.
            "size" | "annotations" => {
                let inner = rest
                    .trim()
                    .strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'));
                let (x, y) = pair(number, inner.unwrap_or_default())?;
                if x.trim().parse::<f64>().is_err() || y.trim().parse::<f64>().is_err() {
                    return Err(format!("Line {number}: {word} takes 2 numbers in brackets"));
                }
                return Ok(());
            }
            "note" | "accelerator" | "deaccelerator" | "annotation" => {
                return self.remark(number, word, rest.trim());
            }
            _ => {}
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

    /// `note "text" [visibility, evolution]`, and an accelerator the same way; an annotation is
    /// `annotation 1,[visibility, evolution] "text"`.
    fn remark(&mut self, number: usize, word: &str, rest: &str) -> Result<()> {
        if self.nodes.len() + self.remarks.len() >= MAX_NODES {
            return Err(format!(
                "Line {number}: wardley map exceeds {MAX_NODES} components"
            ));
        }
        let form = || {
            let example = if word == "annotation" {
                "1,[0.5, 0.5] \"text\""
            } else {
                "\"text\" [0.5, 0.5]"
            };
            format!("Line {number}: {word} is written {word} {example}")
        };
        let (before, tail) = split_unquoted(rest, "[").ok_or_else(form)?;
        let (place, after) = tail.split_once(']').ok_or_else(form)?;
        let (before, after) = (before.trim(), after.trim());
        let text = if word == "annotation" {
            let mark = before.strip_suffix(',').map(str::trim).unwrap_or_default();
            if mark.is_empty() || !mark.bytes().all(|b| b.is_ascii_digit()) || after.is_empty() {
                return Err(form());
            }
            format!("{mark} {}", clean_quoted(number, after)?)
        } else {
            if before.is_empty() || !after.is_empty() {
                return Err(form());
            }
            clean_quoted(number, before)?
        };
        let (visibility, evolution) = pair(number, place)?;
        self.remarks.push(Remark {
            text: format!("{word} {text}"),
            visibility: parse_unit(number, visibility)?,
            evolution: parse_unit(number, evolution)?,
            push: match word {
                "accelerator" => " ->",
                "deaccelerator" => " <-",
                _ => "",
            },
        });
        Ok(())
    }

    fn set_stages(&mut self, number: usize, rest: &str) -> Result<()> {
        self.stages.clear();
        let mut rest = Some(rest);
        while let Some(stages) = rest {
            let (stage, more) = match split_unquoted(stages, "->") {
                Some((stage, more)) => (stage, Some(more)),
                None => (stages, None),
            };
            let (name, end) = match stage.trim().rsplit_once('@') {
                Some((name, end)) => (name, Some(parse_unit(number, end)?)),
                None => (stage, None),
            };
            let name = clean_quoted(number, name)?;
            let last = self.stages.last().and_then(|stage| stage.end);
            if name.is_empty() || end.zip(last).is_some_and(|(end, last)| end <= last) {
                return Err(format!(
                    "Line {number}: each stage needs a name, and an end after the stage before it"
                ));
            }
            if self.stages.len() == MAX_STAGES {
                return Err(format!(
                    "Line {number}: evolution has at most {MAX_STAGES} stages"
                ));
            }
            self.stages.push(Stage { name, end });
            rest = more;
        }
        if self.stages.len() < 2 {
            return Err(format!("Line {number}: evolution needs at least 2 stages"));
        }
        Ok(())
    }

    /// Where 1 stage gives way to the next, from 0 to 1. The stages are equal if any end is not
    /// given, even the last one's.
    fn dividers(&self) -> Vec<f64> {
        let given: Option<Vec<f64>> = self.stages.iter().map(|stage| stage.end).collect();
        let last = self.stages.len() - 1;
        given.map_or_else(
            || (1..=last).map(|at| at as f64 / (last + 1) as f64).collect(),
            |ends| ends[..last].to_vec(),
        )
    }

    fn open_pipe(&mut self, number: usize, rest: &str) -> Result<()> {
        if let Some(head) = rest.strip_suffix('{') {
            self.pipelines.push((number, component_name(number, head)?));
        } else {
            let (name, range) = split_unquoted(rest, "[")
                .and_then(|(name, tail)| tail.strip_suffix(']').map(|range| (name, range)))
                .ok_or_else(|| format!("Line {number}: expected a pipeline block or range"))?;
            let parent = component_name(number, name)?;
            let &idx = self.index.get(&parent).ok_or_else(|| {
                format!(
                    "Line {number}: unknown pipeline component {:?}",
                    parent.text
                )
            })?;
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
        let within = self.pipelines.last().map(|(_, parent)| parent.clone());
        let (visibility, evolution) = match coords.split_once(',') {
            Some((v, e)) => (Some(parse_unit(number, v)?), parse_unit(number, e)?),
            None if within.is_none() => {
                return Err(format!(
                    "Line {number}: single coordinate requires an open pipeline"
                ));
            }
            None => (None, parse_unit(number, coords)?),
        };
        let idx = self.nodes.len();
        let display = format!("{name}{tags}");
        if self.index.insert(name, idx).is_some() {
            return Err(format!("Line {number}: duplicate component name"));
        }
        self.nodes.push(Node {
            name: display,
            visibility: visibility.unwrap_or_default(),
            evolution,
            anchor,
            evolve_to: None,
            pipeline: None,
            within,
            level: visibility.is_none(),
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
            Some((from, to)) => (from, Some(component_name(number, to)?.text)),
            None => (left, None),
        };
        let name = component_name(number, name_part)?;
        self.evolves.push((number, name, (target, rename)));
        Ok(())
    }
}

fn component_name(number: usize, raw: &str) -> Result<Name> {
    let name = clean_name(number, raw)?;
    if name.text.is_empty() {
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

fn component_tags(number: usize, suffix: &str) -> Result<String> {
    let tags = match suffix.trim().strip_prefix("label") {
        Some(offset) => after_offset(number, offset)?,
        None => suffix.trim(),
    };
    let mut drawn = String::new();
    for tag in tags.split_whitespace() {
        match tag {
            "(build)" | "(buy)" | "(market)" | "(outsource)" | "(inertia)" => {
                drawn.extend([" ", tag]);
            }
            "inertia" => drawn.push_str(" (inertia)"),
            _ => {
                let tag = super::characters::restored(tag);
                return Err(format!("Line {number}: invalid component suffix {tag:?}"));
            }
        }
    }
    Ok(drawn)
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
            let from = clean_name(number, a.trim())?;
            let to = clean_name(number, b.trim())?;
            if !from.text.is_empty() && !to.text.is_empty() {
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
        && let Some((arrow, (lbl, b))) = [("'<>", "<->"), ("'>", "->"), ("'<", "<-")]
            .into_iter()
            .find_map(|(end, arrow)| Some((arrow, rest.split_once(end)?)))
    {
        let from = clean_name(number, a.trim())?;
        let to = clean_name(number, b.trim())?;
        let label = clean_quoted(number, lbl.trim())?;
        if !from.text.is_empty() && !to.text.is_empty() {
            return Ok(Some(Link {
                from,
                arrow,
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

/// The mark in the plot for entry `at` of the legend.
fn marker(at: usize) -> char {
    MARKERS.get(at).copied().map_or('*', char::from)
}

fn build_plot(r: &Reader, inner_w: usize) -> (Vec<Vec<char>>, Vec<String>) {
    let mut grid = vec![vec![' '; inner_w]; PLOT_H];
    // A divider is a share of the width below 1.
    for divider in r.dividers() {
        let col = (divider * inner_w as f64) as usize;
        for row in &mut grid {
            row[col] = ':';
        }
    }
    // Coordinates have already been checked to lie in 0..=1.
    let cell = |visibility: f64, evolution: f64| {
        let row = (1.0 - visibility) * (PLOT_H - 1) as f64;
        let col = evolution * (inner_w - 1) as f64;
        (row.round() as usize, col.round() as usize)
    };
    let mut legend = Vec::with_capacity(r.nodes.len());
    for (idx, node) in r.nodes.iter().enumerate() {
        let mark = marker(idx);
        let (row, col) = cell(node.visibility, node.evolution);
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
    let mut pipelines: Vec<(&Name, Vec<String>)> = Vec::new();
    for (idx, node) in r.nodes.iter().enumerate() {
        let Some(parent) = &node.within else {
            continue;
        };
        let child = format!("{} {}", marker(idx), node.name);
        match pipelines.iter_mut().find(|(name, _)| *name == parent) {
            Some((_, children)) => children.push(child),
            None => pipelines.push((parent, vec![child])),
        }
    }
    for (parent, children) in pipelines {
        let mark = r.index.get(parent).map(|&at| format!("{} ", marker(at)));
        legend.push(format!(
            "Pipeline {}{parent}: {}",
            mark.unwrap_or_default(),
            children.join(", ")
        ));
    }
    for (at, remark) in r.remarks.iter().enumerate() {
        let mark = marker(r.nodes.len() + at);
        let (row, col) = cell(remark.visibility, remark.evolution);
        grid[row][col] = mark;
        legend.push(format!(
            "{mark}: {} ({:.2}, {:.2}){}",
            remark.text, remark.visibility, remark.evolution, remark.push
        ));
    }
    (grid, legend)
}

/// The names of the stages, each under its columns if they all fit there.
fn stage_names(r: &Reader, inner_w: usize) -> String {
    let mut line = String::new();
    let ends = r.dividers().into_iter().chain([1.0]);
    for (stage, end) in r.stages.iter().zip(ends) {
        line.push_str("  ");
        line.push_str(&stage.name);
        let end = (end * inner_w as f64) as usize;
        if line.len() > end {
            let names: Vec<&str> = r.stages.iter().map(|stage| stage.name.as_str()).collect();
            return format!("  {}", names.join(" | "));
        }
        line.extend(std::iter::repeat_n(' ', end - line.len()));
    }
    line.trim_end().to_owned()
}

fn draw(r: &Reader, max_width: Option<usize>) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 3, "wardley map")?;
    let inner_w = PLOT_W.min(cap - 2);
    let (grid, legend) = build_plot(r, inner_w);
    let mut lines = Vec::new();
    if let Some(title) = &r.title {
        super::push_wrapped(&mut lines, title, cap);
    }
    super::push_wrapped(&mut lines, "^ Visibility", cap);
    let border = format!("+{}+", "-".repeat(inner_w));
    lines.push(border.clone());
    for row in grid {
        let text: String = row.into_iter().collect();
        lines.push(format!("|{text}|"));
    }
    lines.push(border);
    super::push_wrapped(&mut lines, &stage_names(r, inner_w), cap);
    super::push_wrapped(&mut lines, "Evolution ->", cap);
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
