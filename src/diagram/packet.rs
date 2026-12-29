// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid packet diagrams (`packet-beta` / `packet`) drawn as 32-bit ASCII header grids; see
//! [`packet`].

use super::{clean_quoted, split_unquoted, strip_inline_comment};
use crate::{Frame, MAX_HEIGHT, Result};

const BITS_PER_ROW: usize = 32;
const DEFAULT_WIDTH: usize = 80;

/// Draw a Mermaid packet diagram (`packet-beta` or `packet`) in printable ASCII.
///
/// Fields are given by inclusive bit range (`0-15: "Source Port"`), single bit (`16: "URG"`),
/// or relative width (`+8: "Flags"`), and laid out across 32-bit rows (or narrower rows when
/// `--max-width` requires).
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
    draw(title.as_deref(), &fields, max_width)
}

struct Field {
    start: usize,
    end: usize,
    label: String,
}

fn build_packet_ruler(bits_per_row: usize, cols_per_bit: usize, row_w: usize) -> String {
    let mut ruler = vec![' '; row_w];
    let step = (bits_per_row / 4).max(1);
    let mut marks = vec![0usize, bits_per_row - 1];
    let mut m = step;
    while m < bits_per_row - 1 {
        marks.push(m);
        m += step;
    }
    marks.sort_unstable();
    marks.dedup();
    for mark in marks {
        let s = mark.to_string();
        let pos = mark * cols_per_bit;
        for (i, ch) in s.chars().enumerate() {
            if pos + i < ruler.len() {
                ruler[pos + i] = ch;
            }
        }
    }
    ruler.into_iter().collect::<String>().trim_end().to_owned()
}

fn draw(title: Option<&str>, fields: &[Field], max_width: Option<usize>) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 5, "packet diagram")?;
    let limit = max_width.map_or(DEFAULT_WIDTH, |_| cap);
    let (bits_per_row, cols_per_bit) = if BITS_PER_ROW * 2 < limit {
        (BITS_PER_ROW, 2)
    } else if BITS_PER_ROW < limit {
        (BITS_PER_ROW, 1)
    } else {
        (limit - 1, 1)
    };
    let row_w = bits_per_row * cols_per_bit + 1;
    let total_rows = (fields.iter().map(|f| f.end).max().unwrap_or(0) / bits_per_row) + 1;
    let mut lines: Vec<String> = Vec::new();
    if let Some(t) = title {
        super::push_wrapped(&mut lines, t, limit);
    }
    lines.push(build_packet_ruler(bits_per_row, cols_per_bit, row_w));
    let hrule = format!("+{}+", "-".repeat(row_w - 2));
    let mut flags = vec![(false, false); fields.len()];
    for r in (0..total_rows).take(MAX_HEIGHT) {
        lines.push(hrule.clone());
        let spec = RowSpec {
            row_start: r * bits_per_row,
            bits_per_row,
            cols_per_bit,
            row_w,
        };
        push_packet_row(&mut lines, fields, spec, &mut flags);
    }
    lines.push(hrule);
    let legend_fields: Vec<&Field> = fields
        .iter()
        .zip(&flags)
        .filter(|&(_, &(in_box, want_legend))| want_legend && !in_box)
        .map(|(f, _)| f)
        .collect();
    push_packet_legend(&mut lines, &legend_fields, limit);
    super::lines_to_frame(lines, max_width, "packet diagram")
}

#[derive(Clone, Copy)]
struct RowSpec {
    row_start: usize,
    bits_per_row: usize,
    cols_per_bit: usize,
    row_w: usize,
}

fn push_packet_row(
    lines: &mut Vec<String>,
    fields: &[Field],
    spec: RowSpec,
    flags: &mut [(bool, bool)],
) {
    let row_end = spec.row_start + spec.bits_per_row - 1;
    let mut active: Vec<(usize, usize, Vec<String>)> = Vec::new();
    for (idx, f) in fields.iter().enumerate() {
        if f.end < spec.row_start || f.start > row_end {
            continue;
        }
        let left = (f.start.max(spec.row_start) - spec.row_start) * spec.cols_per_bit;
        let right = (f.end.min(row_end) - spec.row_start + 1) * spec.cols_per_bit;
        let inner = right.saturating_sub(left + 1);
        if inner > 0 {
            flags[idx].0 = true;
            active.push((left, right, super::graph::wrap_lines(&f.label, inner)));
        } else {
            flags[idx].1 = true;
            active.push((left, right, Vec::new()));
        }
    }
    let row_h = active
        .iter()
        .map(|(_, _, w)| w.len())
        .max()
        .unwrap_or(1)
        .max(1);
    for line_idx in 0..row_h {
        let mut cells = vec![' '; spec.row_w];
        cells[0] = '|';
        cells[spec.row_w - 1] = '|';
        for (left, right, wrapped) in &active {
            cells[*left] = '|';
            cells[*right] = '|';
            if let Some(text) = wrapped.get(line_idx) {
                let pad = right
                    .saturating_sub(left + 1)
                    .saturating_sub(text.chars().count())
                    / 2;
                for (i, ch) in text.chars().enumerate() {
                    cells[left + 1 + pad + i] = ch;
                }
            }
        }
        lines.push(cells.into_iter().collect());
    }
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
