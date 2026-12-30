// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Venn diagrams (`venn-beta` / `venn`) drawn as framed ASCII sets and overlaps;
//! see [`venn`].

use std::collections::HashSet;

use super::{Name, check_min_width, clean_name, clean_quoted, graph::wrap_lines, push_wrapped};
use crate::{Frame, Result};

const MAX_REGIONS: usize = 64;

/// Draw a Mermaid Venn diagram (`venn-beta` or `venn`) in printable ASCII.
///
/// Supports `title`, `set` declarations with optional `["label"]` and `:size`, `union`
/// intersections of 2 or more defined sets, attached `text` items and `style` statements.
///
/// ```
/// use apollinaire_ascii::diagram::venn;
/// let chart = venn("venn-beta\n  set A[\"Alpha\"]\n  set B[\"Beta\"]\n  union A,B[\"Shared\"]")?;
/// assert!(chart.text().contains("Alpha"));
/// assert!(chart.text().contains("Shared"));
/// # Ok::<(), String>(())
/// ```
pub fn venn(source: &str) -> Result<Frame> {
    super::with_front_title(source, venn_fitted)
}

pub(super) fn venn_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    super::characters::named_by_text();
    let mut reader = Reader::default();
    super::parse_kind_lines(
        source,
        "venn diagram",
        &["venn-beta", "venn"],
        true,
        |number, _, trimmed| reader.statement(number, trimmed),
    )?;
    if reader.sets.is_empty() {
        return Err("A venn diagram needs at least one set".into());
    }
    draw(&reader, max_width)
}

struct Region {
    header: String,
    items: Vec<String>,
}

enum Target {
    Set(usize),
    Union(usize),
}

#[derive(Default)]
struct Reader {
    title: Option<String>,
    defined: HashSet<Name>,
    sets: Vec<Region>,
    unions: Vec<Region>,
    last: Option<Target>,
}

fn step_quote(quote: &mut Option<char>, ch: char) {
    match (*quote, ch) {
        (None, '"' | '\'') => *quote = Some(ch),
        (Some(q), c) if q == c => *quote = None,
        _ => {}
    }
}

fn split_size(number: usize, text: &str) -> Result<(&str, Option<String>)> {
    let mut quote = None;
    let mut bracket_depth = 0usize;
    let mut colon_idx = None;
    for (idx, ch) in text.char_indices() {
        step_quote(&mut quote, ch);
        match ch {
            '[' if quote.is_none() => bracket_depth += 1,
            ']' if quote.is_none() => bracket_depth = bracket_depth.saturating_sub(1),
            ':' if quote.is_none() && bracket_depth == 0 => colon_idx = Some(idx),
            _ => {}
        }
    }
    let Some(pos) = colon_idx else {
        return Ok((text.trim(), None));
    };
    let size_raw = text[pos + 1..].trim();
    let val: f64 = size_raw
        .parse()
        .map_err(|_| format!("Line {number}: invalid venn size `{size_raw}`"))?;
    if !val.is_finite() || val < 0.0 {
        return Err(format!(
            "Line {number}: venn size must be a non-negative number"
        ));
    }
    Ok((text[..pos].trim(), Some(size_raw.to_string())))
}

fn split_bracket_label(number: usize, text: &str) -> Result<(&str, Option<String>)> {
    let Some(without_end) = text.strip_suffix(']') else {
        return Ok((text, None));
    };
    let mut quote = None;
    let mut open_idx = None;
    for (idx, ch) in without_end.char_indices() {
        step_quote(&mut quote, ch);
        if ch == '[' && quote.is_none() {
            open_idx = Some(idx);
        }
    }
    let Some(pos) = open_idx else {
        return Err(format!("Line {number}: unmatched `]` in venn declaration"));
    };
    let label = clean_quoted(number, &without_end[pos + 1..])?;
    if label.is_empty() {
        return Err(format!("Line {number}: empty venn label"));
    }
    Ok((without_end[..pos].trim(), Some(label)))
}

fn split_csv_outside_quotes(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut quote = None;
    let mut start = 0;
    for (idx, ch) in text.char_indices() {
        step_quote(&mut quote, ch);
        if ch == ',' && quote.is_none() {
            out.push(text[start..idx].trim());
            start = idx + 1;
        }
    }
    out.push(text[start..].trim());
    out
}

fn format_header(base: &str, label: Option<&str>, size: Option<&str>) -> String {
    let named = match label {
        Some(text) if text != base => format!("{base} [{text}]"),
        _ => base.to_string(),
    };
    match size {
        Some(n) => format!("{named} ({n})"),
        None => named,
    }
}

impl Reader {
    fn statement(&mut self, number: usize, stmt: &str) -> Result<()> {
        if let Some(rest) = stmt.strip_prefix("title ") {
            let text = clean_quoted(number, rest)?;
            if text.is_empty() {
                return Err(format!("Line {number}: empty venn title"));
            }
            self.title = Some(text);
            return Ok(());
        }
        if stmt.starts_with("style ") {
            return Ok(());
        }
        if let Some(rest) = stmt.strip_prefix("set ") {
            return self.add_set(number, rest);
        }
        if let Some(rest) = stmt.strip_prefix("union ") {
            return self.add_union(number, rest);
        }
        if let Some(rest) = stmt.strip_prefix("text ") {
            return self.add_text(number, rest);
        }
        Err(format!(
            "Line {number}: `{stmt}` is not a venn statement this reads"
        ))
    }

    fn check_capacity(&self, number: usize) -> Result<()> {
        if self.sets.len() + self.unions.len() >= MAX_REGIONS {
            return Err(format!(
                "Line {number}: venn diagram exceeds {MAX_REGIONS} regions"
            ));
        }
        Ok(())
    }

    fn add_set(&mut self, number: usize, rest: &str) -> Result<()> {
        self.check_capacity(number)?;
        let (head, size) = split_size(number, rest)?;
        let (id_raw, label) = split_bracket_label(number, head)?;
        let id = clean_name(number, id_raw)?;
        if id.text.is_empty() {
            return Err(format!("Line {number}: set name cannot be empty"));
        }
        let header = format_header(label.as_deref().unwrap_or(&id.text), None, size.as_deref());
        self.defined.insert(id);
        let idx = self.sets.len();
        self.sets.push(Region {
            header,
            items: Vec::new(),
        });
        self.last = Some(Target::Set(idx));
        Ok(())
    }

    fn add_union(&mut self, number: usize, rest: &str) -> Result<()> {
        self.check_capacity(number)?;
        let (head, size) = split_size(number, rest)?;
        let (ids_raw, label) = split_bracket_label(number, head)?;
        let mut names = Vec::new();
        for part in split_csv_outside_quotes(ids_raw) {
            let name = clean_name(number, part)?;
            if name.text.is_empty() {
                return Err(format!("Line {number}: empty set name in union"));
            }
            if !self.defined.contains(&name) {
                return Err(format!(
                    "Line {number}: union references undefined set `{name}`"
                ));
            }
            names.push(name.text);
        }
        if names.len() < 2 {
            return Err(format!("Line {number}: union needs at least two sets"));
        }
        let header = format_header(&names.join(" & "), label.as_deref(), size.as_deref());
        let idx = self.unions.len();
        self.unions.push(Region {
            header,
            items: Vec::new(),
        });
        self.last = Some(Target::Union(idx));
        Ok(())
    }

    fn add_text(&mut self, number: usize, rest: &str) -> Result<()> {
        let Some(target) = &self.last else {
            return Err(format!(
                "Line {number}: text node must follow a set or union"
            ));
        };
        let (id_raw, label) = split_bracket_label(number, rest.trim())?;
        let text = match label {
            Some(display) => display,
            None => clean_quoted(number, id_raw)?,
        };
        if text.is_empty() {
            return Err(format!("Line {number}: empty venn text label"));
        }
        match *target {
            Target::Set(i) => self.sets[i].items.push(text),
            Target::Union(i) => self.unions[i].items.push(text),
        }
        Ok(())
    }
}

fn push_box(lines: &mut Vec<String>, region: &Region, width: usize, rule: &str) {
    let border = format!("+{}+", rule.repeat(width + 2));
    lines.push(border.clone());
    for part in wrap_lines(&region.header, width) {
        lines.push(format!("| {part:<width$} |"));
    }
    for item in &region.items {
        for part in wrap_lines(&format!("  - {item}"), width) {
            lines.push(format!("| {part:<width$} |"));
        }
    }
    lines.push(border);
}

fn draw(r: &Reader, max_width: Option<usize>) -> Result<Frame> {
    let cap = check_min_width(max_width, 5, "venn diagram")?;
    let mut inner_w = 0usize;
    for region in r.sets.iter().chain(r.unions.iter()) {
        inner_w = inner_w.max(region.header.chars().count());
        for item in &region.items {
            inner_w = inner_w.max(item.chars().count() + 4);
        }
    }
    let box_w = inner_w.min(cap - 4).max(1);
    let mut lines = Vec::new();
    if let Some(title) = &r.title {
        push_wrapped(&mut lines, title, cap);
        lines.push(String::new());
    }
    for region in &r.sets {
        push_box(&mut lines, region, box_w, "-");
    }
    if !r.unions.is_empty() {
        lines.push(format!("{:>pad$}|", "", pad = (box_w + 4) / 2));
        for region in &r.unions {
            push_box(&mut lines, region, box_w, "=");
        }
    }
    super::lines_to_frame(lines, max_width, "venn diagram")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_sets_unions_labels_sizes_text_and_styles() {
        let src = "\
venn-beta
  %% skill overlap
  accTitle: Skills
  title Software Engineering Skills
  set Frontend[\"Web UI\"]:20
    text F1[\"React\"]
    text \"CSS\"
  set Backend:15
    text API
  set \"Dev Ops\"
  union Frontend, Backend[\"Fullstack\"]:5
    text \"REST\"
  union Frontend, Backend, \"Dev Ops\"
  style Frontend fill:#ff6b6b
  style Frontend,Backend color:#333
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        assert!(text.contains("Software Engineering Skills"));
        assert!(text.contains("| Web UI (20)"));
        assert!(text.contains("  - React"));
        assert!(text.contains("  - CSS"));
        assert!(text.contains("| Backend (15)"));
        assert!(text.contains("  - API"));
        assert!(text.contains("| Dev Ops"));
        assert!(text.contains("| Frontend & Backend [Fullstack] (5)"));
        assert!(text.contains("  - REST"));
        assert!(text.contains("| Frontend & Backend & Dev Ops"));
        assert!(text.contains("+==="));
    }

    #[test]
    fn renders_single_set_quoted_delimiters_and_respects_max_width() {
        let single = venn("venn\n  set Solo[\"Solo\"]\n    text \"VeryLongItemLabel\"").unwrap();
        let text = single.text();
        assert_eq!(single.width(), 25);
        assert!(text.contains("+-----------------------+"));
        assert!(text.contains("| Solo                  |"));
        assert!(text.contains("|   - VeryLongItemLabel |"));
        assert!(!text.contains("+==="));

        // Quotes (single or double), brackets, colons, commas and zero size parse cleanly.
        let tricky = venn(
            "venn-beta\n  set \"A:1\"[x:2]\n    text \"#35;59;\"\n  set 'B, 1'['y[1']:0\n  set C['x]':2]\n  union \"A:1\", 'B, 1'[\"A:1 & B, 1\"]",
        )
        .unwrap();
        let t = tricky.text();
        assert!(t.contains("| x:2"));
        assert!(t.contains("  - #59;"));
        assert!(t.contains("| y[1 (0)"));
        assert!(t.contains("| 'x]':2"));
        assert!(t.contains("| A:1 & B, 1 |"));
        assert!(!t.contains("[A:1 & B, 1]"));
        let conn = t.lines().find(|l| l.trim() == "|").unwrap();
        assert_eq!(conn.find('|').unwrap(), tricky.width() / 2);

        let fitted =
            mermaid_with_max_width("venn-beta\n  set VeryLongSetName\n    text Item", 6).unwrap();
        assert_eq!(fitted.width(), 6);
        let ft = fitted.text();
        let intact = ft.lines().all(|l| l.ends_with('+') || l.ends_with('|'));
        assert!(intact);
    }

    #[test]
    fn rejects_invalid_venn_statements_and_limits() {
        for bad in [
            "flowchart LR\n  A-->B",
            "venn-beta\n",
            "venn-beta\n  title \"\"",
            "venn-beta\n  set \"\"",
            "venn-beta\n  set A:abc",
            "venn-beta\n  set A:-1",
            "venn-beta\n  set A:NaN",
            "venn-beta\n  set A:inf",
            "venn-beta\n  set A]",
            "venn-beta\n  set A[\"\"]",
            "venn-beta\n  set A\n  union A",
            "venn-beta\n  set A\n  union A, \"\"",
            "venn-beta\n  set A\n  union A, B",
            "venn-beta\n  text \"Orphan\"",
            "venn-beta\n  set A\n  text \"\"",
            "venn-beta\n  bogus statement",
        ] {
            assert!(venn(bad).is_err(), "{bad:?}");
        }
        // Exactly MAX_REGIONS (sets + unions) succeeds; one more fails on the region cap.
        let mut exact = String::from("venn-beta\n");
        for i in 0..60 {
            exact.push_str(&format!("  set S{i}\n"));
        }
        for i in 1..=4 {
            exact.push_str(&format!("  union S0, S{i}\n"));
        }
        assert!(venn(&exact).is_ok());
        exact.push_str("  union S0, S5\n");
        let err = venn(&exact).unwrap_err();
        assert!(err.contains("regions"), "{err}");
    }
}
