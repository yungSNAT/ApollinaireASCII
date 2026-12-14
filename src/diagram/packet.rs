// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid packet diagrams (`packet-beta` / `packet`) drawn as 32-bit ASCII header grids; see
//! [`packet`].

use super::decode;
use super::timeline::accessibility;
use crate::{Canvas, Frame, MAX_HEIGHT, MAX_INPUT_BYTES, Result};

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
    packet_fitted(source, None)
}

pub(super) fn packet_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The packet diagram exceeds the 16 MiB input limit".into());
    }
    let mut reader = Reader::default();
    super::mermaid_lines(source, |number, line| reader.line(number, line))?;
    if !reader.started {
        return Err("A packet diagram starts with packet-beta or packet".into());
    }
    if reader.in_block {
        return Err(format!(
            "The accDescr block opened on line {} is not closed",
            reader.block_line
        ));
    }
    if reader.fields.is_empty() {
        return Err("A packet diagram needs at least one bit field".into());
    }
    draw(reader.title.as_deref(), &reader.fields, max_width)
}

struct Field {
    start: usize,
    end: usize,
    label: String,
}

#[derive(Default)]
struct Reader {
    started: bool,
    in_block: bool,
    block_line: usize,
    title: Option<String>,
    next_bit: usize,
    fields: Vec<Field>,
}

impl Reader {
    fn line(&mut self, number: usize, raw: &str) -> Result<()> {
        let trimmed = raw.trim();
        if self.in_block {
            if trimmed.contains('}') {
                self.in_block = false;
            }
            return Ok(());
        }
        if trimmed.is_empty() || trimmed.starts_with("%%") {
            return Ok(());
        }
        if !self.started {
            let head = trimmed.split("%%").next().unwrap_or("").trim();
            if matches!(head, "packet-beta" | "packet") {
                self.started = true;
                return Ok(());
            }
            return Err(format!("Line {number}: expected packet-beta or packet"));
        }
        if let Some(opens_block) = accessibility(trimmed) {
            if opens_block && !trimmed.contains('}') {
                self.in_block = true;
                self.block_line = number;
            }
            return Ok(());
        }
        if let Some(rest) = trimmed.strip_prefix("title ") {
            let t = decode(number, rest.trim())?;
            if !t.is_empty() {
                self.title = Some(t);
            }
            return Ok(());
        }
        let Some((spec, raw_label)) = trimmed.split_once(':') else {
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
            let end = self
                .next_bit
                .checked_add(width - 1)
                .ok_or_else(|| format!("Line {number}: bit range overflows"))?;
            (self.next_bit, end)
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
        let label = decode(number, raw_label.trim().trim_matches('"').trim())?;
        if label.is_empty() {
            return Err(format!("Line {number}: empty packet field label"));
        }
        self.next_bit = end
            .checked_add(1)
            .ok_or_else(|| format!("Line {number}: bit index overflows"))?;
        self.fields.push(Field { start, end, label });
        Ok(())
    }
}

fn draw(title: Option<&str>, fields: &[Field], max_width: Option<usize>) -> Result<Frame> {
    let limit = max_width.unwrap_or(DEFAULT_WIDTH).min(crate::MAX_WIDTH);
    // Pick bits per row and column scale so the grid fits inside `limit` without losing structure.
    let (bits_per_row, cols_per_bit): (usize, usize) = if BITS_PER_ROW * 2 < limit {
        (BITS_PER_ROW, 2)
    } else if BITS_PER_ROW < limit {
        (BITS_PER_ROW, 1)
    } else {
        let bpr = limit.saturating_sub(1).clamp(4, BITS_PER_ROW);
        (bpr, 1)
    };
    let row_w = bits_per_row * cols_per_bit + 1;
    let max_bit = fields.iter().map(|f| f.end).max().unwrap_or(0);
    let total_rows = (max_bit / bits_per_row) + 1;
    let header_rows = usize::from(title.is_some()) + 1;
    let estimated_lines = total_rows.saturating_mul(2).saturating_add(header_rows + 1);
    if estimated_lines > MAX_HEIGHT {
        return Err(format!(
            "The packet diagram exceeds the {MAX_HEIGHT}-row limit"
        ));
    }

    let mut lines: Vec<String> = Vec::with_capacity(estimated_lines);
    if let Some(t) = title {
        lines.push(t.to_owned());
    }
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
    lines.push(ruler.into_iter().collect::<String>().trim_end().to_owned());

    let hrule = format!("+{}+", "-".repeat(row_w - 2));
    for r in 0..total_rows {
        let row_start = r * bits_per_row;
        let row_end = row_start + bits_per_row - 1;
        lines.push(hrule.clone());
        let mut cells = vec![' '; row_w];
        cells[0] = '|';
        cells[row_w - 1] = '|';
        for f in fields {
            if f.end < row_start || f.start > row_end {
                continue;
            }
            let s = f.start.max(row_start) - row_start;
            let e = f.end.min(row_end) - row_start;
            let left = s * cols_per_bit;
            let right = (e + 1) * cols_per_bit;
            cells[left] = '|';
            cells[right] = '|';
            let inner = right.saturating_sub(left + 1);
            if inner > 0 {
                let text: String = f.label.chars().take(inner).collect();
                let pad = inner.saturating_sub(text.chars().count()) / 2;
                for (i, ch) in text.chars().enumerate() {
                    cells[left + 1 + pad + i] = ch;
                }
            }
        }
        lines.push(cells.into_iter().collect());
    }
    lines.push(hrule);

    super::clip_lines(&mut lines, max_width);
    if lines.len() > MAX_HEIGHT {
        return Err(format!(
            "The packet diagram exceeds the {MAX_HEIGHT}-row limit"
        ));
    }
    let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let mut canvas = Canvas::new(width, lines.len())?;
    for (y, line) in lines.iter().enumerate() {
        let row = i32::try_from(y).map_err(|_| "packet row index overflow")?;
        canvas.text(0, row, line)?;
    }
    Ok(canvas.finish())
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
        assert!(text.contains("TCP Header"));
        assert!(text.contains("Source Port"));
        assert!(text.contains("Dest Port"));
        assert!(text.contains("Window"));
        assert!(text.contains("Checksum"));
    }

    #[test]
    fn fits_within_narrow_max_width() {
        let src = "packet\n  0-15: \"Src\"\n  16-31: \"Dst\"";
        let frame = mermaid_with_max_width(src, 40).unwrap();
        assert!(frame.width() <= 40);
        assert!(frame.text().contains("Src"));

        let narrow = mermaid_with_max_width(src, 17).unwrap();
        assert!(narrow.width() <= 17);
        assert!(narrow.text().contains("Src"));
        assert!(narrow.text().contains("Dst"));
    }

    #[test]
    fn rejects_invalid_packet_inputs() {
        assert!(packet("flowchart LR\n  A-->B").is_err());
        assert!(packet("packet-beta\n").is_err());
        assert!(packet("packet-beta\n  no-colon").is_err());
        assert!(packet("packet-beta\n  +0: \"Zero\"").is_err());
        assert!(packet("packet-beta\n  10-5: \"Backwards\"").is_err());
        assert!(packet("packet-beta\n  0-7: \"\"").is_err());
        assert!(packet("packet-beta\n  accDescr {\n  0-7: \"A\"").is_err());
        assert!(packet("packet-beta\n  18446744073709551615: \"Max\"").is_err());
        assert!(packet("packet-beta\n  1000000000: \"Huge\"").is_err());
    }
}
