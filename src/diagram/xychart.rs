// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid XY charts (`xychart-beta` / `xychart`) rendered as ASCII bar/line plots.

use super::decode;
use crate::{Frame, MAX_INPUT_BYTES, MAX_WIDTH, Result};

const BAR_WIDTH: usize = 30;

/// Draw a Mermaid `xychart-beta` diagram in printable ASCII.
pub fn xy_chart(source: &str) -> Result<Frame> {
    xychart_fitted(source, None)
}

pub(super) fn xychart_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The XY chart exceeds the 16 MiB input limit".into());
    }
    let mut reader = Reader::default();
    super::mermaid_lines(source, |number, line| reader.line(number, line))?;
    if !reader.started {
        return Err("An XY chart starts with xychart-beta or xychart".into());
    }
    if reader.series.is_empty() {
        return Err("An XY chart needs at least one bar or line series".into());
    }
    draw(&reader, max_width)
}

enum SeriesKind {
    Bar,
    Line,
}

struct Series {
    kind: SeriesKind,
    values: Vec<f64>,
}

#[derive(Default)]
struct Reader {
    started: bool,
    title: Option<String>,
    x_labels: Vec<String>,
    y_label: Option<String>,
    y_min: Option<f64>,
    y_max: Option<f64>,
    series: Vec<Series>,
}

impl Reader {
    fn line(&mut self, number: usize, raw: &str) -> Result<()> {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") {
            return Ok(());
        }
        if !self.started {
            if matches!(
                line.split_whitespace().next(),
                Some("xychart-beta" | "xychart")
            ) {
                self.started = true;
                return Ok(());
            }
            return Err(format!("Line {number}: expected xychart-beta"));
        }
        if let Some(rest) = line.strip_prefix("title ") {
            self.title = Some(clean_text(number, rest)?);
            return Ok(());
        }
        if let Some(rest) = line.strip_prefix("x-axis ") {
            if let Some(start) = rest.find('[')
                && let Some(end) = rest.rfind(']')
                && end > start
            {
                let mut labels = Vec::new();
                for part in rest[start + 1..end].split(',') {
                    let s = clean_text(number, part)?;
                    if !s.is_empty() {
                        labels.push(s);
                    }
                }
                self.x_labels = labels;
            }
            return Ok(());
        }
        if let Some(rest) = line.strip_prefix("y-axis ") {
            parse_y_axis(
                number,
                rest,
                &mut self.y_label,
                &mut self.y_min,
                &mut self.y_max,
            )?;
            return Ok(());
        }
        if let Some(rest) = line.strip_prefix("bar ") {
            let values = parse_num_list(number, rest)?;
            self.series.push(Series {
                kind: SeriesKind::Bar,
                values,
            });
            return Ok(());
        }
        if let Some(rest) = line.strip_prefix("line ") {
            let values = parse_num_list(number, rest)?;
            self.series.push(Series {
                kind: SeriesKind::Line,
                values,
            });
            return Ok(());
        }
        if line.starts_with("accTitle") || line.starts_with("accDescr") {
            return Ok(());
        }
        Err(format!(
            "Line {number}: unexpected xychart statement `{line}`"
        ))
    }
}

fn clean_text(number: usize, raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| {
            trimmed
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
        })
        .unwrap_or(trimmed);
    decode(number, unquoted)
}

fn parse_y_axis(
    number: usize,
    rest: &str,
    label: &mut Option<String>,
    y_min: &mut Option<f64>,
    y_max: &mut Option<f64>,
) -> Result<()> {
    let trimmed = rest.trim();
    let range_part = if let Some(after_q) = trimmed.strip_prefix('"') {
        if let Some(end_q) = after_q.find('"') {
            *label = Some(decode(number, &after_q[..end_q])?);
            after_q[end_q + 1..].trim()
        } else {
            return Err(format!("Line {number}: unclosed y-axis label quote"));
        }
    } else {
        trimmed
    };
    if let Some((lo, hi)) = range_part.split_once("-->") {
        let a: f64 = lo
            .trim()
            .parse()
            .map_err(|_| format!("Line {number}: invalid y-axis minimum"))?;
        let b: f64 = hi
            .trim()
            .parse()
            .map_err(|_| format!("Line {number}: invalid y-axis maximum"))?;
        if !a.is_finite() || !b.is_finite() || a >= b {
            return Err(format!("Line {number}: y-axis min must be less than max"));
        }
        *y_min = Some(a);
        *y_max = Some(b);
    } else if !range_part.is_empty() && label.is_none() {
        *label = Some(clean_text(number, range_part)?);
    }
    Ok(())
}

fn parse_num_list(number: usize, rest: &str) -> Result<Vec<f64>> {
    let body = rest
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| format!("Line {number}: expected [v1, v2, ...] series"))?;
    let mut out = Vec::new();
    for item in body.split(',') {
        let s = item.trim();
        if s.is_empty() {
            continue;
        }
        let v: f64 = s
            .parse()
            .map_err(|_| format!("Line {number}: invalid numeric value `{s}`"))?;
        if !v.is_finite() {
            return Err(format!("Line {number}: non-finite value `{s}`"));
        }
        out.push(v);
    }
    if out.is_empty() {
        return Err(format!("Line {number}: series cannot be empty"));
    }
    Ok(out)
}

fn draw(r: &Reader, max_width: Option<usize>) -> Result<Frame> {
    let cap = max_width.unwrap_or(MAX_WIDTH).min(MAX_WIDTH);
    let mut lo = r.y_min.unwrap_or(0.0);
    let mut hi = r.y_max.unwrap_or(f64::NEG_INFINITY);
    for s in &r.series {
        for &v in &s.values {
            if v < lo {
                lo = v;
            }
            if v > hi {
                hi = v;
            }
        }
    }
    if !hi.is_finite() || hi <= lo {
        hi = lo + 1.0;
    }
    let span = hi - lo;
    let count = r.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let labels: Vec<String> = (0..count)
        .map(|i| {
            r.x_labels
                .get(i)
                .cloned()
                .unwrap_or_else(|| (i + 1).to_string())
        })
        .collect();
    let label_w = labels
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(1)
        .min(16);
    let bar_w = BAR_WIDTH.min(cap.saturating_sub(label_w + 14)).max(6);

    let mut lines = Vec::new();
    if let Some(title) = &r.title {
        lines.push(title.clone());
    }
    if let Some(yl) = &r.y_label {
        lines.push(format!("{yl} ({lo:.1}..{hi:.1})"));
    }
    for (idx, lbl) in labels.iter().enumerate() {
        let mut row = format!("{lbl:>label_w$} | ");
        let mut bar_buf = vec!['.'; bar_w];
        let mut vals = Vec::new();
        for s in &r.series {
            if let Some(&v) = s.values.get(idx) {
                let frac = ((v - lo) / span).clamp(0.0, 1.0);
                let fill = (frac * bar_w as f64).round() as usize;
                match s.kind {
                    SeriesKind::Bar => {
                        for cell in bar_buf.iter_mut().take(fill.min(bar_w)) {
                            *cell = '#';
                        }
                    }
                    SeriesKind::Line => {
                        let pos = fill.saturating_sub(1).min(bar_w.saturating_sub(1));
                        bar_buf[pos] = '*';
                    }
                }
                vals.push(format!("{v:.1}"));
            }
        }
        let bar_str: String = bar_buf.into_iter().collect();
        row.push_str(&bar_str);
        row.push(' ');
        row.push_str(&vals.join("/"));
        if let Some(limit) = max_width
            && row.chars().count() > limit
        {
            row = row.chars().take(limit).collect();
        }
        lines.push(row);
    }
    Frame::from_text_padded(&lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xychart_renders_bars_and_line() {
        let src = "\
xychart-beta
  title \"Quarterly Revenue\"
  x-axis [Q1, Q2, Q3, Q4]
  y-axis \"AUD (k)\" 0 --> 100
  bar [25, 50, 75, 100]
  line [20, 60, 70, 95]
";
        let frame = xy_chart(src).unwrap();
        let text = frame.text();
        assert!(text.contains("Quarterly Revenue"), "{text}");
        assert!(text.contains("AUD (k) (0.0..100.0)"), "{text}");
        assert!(text.contains("Q1 |"), "{text}");
        assert!(text.contains('#'), "{text}");
        assert!(text.contains('*'), "{text}");
    }

    #[test]
    fn xychart_rejects_empty_series() {
        let err = xy_chart("xychart-beta\n  x-axis [Q1, Q2]").unwrap_err();
        assert!(err.contains("at least one"), "{err}");
    }
}
