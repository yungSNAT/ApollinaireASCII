// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Kanban boards (`kanban`) drawn as side-by-side (or wrapped) ASCII columns; see
//! [`kanban`].

use super::flowchart::entries;
use super::front_matter::entry;
use super::graph::wrap_lines;
use super::mindmap::{CLOSES, OPENS, label};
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
    let mut reader = Reader::default();
    super::parse_kind_lines(
        source,
        "kanban diagram",
        &["kanban"],
        true,
        |number, indent, line| reader.line(number, indent, line),
    )?;
    if let Some(open) = reader.open {
        return Err(unclosed(open.number));
    }
    if reader.columns.is_empty() {
        return Err("A kanban diagram needs at least one column".into());
    }
    draw(&reader.columns, max_width)
}

struct Column {
    title: Vec<String>,
    cards: Vec<Vec<String>>,
}

/// What a node's text is inside of.
#[derive(Clone, Copy, PartialEq)]
enum Within {
    Shape,
    QuotedShape,
    Data,
    QuotedData,
}

/// A node, as far as it is read: a shape's text and an `@{ }` may run over several lines.
struct Open {
    number: usize,
    indent: usize,
    text: String,
    rows: usize,
    within: Option<Within>,
    /// Where the `@{` starts.
    data: Option<usize>,
}

impl Open {
    fn read(&mut self, line: &str) {
        let mut rest = line;
        while !rest.is_empty() {
            let ends: &[char] = match self.within {
                None => &['(', '[', ')', '{', '}', '@'],
                Some(Within::Shape) => &[')', ']', '(', '}'],
                Some(Within::Data) => &['}', '"'],
                Some(_) => &['"'],
            };
            let Some(at) = rest.find(ends) else {
                break;
            };
            let from = &rest[at..];
            let mut taken = 1;
            self.within = match self.within {
                None if from.starts_with("@{") => {
                    let start = self.text.len() + line.len() - from.len();
                    self.data.get_or_insert(start);
                    taken = 2;
                    Some(Within::Data)
                }
                None => OPENS
                    .iter()
                    .find(|open| from.starts_with(**open))
                    .map(|open| {
                        taken = open.len();
                        if from[taken..].starts_with('"') {
                            taken += 1;
                            Within::QuotedShape
                        } else {
                            Within::Shape
                        }
                    }),
                Some(Within::Shape) => {
                    let close = CLOSES.iter().find(|close| from.starts_with(**close));
                    taken = close.map_or(1, |close| close.len());
                    None
                }
                // The shape's own bracket follows.
                Some(Within::QuotedShape) => Some(Within::Shape),
                Some(Within::Data) if from.starts_with('}') => None,
                Some(Within::Data) => Some(Within::QuotedData),
                Some(Within::QuotedData) => Some(Within::Data),
            };
            rest = &from[taken..];
        }
        self.text.push_str(line);
        self.rows += 1;
    }
}

fn unclosed(number: usize) -> String {
    format!("Line {number}: the shape or @{{ }} opened here is not closed")
}

#[derive(Default)]
struct Reader {
    /// The least indent of a column so far.
    base: Option<usize>,
    columns: Vec<Column>,
    open: Option<Open>,
}

impl Reader {
    fn line(&mut self, number: usize, indent: usize, line: &str) -> Result<()> {
        let mut open = match self.open.take() {
            Some(mut open) => {
                open.text.push('\n');
                open
            }
            // An icon or a class, which text does not show.
            None if line.starts_with("::") => return Ok(()),
            None => Open {
                number,
                indent,
                text: String::new(),
                rows: 0,
                within: None,
                data: None,
            },
        };
        open.read(line);
        if open.within.is_none() {
            return self.node(&open);
        }
        if open.rows == crate::MAX_HEIGHT {
            return Err(unclosed(open.number));
        }
        self.open = Some(open);
        Ok(())
    }

    fn node(&mut self, open: &Open) -> Result<()> {
        let (text, data) = open.text.split_at(open.data.unwrap_or(open.text.len()));
        let mut lines = label(open.number, text.trim())?;
        if !data.is_empty() {
            lines = with_data(open.number, lines, data)?;
        }
        if self.base.is_none_or(|base| open.indent <= base) {
            self.base = Some(open.indent);
            self.columns.push(Column {
                title: lines,
                cards: Vec::new(),
            });
        } else if let Some(column) = self.columns.last_mut() {
            column.cards.push(lines);
        }
        Ok(())
    }
}

/// `lines` with what the node's `@{ }` says to draw: its label, ticket, assignee and priority.
fn with_data(number: usize, mut lines: Vec<String>, data: &str) -> Result<Vec<String>> {
    let (data, after) = data[2..].rsplit_once('}').unwrap_or((data, ""));
    let after = after.trim();
    if !after.is_empty() && !after.starts_with("%%") {
        return Err(format!(
            "Line {number}: '{after}' follows the node's @{{ }}"
        ));
    }
    // As in Mermaid, a line break in double quotes is one in the text, and other data over several
    // lines has 1 entry a line.
    let quoted = |(at, part): (usize, &str)| match at % 2 {
        0 => part.to_owned(),
        _ => part.replace('\n', "<br>"),
    };
    let data: Vec<String> = data.split('"').enumerate().map(quoted).collect();
    let data = data.join("\"");
    let rows = data.contains('\n');
    let parts = if rows {
        data.split('\n').collect()
    } else {
        entries(&data)
    };
    let mut tags = Vec::new();
    for part in parts.into_iter().map(str::trim) {
        // On 1 line a key may have no value.
        if part.is_empty() || part.starts_with('#') || !rows && !part.contains(':') {
            continue;
        }
        let (key, value) = entry(part).ok_or_else(|| {
            format!(
                "Line {number}: the node's data is read only as key: text entries, not '{part}'"
            )
        })?;
        if value.is_empty() || !matches!(key, "label" | "ticket" | "assigned" | "priority") {
            continue;
        }
        let text = super::split_breaks(number, &value)?
            .into_iter()
            .map(|line| super::decode(number, line.trim()))
            .collect::<Result<Vec<_>>>()?;
        if key == "label" {
            lines = text;
        } else {
            tags.push(text.join(" "));
        }
    }
    if let (Some(last), false) = (lines.last_mut(), tags.is_empty()) {
        *last = format!("{last} ({})", tags.join(", "));
    }
    Ok(lines)
}

fn render_column(col: &Column, inner_w: usize) -> Vec<String> {
    let border = format!("+{}+", "-".repeat(inner_w + 2));
    let mut out = Vec::new();
    out.push(border.clone());
    for line in col.title.iter().flat_map(|line| wrap_lines(line, inner_w)) {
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
            for line in card.iter().flat_map(|line| wrap_lines(line, inner_w)) {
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
            let lines = c.cards.iter().flatten().chain(&c.title);
            let mut w = lines.map(String::len).max().unwrap_or(0);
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
