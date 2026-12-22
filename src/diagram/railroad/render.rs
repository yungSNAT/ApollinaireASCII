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

fn render_expr(expr: &Expr) -> Result<Track> {
    match expr {
        Expr::Terminal(s) => Ok(Track::single(format!("(\"{s}\")"))),
        Expr::NonTerminal(s) => Ok(Track::single(format!("[{s}]"))),
        Expr::Special(s) => Ok(Track::single(format!("<{s}>"))),
        Expr::Seq(items) => render_seq(items),
        Expr::Choice(alts) => render_choice(alts),
        Expr::Optional(inner) => render_wrap(inner, true, false),
        Expr::ZeroOrMore(inner) => render_wrap(inner, true, true),
        Expr::OneOrMore(inner) => render_wrap(inner, false, true),
    }
}

fn render_seq(items: &[Expr]) -> Result<Track> {
    let mut parts = Vec::with_capacity(items.len());
    let (mut above, mut from_entry, mut width) = (0, 0, 0);
    for item in items {
        let part = render_expr(item)?;
        above = above.max(part.entry);
        from_entry = from_entry.max(part.lines.len() - part.entry);
        if !parts.is_empty() {
            width += 2;
        }
        width += part.width();
        check_area(width, above + from_entry)?;
        parts.push(part);
    }
    let height = above + from_entry;
    let mut lines = vec![String::new(); height];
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
    Ok(Track {
        lines,
        entry: above,
    })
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

fn render_choice(alts: &[Expr]) -> Result<Track> {
    let mut parts = Vec::with_capacity(alts.len());
    let (mut inner_w, mut height) = (0, 0);
    for alt in alts {
        let part = render_expr(alt)?;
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

fn render_wrap(inner: &Expr, bypass: bool, repeat: bool) -> Result<Track> {
    let part = render_expr(inner)?;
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

pub(super) fn draw(
    title: Option<&str>,
    rules: &[(String, Expr)],
    max_width: Option<usize>,
) -> Result<Frame> {
    let mut lines = Vec::new();
    if let Some(t) = title {
        lines.push(t.to_string());
    }
    let mut start = 0;
    for (name, expr) in rules {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push(format!("{name}:"));
        let track = render_expr(expr)?;
        if lines.len() + track.lines.len() > crate::MAX_HEIGHT {
            return Err(format!(
                "The railroad diagram exceeds the {}-row limit",
                crate::MAX_HEIGHT
            ));
        }
        for (row, text) in track.lines.iter().enumerate() {
            if row == track.entry {
                lines.push(format!("  o--{text}--o"));
            } else {
                lines.push(format!("     {text}"));
            }
        }
        super::super::clip_lines(&mut lines[start..], max_width);
        start = lines.len();
    }
    super::super::lines_to_frame(lines, max_width, "railroad diagram")
}
