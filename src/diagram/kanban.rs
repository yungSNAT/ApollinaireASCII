// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Kanban boards (`kanban`) drawn as side-by-side (or wrapped) ASCII columns; see
//! [`kanban`].

use super::decode;
use super::graph::wrap_lines;
use crate::{Frame, Result};

const DEFAULT_WIDTH: usize = 80;
const MIN_COL_INNER: usize = 6;
const COL_GAP: usize = 2;

/// Draw a Mermaid Kanban board (`kanban`) in printable ASCII.
///
/// Columns sit side by side when they fit within 80 columns (or `--max-width`), and wrap into
/// stacked rows of columns when narrower. Each column shows its title box with its cards below it.
///
/// ```
/// use apollinaire_ascii::diagram::kanban;
/// let board = kanban("kanban\n  todo[Todo]\n    t1[Write tests]\n  done[Done]\n    t2[Ship]")?;
/// assert!(board.text().contains("Todo"));
/// assert!(board.text().contains("Write tests"));
/// assert!(board.text().contains("Done"));
/// # Ok::<(), String>(())
/// ```
pub fn kanban(source: &str) -> Result<Frame> {
    super::with_front_title(source, kanban_fitted)
}

pub(super) fn kanban_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut col_indent: Option<usize> = None;
    let mut columns: Vec<Column> = Vec::new();
    super::parse_kind_lines(
        source,
        "kanban diagram",
        &["kanban"],
        true,
        |number, indent, trimmed| {
            let label = parse_node_label(number, trimmed)?;
            if label.is_empty() {
                return Err(format!("Line {number}: empty kanban entry"));
            }
            if col_indent.is_none_or(|base| indent <= base) {
                col_indent = Some(indent);
                columns.push(Column {
                    title: label,
                    cards: Vec::new(),
                });
            } else if let Some(col) = columns.last_mut() {
                col.cards.push(label);
            }
            Ok(())
        },
    )?;
    if columns.is_empty() {
        return Err("A kanban diagram needs at least one column".into());
    }
    draw(&columns, max_width)
}

struct Column {
    title: String,
    cards: Vec<String>,
}

/// Parse `id[Label]@{ meta }` or bare `Label` into a clean display string.
fn parse_node_label(number: usize, input: &str) -> Result<String> {
    let (body, meta) = match input.find("@{") {
        Some(idx) => {
            let rest = &input[idx + 2..];
            let m = rest.strip_suffix('}').unwrap_or(rest).trim();
            (input[..idx].trim(), parse_meta(number, m)?)
        }
        None => (input.trim(), Vec::new()),
    };
    let text = extract_brackets(body).unwrap_or(body);
    let decoded = decode(number, text.trim())?;
    if meta.is_empty() {
        Ok(decoded)
    } else {
        Ok(format!("{decoded} ({})", meta.join(", ")))
    }
}

fn extract_brackets(s: &str) -> Option<&str> {
    let open = s.find('[')?;
    let close = s.rfind(']')?;
    (close > open).then_some(&s[open + 1..close])
}

fn parse_meta(number: usize, meta: &str) -> Result<Vec<String>> {
    let mut tags = Vec::new();
    for part in meta.split(',') {
        let Some((k, v)) = part.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches(|c| c == '\'' || c == '"').trim();
        if val.is_empty() {
            continue;
        }
        if matches!(key, "ticket" | "assigned" | "priority") {
            tags.push(decode(number, val)?);
        }
    }
    Ok(tags)
}

fn render_column(col: &Column, inner_w: usize) -> Vec<String> {
    let border = format!("+{}+", "-".repeat(inner_w + 2));
    let mut out = Vec::new();
    out.push(border.clone());
    for line in wrap_lines(&col.title, inner_w) {
        out.push(format!("| {:<w$} |", line, w = inner_w));
    }
    out.push(format!("+{}+", "=".repeat(inner_w + 2)));
    if col.cards.is_empty() {
        for line in wrap_lines("(empty)", inner_w) {
            out.push(format!("| {:<w$} |", line, w = inner_w));
        }
    } else {
        for (idx, card) in col.cards.iter().enumerate() {
            if idx > 0 {
                out.push(border.clone());
            }
            for line in wrap_lines(card, inner_w) {
                out.push(format!("| {:<w$} |", line, w = inner_w));
            }
        }
    }
    out.push(border);
    out
}

fn pack_kanban_rows(columns: &[Column], limit: usize) -> Vec<Vec<(usize, usize)>> {
    let max_inner = limit - 4;
    let natural_widths: Vec<usize> = columns
        .iter()
        .map(|c| {
            let mut w = c.title.chars().count();
            for card in &c.cards {
                w = w.max(card.chars().count());
            }
            if c.cards.is_empty() {
                w = w.max(7);
            }
            w.clamp(MIN_COL_INNER.min(max_inner), max_inner)
        })
        .collect();
    let mut rows: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut cur: Vec<(usize, usize)> = Vec::new();
    let mut cur_w = 0usize;
    for (idx, &inner) in natural_widths.iter().enumerate() {
        let box_w = inner + 4;
        let needed = if cur.is_empty() {
            box_w
        } else {
            COL_GAP + box_w
        };
        if !cur.is_empty() && cur_w + needed > limit {
            rows.push(std::mem::take(&mut cur));
            cur_w = 0;
        }
        cur_w += if cur.is_empty() {
            box_w
        } else {
            COL_GAP + box_w
        };
        cur.push((idx, inner));
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    rows
}

fn draw(columns: &[Column], max_width: Option<usize>) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 5, "kanban diagram")?;
    let limit = max_width.map_or(DEFAULT_WIDTH, |_| cap);
    let rows = pack_kanban_rows(columns, limit);

    let mut lines: Vec<String> = Vec::new();
    for (row_idx, row) in rows.iter().enumerate() {
        if row_idx > 0 {
            lines.push(String::new());
        }
        let rendered: Vec<(Vec<String>, usize)> = row
            .iter()
            .map(|&(idx, inner)| (render_column(&columns[idx], inner), inner + 4))
            .collect();
        let height = rendered.iter().map(|(v, _)| v.len()).max().unwrap_or(0);
        for y in 0..height {
            let mut line = String::new();
            for (c_idx, (col_lines, box_w)) in rendered.iter().enumerate() {
                if c_idx > 0 {
                    line.push_str(&" ".repeat(COL_GAP));
                }
                if let Some(s) = col_lines.get(y) {
                    line.push_str(s);
                } else {
                    line.push_str(&" ".repeat(*box_w));
                }
            }
            lines.push(line);
        }
    }
    super::lines_to_frame(lines, max_width, "kanban diagram")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_side_by_side_columns_cards_and_metadata() {
        let src = "\
kanban
  %% comment
  accTitle: Sprint board
  accDescr {
    multi line
  }
  todo[Todo]
    t1[Write tests]@{ bare, assigned: '', assigned: 'Alice', ticket: 'GH-12', priority: 'High', ignored: 'x' }
    t2[Ship PR]
  empty[Backlog]
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        assert!(text.contains("Todo"));
        assert!(text.contains("Write tests (Alice, GH-12, High)"));
        assert!(text.contains("Ship PR"));
        assert!(text.contains("Backlog"));
        assert!(text.contains("(empty)"));
    }

    #[test]
    fn wraps_columns_when_max_width_is_narrow() {
        let src =
            "kanban\n  a[Alpha Column]\n    c1[First card]\n  b[Beta Column]\n    c2[Second card]";
        let frame = mermaid_with_max_width(src, 20).unwrap();
        assert!(frame.width() <= 20);
        let text = frame.text();
        assert!(text.contains("Alpha"));
        assert!(text.contains("Beta"));
    }

    #[test]
    fn outdented_heading_starts_a_new_column() {
        let src = "kanban\n    a[Alpha]\n      c1[First]\n  b[Beta]\n    c2[Second]";
        let frame = kanban(src).expect("valid outdented kanban columns");
        let text = frame.text();
        let header = text
            .lines()
            .find(|l| l.contains("Alpha"))
            .expect("Alpha column header");
        assert!(header.contains("Beta"));
        assert!(text.contains("First") && text.contains("Second"));
        assert!(!text.contains("(empty)"));
    }

    #[test]
    fn rejects_invalid_or_empty_kanban() {
        assert!(kanban("flowchart LR\n  A-->B").is_err());
        assert!(kanban("accTitle: Early\nkanban\n  todo[Todo]").is_err());
        assert!(kanban("kanban\n").is_err());
        assert!(kanban("kanban\n  accDescr {\n  todo[Todo]").is_err());
        assert!(kanban("kanban\n  []").is_err());
        assert!(kanban("").is_err());
        assert!(kanban(&" ".repeat(crate::MAX_INPUT_BYTES + 1)).is_err());
    }
}
