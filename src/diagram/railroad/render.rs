// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! ASCII track layout for Mermaid railroad diagrams.

use super::Expr;
use crate::{Frame, Result};

// Every track has an entry row. Pad all other rows to its width.
struct Track {
    lines: Vec<String>,
    entry: usize,
}

impl Track {
    fn single(text: String) -> Self {
        Self {
            lines: vec![text],
            entry: 0,
        }
    }
    fn width(&self) -> usize {
        self.lines[self.entry].len()
    }
}

fn check_area(width: usize, height: usize) -> Result<()> {
    if width.saturating_mul(height) > crate::MAX_CELLS {
        return Err("Railroad track exceeds the canvas area".into());
    }
    Ok(())
}

fn render_expr(expr: &Expr, cap: Option<usize>) -> Result<Track> {
    match expr {
        Expr::Terminal(s) => Ok(Track::single(format!("(\"{s}\")"))),
        Expr::NonTerminal(s) => Ok(Track::single(format!("[{s}]"))),
        Expr::Special(s) => Ok(Track::single(format!("<{s}>"))),
        Expr::Seq(items) => render_seq(items, cap),
        Expr::Choice(alts) => render_choice(alts, cap),
        Expr::Optional(inner) => render_wrap(inner, true, false, cap),
        Expr::ZeroOrMore(inner) => render_wrap(inner, true, true, cap),
        Expr::OneOrMore(inner) => render_wrap(inner, false, true, cap),
    }
}

fn render_seq_parts(items: &[Expr], cap: Option<usize>) -> Result<Vec<Track>> {
    let mut parts = Vec::with_capacity(items.len());
    let (mut above, mut from_entry, mut width) = (0, 0, 0);
    for item in items {
        let part = render_expr(item, cap)?;
        above = above.max(part.entry);
        from_entry = from_entry.max(part.lines.len() - part.entry);
        if !parts.is_empty() {
            width += 2;
        }
        width += part.width();
        check_area(width, above + from_entry)?;
        parts.push(part);
    }
    Ok(parts)
}

fn join_row(parts: &[Track]) -> Track {
    let above = parts.iter().map(|p| p.entry).max().unwrap_or(0);
    let from_entry = parts
        .iter()
        .map(|p| p.lines.len() - p.entry)
        .max()
        .unwrap_or(0);
    let mut lines = vec![String::new(); above + from_entry];
    for (idx, part) in parts.iter().enumerate() {
        let pad_top = above - part.entry;
        for (y, line) in lines.iter_mut().enumerate() {
            if idx > 0 {
                line.push_str(if y == above { "--" } else { "  " });
            }
            if let Some(text) = y.checked_sub(pad_top).and_then(|i| part.lines.get(i)) {
                line.push_str(text);
            } else {
                line.push_str(&" ".repeat(part.width()));
            }
        }
    }
    Track {
        lines,
        entry: above,
    }
}

fn pack_seq_rows(parts: &[Track], cap: usize, nested: bool) -> Vec<Track> {
    let pad = if nested { 2 } else { 0 };
    let mut rows = Vec::new();
    let mut row_start = 0;
    let mut width = parts[0].width();
    for (idx, part) in parts.iter().enumerate().skip(1) {
        let right = if idx + 1 < parts.len() { pad } else { 0 };
        let next_w = width + 2 + part.width();
        if next_w + right <= cap {
            width = next_w;
        } else {
            rows.push(join_row(&parts[row_start..idx]));
            row_start = idx;
            width = pad + part.width();
        }
    }
    rows.push(join_row(&parts[row_start..]));
    rows
}

fn stack_nested_rows(rows: Vec<Track>) -> Result<Track> {
    let entry = rows.first().map_or(0, |r| r.entry);
    let mut framed = Vec::with_capacity(rows.len());
    let (mut max_w, mut height) = (0, 0);
    for (idx, row) in rows.iter().enumerate() {
        let left = if idx > 0 { ">-" } else { "" };
        let right = if idx + 1 < rows.len() { "->" } else { "" };
        max_w = max_w.max(left.len() + row.width() + right.len());
        height += row.lines.len();
        check_area(max_w, height)?;
        framed.push((left, right, row));
    }
    let mut lines = Vec::with_capacity(height);
    for (left, right, row) in framed {
        let blank_l = " ".repeat(left.len());
        let blank_r = " ".repeat(right.len());
        for (y, text) in row.lines.iter().enumerate() {
            let (l, r) = if y == row.entry {
                (left, right)
            } else {
                (blank_l.as_str(), blank_r.as_str())
            };
            let mut line = format!("{l}{text}{r}");
            line.extend(std::iter::repeat_n(' ', max_w.saturating_sub(line.len())));
            lines.push(line);
        }
    }
    Ok(Track { lines, entry })
}

fn render_seq(items: &[Expr], cap: Option<usize>) -> Result<Track> {
    let parts = render_seq_parts(items, cap)?;
    match cap {
        Some(limit) => stack_nested_rows(pack_seq_rows(&parts, limit, true)),
        None => Ok(join_row(&parts)),
    }
}

fn choice_caps(
    idx: usize,
    last: bool,
    row: usize,
    entry: usize,
) -> (&'static str, char, &'static str) {
    use std::cmp::Ordering::{Equal, Greater, Less};

    match (row.cmp(&entry), idx, last) {
        (Equal, 0, _) => ("+--", '-', "--+"),
        (Equal, _, true) => ("`--", '-', "--'"),
        (Equal, _, false) => ("|--", '-', "--|"),
        (Less, 0, _) | (Greater, _, true) => ("   ", ' ', "   "),
        _ => ("|  ", ' ', "  |"),
    }
}

fn render_choice(alts: &[Expr], cap: Option<usize>) -> Result<Track> {
    let inner_cap = cap.map(|c| c.saturating_sub(6));
    let mut parts = Vec::with_capacity(alts.len());
    let (mut inner_w, mut height) = (0, 0);
    for alt in alts {
        let part = render_expr(alt, inner_cap)?;
        inner_w = inner_w.max(part.width());
        height += part.lines.len();
        check_area(inner_w + 6, height)?;
        parts.push(part);
    }
    let mut lines = Vec::with_capacity(height);
    let entry = parts.first().map_or(0, |t| t.entry);
    for (idx, part) in parts.iter().enumerate() {
        let last = idx + 1 == parts.len();
        for (row, text) in part.lines.iter().enumerate() {
            let (left, fill, right) = choice_caps(idx, last, row, part.entry);
            let right_pad: String = std::iter::repeat_n(fill, inner_w - text.len()).collect();
            lines.push(format!("{left}{text}{right_pad}{right}"));
        }
    }
    Ok(Track { lines, entry })
}

fn render_wrap(inner: &Expr, bypass: bool, repeat: bool, cap: Option<usize>) -> Result<Track> {
    let part = render_expr(inner, cap.map(|c| c.saturating_sub(6)))?;
    let width = part.width() + 6;
    let height = part.lines.len() + usize::from(bypass) + usize::from(repeat);
    check_area(width, height)?;
    let mut lines = Vec::with_capacity(height);
    let mut entry = part.entry;
    if bypass {
        lines.push(format!("+--{}--+", "-".repeat(part.width())));
        entry += 1;
    }
    for (row, text) in part.lines.iter().enumerate() {
        use std::cmp::Ordering::{Equal, Greater, Less};
        let (left, right) = match row.cmp(&part.entry) {
            Equal => ("|--", "--|"),
            Less if bypass => ("|  ", "  |"),
            Greater if repeat => ("|  ", "  |"),
            _ => ("   ", "   "),
        };
        lines.push(format!("{left}{text}{right}"));
    }
    if repeat {
        lines.push(format!("`<-{}<-'", "-".repeat(part.width())));
    }
    Ok(Track { lines, entry })
}

fn render_rule_rows(expr: &Expr, rule_cap: Option<usize>) -> Result<Vec<Track>> {
    if let (Expr::Seq(items), Some(limit)) = (expr, rule_cap) {
        return Ok(pack_seq_rows(
            &render_seq_parts(items, Some(limit))?,
            limit,
            false,
        ));
    }
    Ok(vec![render_expr(expr, rule_cap)?])
}

pub(super) fn draw(
    title: Option<&str>,
    rules: &[(String, Expr)],
    max_width: Option<usize>,
) -> Result<Frame> {
    let cap = max_width.unwrap_or(crate::MAX_WIDTH).min(crate::MAX_WIDTH);
    let rule_cap = max_width.map(|w| w.min(crate::MAX_WIDTH).saturating_sub(8));
    let mut lines = Vec::new();
    if let Some(t) = title {
        super::super::push_wrapped(&mut lines, t, cap);
    }
    for (name, expr) in rules {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        super::super::push_wrapped(&mut lines, &format!("{name}:"), cap);
        let rows = render_rule_rows(expr, rule_cap)?;
        let add_rows: usize = rows.iter().map(|t| t.lines.len()).sum();
        if lines.len() + add_rows > crate::MAX_HEIGHT {
            return Err(format!(
                "The railroad diagram exceeds the {}-row limit",
                crate::MAX_HEIGHT
            ));
        }
        for (idx, track) in rows.iter().enumerate() {
            let left = if idx == 0 { "  o--" } else { "  >--" };
            let right = if idx + 1 == rows.len() { "--o" } else { "-->" };
            for (row, text) in track.lines.iter().enumerate() {
                if row == track.entry {
                    lines.push(format!("{left}{text}{right}"));
                } else {
                    lines.push(format!("     {text}"));
                }
            }
        }
    }
    super::super::lines_to_frame(lines, max_width, "railroad diagram")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_nested_rows_pads_to_widest_and_checks_area() {
        let stacked = stack_nested_rows(vec![
            Track::single("(\"alpha\")".into()),
            Track::single("(\"b\")".into()),
        ])
        .unwrap();
        assert_eq!(stacked.lines, vec!["(\"alpha\")->", ">-(\"b\")    "]);
        let err = stack_nested_rows(vec![
            Track::single("x".repeat(70_000)),
            Track::single("y".into()),
        ])
        .err()
        .expect("area error");
        assert!(err.contains("area"), "{err}");
    }
}
