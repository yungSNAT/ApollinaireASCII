// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid radar charts (`radar-beta` / `radar`) drawn as multi-axis ASCII scale charts;
//! see [`radar`].

use std::collections::HashMap;

use super::{clean_quoted, number_text};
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
    super::with_front_title(source, radar_fitted)
}

pub(super) fn radar_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    super::characters::named_by_text(true);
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

/// A curve as written: its axes may come after it.
struct Written {
    number: usize,
    label: String,
    values: String,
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
    written: Vec<Written>,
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
        let max_axes = crate::MAX_HEIGHT;
        for item in split_top_level(rest) {
            let (id, label) = parse_id_label(number, item, "axis")?;
            if self.axis_ids.contains_key(&id) {
                return Err(format!("Line {number}: duplicate radar axis `{id}`"));
            }
            if self.axes.len() == max_axes {
                return Err(format!("Line {number}: at most {max_axes} radar axes"));
            }
            let idx = self.axes.len();
            self.axis_ids.insert(id, idx);
            self.axes.push(label);
        }
        Ok(())
    }

    fn parse_curves(&mut self, number: usize, rest: &str) -> Result<()> {
        let max_curves = crate::MAX_HEIGHT;
        for item in split_top_level(rest) {
            let Some((head, tail)) = split_unquoted(item, '{') else {
                return Err(format!("Line {number}: radar curve needs `{{...}}` values"));
            };
            let Some(body) = tail.trim_end().strip_suffix('}') else {
                return Err(format!("Line {number}: unclosed `{{` in radar curve"));
            };
            if self.written.len() == max_curves {
                return Err(format!("Line {number}: at most {max_curves} radar curves"));
            }
            let (_, label) = parse_id_label(number, head, "curve")?;
            self.written.push(Written {
                number,
                label,
                values: body.to_owned(),
            });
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

    fn finish(mut self, max_width: Option<usize>) -> Result<Frame> {
        if let Some(pending) = self.pending_curve {
            let line = pending.start_line;
            return Err(format!("Line {line}: unclosed `{{` in radar curve"));
        }
        if self.axes.is_empty() {
            return Err("A radar chart needs at least one axis".into());
        }
        for curve in std::mem::take(&mut self.written) {
            self.curves.push(Curve {
                values: parse_curve_values(curve.number, &curve.values, &self.axis_ids)?,
                label: curve.label,
            });
        }
        let mut data_min = f64::INFINITY;
        let mut data_max = f64::NEG_INFINITY;
        for v in self.curves.iter().flat_map(|c| c.values.iter().flatten()) {
            data_min = data_min.min(*v);
            data_max = data_max.max(*v);
        }
        if self.curves.is_empty() {
            (data_min, data_max) = (0.0, 1.0);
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
    let axis_count = axis_ids.len();
    let mut values = vec![None; axis_count];
    // An axis and its value, with a : between them or not.
    let keyed = |entry: &&str| {
        let named = !entry.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c));
        split_unquoted(entry, ':').is_some() || (named && entry.contains([' ', '\t']))
    };
    if entries.iter().any(keyed) {
        if entries.len() > axis_count {
            return Err(format!(
                "Line {number}: too many radar curve values for {axis_count} axes"
            ));
        }
        for entry in entries {
            let pair = split_unquoted(entry, ':').or_else(|| entry.rsplit_once([' ', '\t']));
            let Some((k, v)) = pair else {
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
        if entries.len() != axis_count {
            return Err(format!(
                "Line {number}: radar curve value count must match {axis_count} axes"
            ));
        }
        for (slot, raw) in values.iter_mut().zip(entries) {
            *slot = Some(parse_finite(number, raw)?);
        }
    }
    Ok(values)
}

#[derive(Clone, Copy)]
struct AxisLayout {
    lo: f64,
    span: f64,
    label_w: usize,
    plot_w: usize,
    width: usize,
}

fn build_axis_ruler(reader: &Reader, ai: usize, layout: AxisLayout) -> (String, Vec<String>) {
    let last_col = layout.plot_w - 1;
    let mut track = vec![b'-'; layout.plot_w];
    for tick in 1..reader.ticks {
        track[(tick * last_col) / reader.ticks] = b'|';
    }
    let mut occupied = vec![false; layout.plot_w];
    let mut vals = Vec::new();
    for (ci, curve) in reader.curves.iter().enumerate() {
        let marker = MARKERS[ci % MARKERS.len()];
        if let Some(v) = curve.values[ai] {
            let norm = ((v - layout.lo) / layout.span).clamp(0.0, 1.0);
            let col = (norm * last_col as f64).round() as usize;
            track[col] = if occupied[col] { b'*' } else { marker };
            occupied[col] = true;
            vals.push(format!("{}={}", marker as char, number_text(v)));
        }
    }
    (String::from_utf8(track).unwrap_or_default(), vals)
}

fn push_axis_row(
    lines: &mut Vec<String>,
    label: &str,
    ruler: &str,
    vals: &[String],
    layout: AxisLayout,
) {
    let val_str = vals.join(", ");
    let wrapped = super::graph::wrap_lines(label, layout.label_w);
    let inline = format!("{:<w$} |{ruler}| {val_str}", wrapped[0], w = layout.label_w);
    let wraps_vals = inline.chars().count() > layout.width;
    if wraps_vals {
        lines.push(format!("{:<w$} |{ruler}|", wrapped[0], w = layout.label_w));
    } else {
        lines.push(inline);
    }
    for cont in &wrapped[1..] {
        lines.push(format!(
            "{cont:<lw$} |{:pw$}|",
            "",
            lw = layout.label_w,
            pw = layout.plot_w
        ));
    }
    if wraps_vals {
        let indent = layout.label_w + 1;
        let room = layout.width - indent;
        for part in super::graph::wrap_lines(&val_str, room) {
            lines.push(format!("{:indent$}{part}", ""));
        }
    }
}

fn draw(reader: &Reader, lo: f64, hi: f64, span: f64, max_width: Option<usize>) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 12, "radar chart")?;
    let width = max_width.map_or(DEFAULT_WIDTH, |_| cap);
    let max_label = reader.axes.iter().map(String::len).max().unwrap_or(1);
    let label_w = max_label.min(width / 3);
    let plot_w = width.saturating_sub(label_w + 16).clamp(4, 36);
    let mut lines = Vec::new();
    if let Some(title) = &reader.title {
        super::push_wrapped(&mut lines, title, width);
    }
    let range = format!(
        "Range: {}..{} ({}, {} ticks)",
        number_text(lo),
        number_text(hi),
        reader.graticule,
        reader.ticks
    );
    super::push_wrapped(&mut lines, &range, width);
    let layout = AxisLayout {
        lo,
        span,
        label_w,
        plot_w,
        width,
    };
    for (ai, label) in reader.axes.iter().enumerate() {
        let (ruler, vals) = build_axis_ruler(reader, ai, layout);
        push_axis_row(&mut lines, label, &ruler, &vals, layout);
    }
    if reader.show_legend {
        let items: Vec<String> = reader
            .curves
            .iter()
            .enumerate()
            .map(|(ci, c)| format!("{}={}", MARKERS[ci % MARKERS.len()] as char, c.label))
            .collect();
        super::push_wrapped(&mut lines, &format!("Legend: {}", items.join(", ")), width);
    }
    super::lines_to_frame(lines, max_width, "radar chart")
}

#[cfg(test)]
#[path = "radar_tests.rs"]
mod tests;
