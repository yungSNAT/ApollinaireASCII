// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid packet diagrams (`packet-beta` / `packet`) drawn as ASCII header grids; see
//! [`packet`].

use super::front_matter::NOT_READ;
use super::{clean_quoted, split_unquoted, strip_inline_comment};
use crate::{Frame, MAX_HEIGHT, Result};
use serde_json::Value;

const BITS_PER_ROW: usize = 32;
const DEFAULT_WIDTH: usize = 80;
/// The columns that the bits of a row share, room allowing.
const PLOT_COLS: usize = 64;

/// Draw a Mermaid packet diagram (`packet-beta` or `packet`) in printable ASCII.
///
/// Fields are given by inclusive bit range (`0-15: "Source Port"`), single bit (`16: "URG"`),
/// or relative width (`+8: "Flags"`), and laid out across 32-bit rows (or narrower rows when
/// `--max-width` requires). The first and last bit of each field are on the line above it. The
/// settings `bitsPerRow`, `showBits` and `bitOrder` of `packet` are read.
///
/// ```
/// use apollinaire_ascii::diagram::packet;
/// let pkt = packet("packet-beta\n  0-15: \"Source Port\"\n  16-31: \"Dest Port\"")?;
/// assert!(pkt.text().contains("Source Port"));
/// assert!(pkt.text().contains("Dest Port"));
/// # Ok::<(), String>(())
/// ```
pub fn packet(source: &str) -> Result<Frame> {
    super::with_front_title(source, packet_fitted)
}

pub(super) fn packet_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut title: Option<String> = None;
    let mut next_bit: usize = 0;
    let mut fields: Vec<Field> = Vec::new();
    super::parse_kind_lines(
        source,
        "packet diagram",
        &["packet-beta", "packet"],
        false,
        |number, _indent, trimmed| {
            let trimmed = strip_inline_comment(trimmed);
            if let Some(rest) = trimmed.strip_prefix("title ") {
                let t = clean_quoted(number, rest)?;
                if !t.is_empty() {
                    title = Some(t);
                }
                return Ok(());
            }
            let Some((spec, raw_label)) = split_unquoted(trimmed, ":") else {
                return Err(format!("Line {number}: expected `<bits>: <label>`"));
            };
            let spec = spec.trim();
            let (start, end) = if let Some(delta_str) = spec.strip_prefix('+') {
                let width: usize = delta_str
                    .trim()
                    .parse()
                    .map_err(|_| format!("Line {number}: invalid bit width `{spec}`"))?;
                if width == 0 {
                    return Err(format!("Line {number}: bit width must be positive"));
                }
                let end = next_bit
                    .checked_add(width - 1)
                    .ok_or_else(|| format!("Line {number}: bit range overflows"))?;
                (next_bit, end)
            } else if let Some((a, b)) = spec.split_once('-') {
                let s: usize = a
                    .trim()
                    .parse()
                    .map_err(|_| format!("Line {number}: invalid bit start `{a}`"))?;
                let e: usize = b
                    .trim()
                    .parse()
                    .map_err(|_| format!("Line {number}: invalid bit end `{b}`"))?;
                if e < s {
                    return Err(format!(
                        "Line {number}: bit range `{spec}` ends before it starts"
                    ));
                }
                (s, e)
            } else {
                let b: usize = spec
                    .parse()
                    .map_err(|_| format!("Line {number}: invalid bit index `{spec}`"))?;
                (b, b)
            };
            if start != next_bit {
                return Err(format!(
                    "Line {number}: this field starts at bit {start}; Mermaid needs it at bit {next_bit}, where the fields above it end"
                ));
            }
            let label = clean_quoted(number, &raw_label.replace("\\\"", "#34;"))?;
            next_bit = end
                .checked_add(1)
                .ok_or_else(|| format!("Line {number}: bit index overflows"))?;
            fields.push(Field { start, end, label });
            Ok(())
        },
    )?;
    if fields.is_empty() {
        return Err("A packet diagram needs at least one bit field".into());
    }
    draw(title.as_deref(), &fields, &Look::read(source)?, max_width)
}

struct Field {
    start: usize,
    end: usize,
    label: String,
}

/// What Mermaid's `packet` settings say of the drawing.
struct Look {
    bits_per_row: usize,
    numbers: bool,
    descending: bool,
}

impl Look {
    /// The settings in the front matter of `source`, and in its directives, which come after.
    fn read(source: &str) -> Result<Self> {
        let mut look = Self {
            bits_per_row: BITS_PER_ROW,
            numbers: true,
            descending: false,
        };
        // Only the front matter: the chart is read already.
        let front = super::mermaid_lines_with(
            source,
            |number, path, text| {
                let unread = match path {
                    ["config", "packet"] => text.starts_with('{') && !text.starts_with("{}"),
                    ["config", "packet", "bitsPerRow" | "showBits" | "bitOrder"] => {
                        text.is_empty() || text.starts_with(['#', '{', '[', '|', '>'])
                    }
                    _ => false,
                };
                if unread {
                    return Err(format!("Line {number}: {NOT_READ}"));
                }
                if let ["config", "packet", key] = path {
                    match text {
                        "false" | "False" | "FALSE" | "0" => look.set(key, &false.into()),
                        _ => look.set(key, &text.into()),
                    }
                }
                Ok(())
            },
            |_, _| Err(String::new()),
        );
        if let Err(error) = front
            && !error.is_empty()
        {
            return Err(error);
        }
        for directive in source.split("%%{").skip(1) {
            let text = directive.split("}%%").next().unwrap_or_default();
            for key in ["bitsPerRow", "showBits", "bitOrder"] {
                if let Some(value) = super::git_graph::directive_value(text, "packet", key) {
                    look.set(key, &value);
                }
            }
        }
        Ok(look)
    }

    /// As Mermaid does, a row length that is not a whole number above 0 is 32, and numbers are
    /// hidden by what JavaScript takes as false.
    fn set(&mut self, key: &str, value: &Value) {
        match key {
            "bitsPerRow" => {
                let text = value.as_str().and_then(|text| text.trim().parse().ok());
                self.bits_per_row = value
                    .as_f64()
                    .or(text)
                    .filter(|bits| *bits >= 1.0 && bits.fract() == 0.0)
                    .map_or(BITS_PER_ROW, |bits| bits as usize);
            }
            "showBits" => self.numbers = *value != false && *value != 0.0 && *value != "",
            "bitOrder" => self.descending = value == "descending",
            _ => {}
        }
    }

    /// The pieces of the fields in a row, whose bits are `bit_cols` columns each.
    fn pieces(&self, fields: &[Field], row: usize, bits: usize, bit_cols: usize) -> Vec<Piece> {
        let first = row * bits;
        let last = first + bits - 1;
        // Each field starts where the one before it ends.
        let from = fields.partition_point(|field| field.end < first);
        let in_row = fields[from..]
            .iter()
            .take_while(|field| field.start <= last);
        let pieces = in_row.enumerate().map(|(at, field)| {
            let (start, end) = (field.start.max(first), field.end.min(last));
            let (left, right) = (start - first, end - first + 1);
            let (left, right, outer) = if self.descending {
                (bits - right, bits - left, [end, start])
            } else {
                (left, right, [start, end])
            };
            Piece {
                field: from + at,
                left: left * bit_cols,
                right: right * bit_cols,
                bits: outer,
            }
        });
        pieces.collect()
    }
}

/// The part of a field that is in 1 row: the columns of its sides and the bits next to them.
struct Piece {
    field: usize,
    left: usize,
    right: usize,
    bits: [usize; 2],
}

fn draw(
    title: Option<&str>,
    fields: &[Field],
    look: &Look,
    max_width: Option<usize>,
) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 5, "packet diagram")?;
    let wide = look.bits_per_row.min(cap - 1) + 1;
    let limit = max_width.map_or(DEFAULT_WIDTH.max(wide), |_| cap);
    let row_bits = look.bits_per_row.min(limit - 1);
    let bit_cols = ((limit - 1).min(PLOT_COLS) / row_bits).max(1);
    let width = row_bits * bit_cols + 1;
    let last = fields.iter().map(|field| field.end).max().unwrap_or(0);
    let mut lines: Vec<String> = Vec::new();
    if let Some(t) = title {
        super::push_wrapped(&mut lines, t, limit);
    }
    // Whether each field has a part without its numbers, and 1 with its label unbroken.
    let mut shown = vec![(false, false); fields.len()];
    let mut above: Vec<Piece> = Vec::new();
    for row in (0..=last / row_bits).take(MAX_HEIGHT) {
        let pieces = look.pieces(fields, row, row_bits, bit_cols);
        let mut rule = rule(width, above.iter().chain(&pieces));
        if look.numbers {
            for piece in &pieces {
                shown[piece.field].0 |= !write_bits(&mut rule, piece);
            }
        }
        lines.push(rule.into_iter().collect());
        push_labels(&mut lines, fields, &pieces, width, &mut shown)?;
        above = pieces;
    }
    lines.push(rule(width, above.iter()).into_iter().collect());
    let listed: Vec<&Field> = (fields.iter().zip(&shown))
        .filter(|&(_, &(unnumbered, whole))| unnumbered || !whole)
        .map(|(field, _)| field)
        .collect();
    push_packet_legend(&mut lines, &listed, limit);
    super::lines_to_frame(lines, max_width, "packet diagram")
}

/// A line across the drawing with a + at each side of the pieces it touches.
fn rule<'a>(width: usize, pieces: impl Iterator<Item = &'a Piece>) -> Vec<char> {
    let mut line = vec!['-'; width];
    line[0] = '+';
    line[width - 1] = '+';
    for piece in pieces {
        line[piece.left] = '+';
        line[piece.right] = '+';
    }
    line
}

/// Writes the numbers of a piece's outer bits on the rule above it, if they fit.
fn write_bits(rule: &mut [char], piece: &Piece) -> bool {
    let inner = &mut rule[piece.left + 1..piece.right];
    let [lead, trail] = piece.bits.map(|bit| bit.to_string());
    let text = if lead == trail {
        lead
    } else {
        let gap = inner.len().saturating_sub(lead.len() + trail.len()).max(1);
        format!("{lead}{}{trail}", "-".repeat(gap))
    };
    let Some(spare) = inner.len().checked_sub(text.len()) else {
        return false;
    };
    for (cell, ch) in inner[spare / 2..].iter_mut().zip(text.chars()) {
        if ch != '-' {
            *cell = ch;
        }
    }
    true
}

/// The lines between 2 rules: each piece's label, wrapped and centred.
fn push_labels(
    lines: &mut Vec<String>,
    fields: &[Field],
    pieces: &[Piece],
    width: usize,
    shown: &mut [(bool, bool)],
) -> Result<()> {
    let mut labels = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let inner = piece.right - piece.left - 1;
        let label = &fields[piece.field].label;
        shown[piece.field].1 |= label.split(' ').all(|word| word.len() <= inner);
        labels.push(if inner > 0 {
            super::graph::wrap_lines_checked(label, inner, "packet diagram")?
        } else {
            Vec::new()
        });
    }
    let height = labels.iter().map(Vec::len).max().unwrap_or(0).max(1);
    for at in 0..height {
        let mut cells = vec![' '; width];
        cells[0] = '|';
        cells[width - 1] = '|';
        for (piece, label) in pieces.iter().zip(&labels) {
            cells[piece.left] = '|';
            cells[piece.right] = '|';
            if let Some(text) = label.get(at) {
                let pad = (piece.right - piece.left - 1 - text.len()) / 2;
                for (cell, ch) in cells[piece.left + 1 + pad..].iter_mut().zip(text.chars()) {
                    *cell = ch;
                }
            }
        }
        lines.push(cells.into_iter().collect());
    }
    Ok(())
}

fn push_packet_legend(lines: &mut Vec<String>, legend_fields: &[&Field], limit: usize) {
    if legend_fields.is_empty() {
        return;
    }
    super::push_wrapped(lines, "Fields:", limit);
    for f in legend_fields {
        let item = if f.start == f.end {
            format!("- bit {}: {}", f.start, f.label)
        } else {
            format!("- bits {}-{}: {}", f.start, f.end, f.label)
        };
        super::push_wrapped(lines, &item, limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_packet_with_ranges_relative_widths_and_title() {
        let src = "\
packet-beta
  %% TCP-like header
  accTitle: Packet
  accDescr {
    Header layout
  }
  title TCP Header
  0-15: \"Source Port\"
  16-31: \"Dest Port\"
  +16: \"Window\"
  48: \"URG\"
  49-63: \"Checksum\"
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        assert_eq!(frame.width(), 65);
        assert!(text.contains("TCP Header"));
        assert!(
            text.contains("|          Source Port          |           Dest Port           |"),
            "{text}"
        );
        assert!(text.contains("|            Window             |"), "{text}");
        assert!(text.contains("Checksum"));
    }

    #[test]
    fn fits_within_narrow_max_width() {
        let src = "packet\n  0-15: \"Src\"\n  16-31: \"Dst\"";
        let cap64 = mermaid_with_max_width(src, 64).unwrap();
        assert_eq!(cap64.width(), 33);

        let frame = mermaid_with_max_width(src, 40).unwrap();
        assert!(frame.width() <= 40);
        assert!(frame.text().contains("Src"));

        let narrow = mermaid_with_max_width(src, 17).unwrap();
        assert!(narrow.width() <= 17);
        assert!(narrow.text().contains("Src"));
        assert!(narrow.text().contains("Dst"));

        let single_bit =
            mermaid_with_max_width("packet\n  0: \"X\"\n  1-15: \"Rest\"", 17).unwrap();
        assert!(single_bit.width() <= 17);

        let last_bit = packet("packet\n  0-30: \"A\"\n  31: \"Z\"").unwrap();
        assert!(last_bit.text().contains("|Z|"), "{}", last_bit.text());
    }

    #[test]
    fn rejects_invalid_packet_inputs() {
        assert!(packet("flowchart LR\n  A-->B").is_err());
        assert!(packet("packet-beta\n").is_err());
        assert!(packet("packet-beta\n  no-colon").is_err());
        assert!(packet("packet-beta\n  +0: \"Zero\"").is_err());
        assert!(packet("packet-beta\n  10-5: \"Backwards\"").is_err());
        let blank = packet("packet-beta\n  0-7: \"\"\n  8-15: \"B\"")
            .unwrap()
            .text();
        assert!(
            blank.contains("|               |       B       |"),
            "{blank}"
        );
        assert!(packet("packet-beta\n  accDescr {\n  0-7: \"A\"").is_err());
        assert!(packet("packet-beta\n  18446744073709551615: \"Max\"").is_err());
        assert!(packet("packet-beta\n  1000000000: \"Huge\"").is_err());
    }
}
