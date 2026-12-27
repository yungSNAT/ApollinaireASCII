// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid XY charts (`xychart-beta` / `xychart`) rendered as ASCII bar/line plots.

use super::{Accessibility, clean_quoted, decode, timeline};
use crate::{Frame, MAX_INPUT_BYTES, Result};

const BAR_WIDTH: usize = 30;

/// Draw a Mermaid `xychart-beta` diagram in printable ASCII.
pub fn xy_chart(source: &str) -> Result<Frame> {
    super::with_front_title(source, xychart_fitted)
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
    reader.accessibility.finish()?;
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
    accessibility: Accessibility,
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
        let Some(line) = self
            .accessibility
            .strip(number, line, timeline::accessibility)
        else {
            return Ok(());
        };
        if line.is_empty() {
            return Ok(());
        }
        if let Some(rest) = line.strip_prefix("title ") {
            self.title = Some(clean_quoted(number, rest)?);
            return Ok(());
        }
        if let Some(rest) = line.strip_prefix("x-axis ") {
            if let Some(start) = rest.find('[')
                && let Some(end) = rest.rfind(']')
                && end > start
            {
                let mut labels = Vec::new();
                for part in rest[start + 1..end].split(',') {
                    let s = clean_quoted(number, part)?;
                    if s.is_empty() {
                        return Err(format!("Line {number}: empty label in x-axis"));
                    }
                    labels.push(s);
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
        Err(format!(
            "Line {number}: unexpected xychart statement `{line}`"
        ))
    }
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
        *label = Some(clean_quoted(number, range_part)?);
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
            return Err(format!("Line {number}: empty entry in numeric series"));
        }
        let v: f64 = s
            .parse()
            .map_err(|_| format!("Line {number}: invalid numeric value `{s}`"))?;
        if !v.is_finite() {
            return Err(format!("Line {number}: non-finite value `{s}`"));
        }
        out.push(v);
    }
    Ok(out)
}

#[derive(Clone, Copy)]
struct RowLayout {
    lo: f64,
    span: f64,
    label_w: usize,
    bar_w: usize,
    cap: usize,
}

fn push_xy_row(lines: &mut Vec<String>, series: &[Series], idx: usize, lbl: &str, lay: RowLayout) {
    let mut bar_buf = vec!['.'; lay.bar_w];
    let mut vals = Vec::new();
    for s in series {
        if let Some(&v) = s.values.get(idx) {
            let frac = ((v - lay.lo) / lay.span).clamp(0.0, 1.0);
            let fill = (frac * lay.bar_w as f64).round() as usize;
            match s.kind {
                SeriesKind::Bar => {
                    for cell in bar_buf.iter_mut().take(fill.min(lay.bar_w)) {
                        *cell = '#';
                    }
                }
                SeriesKind::Line => {
                    let pos = fill.saturating_sub(1);
                    bar_buf[pos] = '*';
                }
            }
            vals.push(format!("{v:.1}"));
        }
    }
    let bar_str: String = bar_buf.into_iter().collect();
    let val_str = vals.join("/");
    let wrapped_lbl = super::graph::wrap_lines(lbl, lay.label_w);
    let inline = format!(
        "{:>w$} | {bar_str} {val_str}",
        wrapped_lbl[0],
        w = lay.label_w
    );
    let inline_fits = inline.chars().count() <= lay.cap;
    lines.push(if inline_fits {
        inline
    } else {
        format!("{:>w$} | {bar_str}", wrapped_lbl[0], w = lay.label_w)
    });
    for cont in &wrapped_lbl[1..] {
        lines.push(format!("{cont:>w$} |", w = lay.label_w));
    }
    if !inline_fits {
        let indent = lay.label_w + 3;
        let room = lay.cap - indent;
        for part in super::graph::wrap_lines(&val_str, room) {
            lines.push(format!("{:indent$}{part}", ""));
        }
    }
}

fn draw(r: &Reader, max_width: Option<usize>) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 10, "xychart")?;
    let mut lo = r.y_min.unwrap_or(0.0);
    let mut hi = r.y_max.unwrap_or(f64::NEG_INFINITY);
    for s in &r.series {
        for &v in &s.values {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    if !hi.is_finite() || hi <= lo {
        hi = lo + 1.0;
    }
    let count = r.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let labels: Vec<String> = (0..count)
        .map(|i| {
            r.x_labels
                .get(i)
                .cloned()
                .unwrap_or_else(|| (i + 1).to_string())
        })
        .collect();
    let max_label_w = (cap - 10).clamp(1, 16);
    let label_w = labels
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(1)
        .min(max_label_w);
    let bar_w = BAR_WIDTH.min(cap.saturating_sub(label_w + 14)).max(1);
    let lay = RowLayout {
        lo,
        span: hi - lo,
        label_w,
        bar_w,
        cap,
    };

    let mut lines = Vec::new();
    if let Some(title) = &r.title {
        super::push_wrapped(&mut lines, title, cap);
    }
    if let Some(yl) = &r.y_label {
        super::push_wrapped(&mut lines, &format!("{yl} ({lo:.1}..{hi:.1})"), cap);
    }
    for (idx, lbl) in labels.iter().enumerate() {
        push_xy_row(&mut lines, &r.series, idx, lbl, lay);
    }
    super::lines_to_frame(lines, max_width, "xychart")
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

        let shifted = xy_chart(
            "xychart-beta\n  x-axis [Q1, Q2]\n  y-axis \"Temp\" 10 --> 30\n  bar [15, 25]\n  line [20, 30]\n",
        )
        .unwrap();
        let st = shifted.text();
        assert!(
            st.contains("Q1 | ########......*............... 15.0/20.0"),
            "{st}"
        );

        let mid = xychart_fitted(
            "xychart-beta\n  x-axis [Q1, Q2]\n  y-axis 0 --> 100\n  bar [50, 100]\n",
            Some(36),
        )
        .unwrap();
        let mt = mid.text();
        assert!(mt.contains("Q1 | ##########.......... 50.0"), "{mt}");

        let narrow = xychart_fitted(
            "xychart-beta\n  x-axis [Item1]\n  y-axis 0 --> 100\n  bar [25]\n  line [75]\n",
            Some(17),
        )
        .unwrap();
        let nt = narrow.text();
        assert!(
            nt.lines().any(|l| l.trim_end() == "        25.0/75.0"),
            "{nt}"
        );
    }

    #[test]
    fn xychart_rejects_empty_series() {
        let err = xy_chart("xychart-beta\n  x-axis [Q1, Q2]").unwrap_err();
        assert!(err.contains("at least one"), "{err}");
        let empty_val = xy_chart("xychart-beta\n  bar [10,,30]").unwrap_err();
        assert!(empty_val.contains("empty entry"), "{empty_val}");
        let empty_lbl = xy_chart("xychart-beta\n  x-axis [Q1,,Q3]\n  bar [1,2,3]").unwrap_err();
        assert!(empty_lbl.contains("empty label"), "{empty_lbl}");
        let wide = format!(
            "xychart-beta\n  title \"{}\"\n  y-axis \"{}\" 0 --> 10\n  bar [5]\n",
            "T".repeat(600),
            "Y".repeat(600)
        );
        let frame = xychart_fitted(&wide, Some(36)).unwrap();
        assert!(frame.width() <= 36, "width={}", frame.width());

        assert!(xy_chart(&"a".repeat(MAX_INPUT_BYTES + 1)).is_err());
        assert!(xy_chart("").is_err());
        assert!(xy_chart("notXY\n").is_err());
        assert!(xy_chart("xychart-beta\n  bogus").is_err());
        assert!(xy_chart("xychart-beta\n  y-axis \"unclosed\n  bar [1]").is_err());
        assert!(xy_chart("xychart-beta\n  y-axis 10 --> 5\n  bar [1]").is_err());
        assert!(xy_chart("xychart-beta\n  bar [NaN]").is_err());
        let edge = xy_chart(
            "xychart\n  accTitle: Demo\n  x-axis plain\n  y-axis Revenue\n  bar [-5, 0]\n  line [-5]\n",
        )
        .unwrap();
        assert!(edge.text().contains("Revenue"));
        let flat = xy_chart("xychart-beta\n  bar [0]\n").unwrap();
        assert!(flat.text().contains("1 |"));
        let quoted_only = xy_chart("xychart-beta\n  y-axis \"Rev\" trailing\n  bar [1]\n").unwrap();
        assert!(quoted_only.text().contains("Rev"));
    }
}
