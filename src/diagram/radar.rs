// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid radar charts (`radar-beta` / `radar`) drawn as multi-axis ASCII scale charts;
//! see [`radar`].

use std::collections::HashMap;

use super::clean_quoted;
use crate::{Frame, Result};

const DEFAULT_WIDTH: usize = 80;
const MARKERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// Draw a Mermaid radar chart (`radar-beta` or `radar`) in printable ASCII.
///
/// Renders each axis as a scaled horizontal ruler between `min` and `max` with curve markers
/// (`A`, `B`, ..., `*` on overlap), optional `title`, `ticks`, `graticule` and legend.
///
/// ```
/// use apollinaire_ascii::diagram::radar;
/// let chart = radar("radar-beta\n  axis A, B, C\n  curve c1{10, 20, 30}")?;
/// assert!(chart.text().contains("Range: 0..30"));
/// assert!(chart.text().contains("Legend: A=c1"));
/// # Ok::<(), String>(())
/// ```
pub fn radar(source: &str) -> Result<Frame> {
    radar_fitted(source, None)
}

pub(super) fn radar_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut reader = Reader {
        show_legend: true,
        ticks: 5,
        graticule: "circle",
        ..Reader::default()
    };
    super::parse_kind_lines(
        source,
        "radar chart",
        &["radar-beta", "radar"],
        true,
        |number, _indent, trimmed| reader.line(number, trimmed),
    )?;
    reader.finish(max_width)
}

struct Curve {
    label: String,
    values: Vec<Option<f64>>,
}

struct PendingCurve {
    start_line: usize,
    buf: String,
    depth: usize,
    in_quote: bool,
}

#[derive(Default)]
struct Reader {
    title: Option<String>,
    axis_ids: HashMap<String, usize>,
    axes: Vec<String>,
    curves: Vec<Curve>,
    show_legend: bool,
    ticks: usize,
    max: Option<f64>,
    min: Option<f64>,
    graticule: &'static str,
    pending_curve: Option<PendingCurve>,
}

impl Reader {
    fn line(&mut self, number: usize, trimmed: &str) -> Result<()> {
        if let Some(mut pending) = self.pending_curve.take() {
            pending.buf.push(' ');
            pending.buf.push_str(trimmed);
            scan_braces(number, trimmed, &mut pending.depth, &mut pending.in_quote)?;
            if pending.depth == 0 {
                return self.parse_curves(pending.start_line, &pending.buf);
            }
            self.pending_curve = Some(pending);
            return Ok(());
        }
        if let Some(rest) = trimmed.strip_prefix("title ") {
            let title = clean_quoted(number, rest)?;
            if title.is_empty() {
                return Err(format!("Line {number}: radar title cannot be empty"));
            }
            self.title = Some(title);
            return Ok(());
        }
        if let Some(rest) = trimmed.strip_prefix("axis ") {
            return self.parse_axes(number, rest);
        }
        if let Some(rest) = trimmed.strip_prefix("curve ") {
            let (mut depth, mut in_quote) = (0, false);
            scan_braces(number, rest, &mut depth, &mut in_quote)?;
            if depth != 0 {
                self.pending_curve = Some(PendingCurve {
                    start_line: number,
                    buf: rest.to_owned(),
                    depth,
                    in_quote,
                });
                return Ok(());
            }
            return self.parse_curves(number, rest);
        }
        for part in trimmed.split(',') {
            self.parse_option(number, part.trim())?;
        }
        Ok(())
    }

    fn parse_axes(&mut self, number: usize, rest: &str) -> Result<()> {
        if !self.curves.is_empty() {
            return Err(format!(
                "Line {number}: define all radar axes before curves"
            ));
        }
        for item in split_top_level(rest) {
            let (id, label) = parse_id_label(number, item, "axis")?;
            if self.axis_ids.contains_key(&id) {
                return Err(format!("Line {number}: duplicate radar axis `{id}`"));
            }
            if self.axes.len() == crate::MAX_HEIGHT {
                return Err(format!(
                    "Line {number}: a radar chart has at most {} axes",
                    crate::MAX_HEIGHT
                ));
            }
            let idx = self.axes.len();
            self.axis_ids.insert(id, idx);
            self.axes.push(label);
        }
        Ok(())
    }

    fn parse_curves(&mut self, number: usize, rest: &str) -> Result<()> {
        if self.axes.is_empty() {
            return Err(format!("Line {number}: define radar axes before curves"));
        }
        for item in split_top_level(rest) {
            let Some((head, tail)) = split_unquoted(item, '{') else {
                return Err(format!("Line {number}: radar curve needs `{{...}}` values"));
            };
            let Some(body) = tail.trim_end().strip_suffix('}') else {
                return Err(format!("Line {number}: unclosed `{{` in radar curve"));
            };
            if self.curves.len() == crate::MAX_HEIGHT {
                return Err(format!(
                    "Line {number}: a radar chart has at most {} curves",
                    crate::MAX_HEIGHT
                ));
            }
            let (_, label) = parse_id_label(number, head, "curve")?;
            let values = parse_curve_values(number, body, &self.axis_ids)?;
            self.curves.push(Curve { label, values });
        }
        Ok(())
    }

    fn parse_option(&mut self, number: usize, opt: &str) -> Result<()> {
        let mut parts = opt.split_whitespace();
        let key = parts.next().unwrap_or("");
        let val = parts
            .next()
            .ok_or_else(|| format!("Line {number}: missing value for `{key}`"))?;
        if parts.next().is_some() {
            return Err(format!("Line {number}: unexpected radar option `{opt}`"));
        }
        match (key, val) {
            ("showLegend", "true") => self.show_legend = true,
            ("showLegend", "false") => self.show_legend = false,
            ("ticks", _) => {
                let n: usize = val
                    .parse()
                    .map_err(|_| format!("Line {number}: invalid ticks `{val}`"))?;
                if n == 0 || n > 32 {
                    return Err(format!("Line {number}: ticks must be 1 to 32"));
                }
                self.ticks = n;
            }
            ("max", _) => self.max = Some(parse_finite(number, val)?),
            ("min", _) => self.min = Some(parse_finite(number, val)?),
            ("graticule", "circle") => self.graticule = "circle",
            ("graticule", "polygon") => self.graticule = "polygon",
            _ => return Err(format!("Line {number}: unknown radar option `{opt}`")),
        }
        Ok(())
    }

    fn finish(self, max_width: Option<usize>) -> Result<Frame> {
        if let Some(pending) = self.pending_curve {
            return Err(format!(
                "Line {}: unclosed `{{` in radar curve",
                pending.start_line
            ));
        }
        if self.curves.is_empty() {
            return Err("A radar chart needs at least one axis and one curve".into());
        }
        let mut data_min = f64::INFINITY;
        let mut data_max = f64::NEG_INFINITY;
        for v in self.curves.iter().flat_map(|c| c.values.iter().flatten()) {
            data_min = data_min.min(*v);
            data_max = data_max.max(*v);
        }
        let lo = self.min.unwrap_or(data_min.min(0.0));
        let mut hi = self.max.unwrap_or(data_max);
        if hi <= lo {
            if self.max.is_some() {
                return Err("Radar max must be greater than min".into());
            }
            hi = lo + 1.0;
        }
        let span = hi - lo;
        if !span.is_finite() || span == 0.0 {
            return Err("Radar value range overflows finite precision".into());
        }
        draw(&self, lo, hi, span, max_width)
    }
}

fn scan_braces(number: usize, text: &str, depth: &mut usize, in_quote: &mut bool) -> Result<()> {
    for ch in text.chars() {
        if ch == '"' {
            *in_quote = !*in_quote;
        } else if !*in_quote {
            if ch == '{' {
                *depth += 1;
            } else if ch == '}' {
                let Some(next) = depth.checked_sub(1) else {
                    return Err(format!("Line {number}: unexpected `}}` in radar curve"));
                };
                *depth = next;
            }
        }
    }
    Ok(())
}

fn split_unquoted(text: &str, delim: char) -> Option<(&str, &str)> {
    let mut in_quote = false;
    for (idx, ch) in text.char_indices() {
        if ch == '"' {
            in_quote = !in_quote;
        } else if !in_quote && ch == delim {
            return Some((&text[..idx], &text[idx + 1..]));
        }
    }
    None
}

fn split_top_level(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut depth, mut in_quote) = (0, 0usize, false);
    for (idx, ch) in text.char_indices() {
        if ch == '"' {
            in_quote = !in_quote;
        } else if !in_quote {
            match ch {
                '[' | '{' => depth += 1,
                ']' | '}' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    parts.push(text[start..idx].trim());
                    start = idx + 1;
                }
                _ => {}
            }
        }
    }
    parts.push(text[start..].trim());
    parts
}

fn parse_id_label(number: usize, raw: &str, kind: &str) -> Result<(String, String)> {
    let raw = raw.trim();
    let (id_part, label_part) = if let Some((id, rest)) = split_unquoted(raw, '[') {
        let Some(lbl) = rest.trim_end().strip_suffix(']') else {
            return Err(format!("Line {number}: unclosed `[` in radar {kind}"));
        };
        (id.trim(), Some(lbl))
    } else {
        (raw, None)
    };
    let id = clean_quoted(number, id_part)?;
    if id.is_empty() {
        return Err(format!("Line {number}: radar {kind} id cannot be empty"));
    }
    let label = match label_part {
        Some(lbl) => {
            let decoded = clean_quoted(number, lbl)?;
            if decoded.is_empty() {
                return Err(format!("Line {number}: radar {kind} label cannot be empty"));
            }
            decoded
        }
        None => id.clone(),
    };
    Ok((id, label))
}

fn parse_finite(number: usize, raw: &str) -> Result<f64> {
    let v: f64 = raw
        .trim()
        .parse()
        .map_err(|_| format!("Line {number}: invalid radar number `{raw}`"))?;
    if !v.is_finite() {
        return Err(format!("Line {number}: radar number must be finite"));
    }
    Ok(v)
}

fn parse_curve_values(
    number: usize,
    body: &str,
    axis_ids: &HashMap<String, usize>,
) -> Result<Vec<Option<f64>>> {
    let entries: Vec<&str> = split_top_level(body)
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if entries.is_empty() {
        return Err(format!(
            "Line {number}: radar curve needs at least one value"
        ));
    }
    let mut values = vec![None; axis_ids.len()];
    if entries.iter().any(|e| split_unquoted(e, ':').is_some()) {
        if entries.len() > axis_ids.len() {
            return Err(format!(
                "Line {number}: radar curve has {} values for {} axes",
                entries.len(),
                axis_ids.len()
            ));
        }
        for entry in entries {
            let Some((k, v)) = split_unquoted(entry, ':') else {
                return Err(format!(
                    "Line {number}: cannot mix keyed and positional radar values"
                ));
            };
            let key = clean_quoted(number, k)?;
            let Some(&pos) = axis_ids.get(&key) else {
                return Err(format!("Line {number}: unknown radar axis `{key}`"));
            };
            if values[pos].is_some() {
                return Err(format!("Line {number}: duplicate radar axis `{key}`"));
            }
            values[pos] = Some(parse_finite(number, v)?);
        }
    } else {
        if entries.len() != axis_ids.len() {
            return Err(format!(
                "Line {number}: radar curve has {} values for {} axes",
                entries.len(),
                axis_ids.len()
            ));
        }
        for (slot, raw) in values.iter_mut().zip(entries) {
            *slot = Some(parse_finite(number, raw)?);
        }
    }
    Ok(values)
}

fn format_num(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").unwrap_or(&s).to_owned()
}

fn draw(reader: &Reader, lo: f64, hi: f64, span: f64, max_width: Option<usize>) -> Result<Frame> {
    let width = max_width
        .unwrap_or(DEFAULT_WIDTH)
        .clamp(20, crate::MAX_WIDTH);
    let label_w = reader
        .axes
        .iter()
        .map(String::len)
        .max()
        .unwrap_or(1)
        .min(width / 3);
    let plot_w = width.saturating_sub(label_w + 16).clamp(8, 36);
    let mut lines = Vec::new();
    if let Some(title) = &reader.title {
        lines.push(title.clone());
    }
    lines.push(format!(
        "Range: {}..{} ({}, {} ticks)",
        format_num(lo),
        format_num(hi),
        reader.graticule,
        reader.ticks
    ));
    let last_col = plot_w - 1;
    for (ai, label) in reader.axes.iter().enumerate() {
        let mut track = vec![b'-'; plot_w];
        for tick in 1..reader.ticks {
            track[(tick * last_col) / reader.ticks] = b'|';
        }
        let mut occupied = vec![false; plot_w];
        let mut vals = Vec::new();
        for (ci, curve) in reader.curves.iter().enumerate() {
            let marker = MARKERS[ci % MARKERS.len()];
            if let Some(v) = curve.values[ai] {
                let norm = ((v - lo) / span).clamp(0.0, 1.0);
                let col = (norm * last_col as f64).round() as usize;
                track[col] = if occupied[col] { b'*' } else { marker };
                occupied[col] = true;
                vals.push(format!("{}={}", marker as char, format_num(v)));
            }
        }
        let shown: String = label.chars().take(label_w).collect();
        let ruler = String::from_utf8(track).unwrap_or_default();
        lines.push(format!("{shown:<label_w$} |{ruler}| {}", vals.join(", ")));
    }
    if reader.show_legend {
        let items: Vec<String> = reader
            .curves
            .iter()
            .enumerate()
            .map(|(ci, c)| format!("{}={}", MARKERS[ci % MARKERS.len()] as char, c.label))
            .collect();
        lines.push(format!("Legend: {}", items.join(", ")));
    }
    super::lines_to_frame(lines, max_width, "radar chart")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_radar_with_labels_keyed_multiline_curves_overlap_and_options() {
        let src = "\
radar-beta
  title Team Skills
  axis \"a,1\"[\"Rust], Core\"], b[Testing], c[Docs]
  curve c1[\"{Alpha\"]{80, 50.5, 90}, c3[Gamma]{10, 20, 30}
  curve c2[\"Beta\"]{
    c: 90,
    \"a,1\": 40
  }
  showLegend true, ticks 4, max 100, min 0, graticule polygon
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        let rows: Vec<&str> = text.lines().map(str::trim_end).collect();
        assert_eq!(rows[0], "Team Skills", "{text}");
        assert_eq!(rows[1], "Range: 0..100 (polygon, 4 ticks)", "{text}");
        for expected in [
            "Rust], Core |----B---|-----C--|--------|-A-------| A=80, B=10, C=40",
            "Testing     |-------B|--------|A-------|---------| A=50.5, B=20",
            "Docs        |--------|--B-----|--------|-----*---| A=90, B=30, C=90",
            "Legend: A={Alpha, B=Gamma, C=Beta",
        ] {
            assert!(text.contains(expected), "{text}");
        }
    }

    #[test]
    fn supports_radar_alias_hidden_legend_zero_range_and_max_width() {
        let zero = radar(
            "radar\naxis \"x[0]\", y\ncurve z{0, 0}\nshowLegend false, graticule circle, ticks 32",
        )
        .unwrap();
        let t = zero.text();
        assert!(t.contains("Range: 0..1 (circle, 32 ticks)"), "{t}");
        assert!(t.contains("x[0]"), "{t}");
        assert!(!t.contains("Legend:"), "{t}");

        // Non-zero lo kills `hi - lo` and `v - lo` subtraction mutants; quoted `[` and `:`
        // verify quote-aware splitting, default `showLegend true` and full keyed curve arity.
        let shifted = radar(
            "radar-beta\naxis \"a[1]\"[A], \"b:1\"[B]\ncurve c{\"a[1]\": 20, \"b:1\": 30}\nmin 10, max 30, ticks 2",
        )
        .unwrap();
        let s = shifted.text();
        assert!(s.contains("Range: 10..30 (circle, 2 ticks)"), "{s}");
        let mid_row = "A |-----------------|A-----------------| A=20";
        assert!(s.contains(mid_row), "{s}");
        assert!(s.contains("Legend: A=c"), "{s}");

        let neg = radar("radar-beta\naxis A, B\ncurve c{-5, 5}").unwrap();
        let n = neg.text();
        assert!(n.contains("Range: -5..5"), "{n}");

        // Exact boundary test: width=39, label_w="VeryLongAxisName".len().min(39/3=13)=13,
        // plot_w = (39 - (13 + 16)) = 10 -> kills label_w + 16 and width / 3 mutants.
        let fitted =
            mermaid_with_max_width("radar-beta\naxis VeryLongAxisName, B\ncurve c{5, 10}", 39)
                .unwrap();
        let f = fitted.text();
        assert!(fitted.width() <= 39);
        assert!(f.contains("VeryLongAxisN |-|-|-A-|--| A=5"), "{f}");
        assert!(f.contains("B             |-|-|-|-|-A| A=10"), "{f}");
    }

    #[test]
    fn rejects_invalid_radar_inputs() {
        for bad in [
            "flowchart LR\n  A-->B",
            "radar-beta\n",
            "radar-beta\n  axis A",
            "radar-beta\n  title \"\"",
            "radar-beta\n  axis A, A",
            "radar-beta\n  axis [\"bad\"",
            "radar-beta\n  axis \"\"",
            "radar-beta\n  axis A[\"\"]",
            "radar-beta\n  curve c1{1}",
            "radar-beta\n  axis A\n  curve c1{10}\n  axis B",
            "radar-beta\n  axis A\n  curve c1",
            "radar-beta\n  axis A\n  curve c1{1}x",
            "radar-beta\n  axis A\n  curve c1{1}}",
            "radar-beta\n  axis A\n  curve c1{\n  1",
            "radar-beta\n  axis A\n  curve c1{}",
            "radar-beta\n  axis A, B\n  curve c1{1}",
            "radar-beta\n  axis A, B\n  curve c1{A: 1, B: 2, C: 3}",
            "radar-beta\n  axis A, B\n  curve c1{A: 1, A: 2}",
            "radar-beta\n  axis A\n  curve c1{A: 1, 2}",
            "radar-beta\n  axis A\n  curve c1{Z: 1}",
            "radar-beta\n  axis A\n  curve c1{NaN}",
            "radar-beta\n  axis A\n  curve c1{nope}",
            "radar-beta\n  axis A\n  curve c1{1}\n  showLegend maybe",
            "radar-beta\n  axis A\n  curve c1{1}\n  graticule hex",
            "radar-beta\n  axis A\n  curve c1{1}\n  ticks",
            "radar-beta\n  axis A\n  curve c1{1}\n  ticks 5 extra",
            "radar-beta\n  axis A\n  curve c1{1}\n  ticks 0",
            "radar-beta\n  axis A\n  curve c1{1}\n  ticks 33",
            "radar-beta\n  axis A\n  curve c1{1}\n  ticks nope",
            "radar-beta\n  axis A\n  curve c1{1}\n  max 0, min 10",
            "radar-beta\n  axis A\n  curve c1{1e308}\n  min -1e308, max 1e308",
            "radar-beta\n  axis A\n  curve c1{1e20}\n  min 1e20",
            "radar-beta\n  axis A\n  curve c1{1}\n  unknown true",
        ] {
            assert!(radar(bad).is_err(), "{bad:?}");
        }

        let mut too_many_axes = String::from("radar-beta\n");
        for i in 0..=crate::MAX_HEIGHT {
            too_many_axes.push_str(&format!("axis a{i}\n"));
        }
        assert!(radar(&too_many_axes).is_err());

        let mut too_many_curves = String::from("radar-beta\naxis A\n");
        for i in 0..=crate::MAX_HEIGHT {
            too_many_curves.push_str(&format!("curve c{i}{{1}}\n"));
        }
        assert!(radar(&too_many_curves).is_err());
    }
}
