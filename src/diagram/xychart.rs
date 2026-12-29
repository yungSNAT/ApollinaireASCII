// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid XY charts (`xychart-beta` / `xychart`) rendered as ASCII bar/line plots.

use super::{clean_quoted, comma_list, number_text, split_statements, strip_inline_comment};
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

/// The marks of bar series and of line series, in turn.
const BARS: &[char] = &['#', '=', '%', '&'];
const LINES: &[char] = &['*', 'o', '+', 'x'];

struct Series {
    line: bool,
    name: String,
    /// Each value, and the text beside its point.
    points: Vec<(f64, String)>,
}

#[derive(Default)]
struct Axis {
    title: String,
    range: Option<(f64, f64)>,
    names: Vec<String>,
}

#[derive(Default)]
struct Reader {
    started: bool,
    accessibility: super::Accessibility,
    title: Option<String>,
    x: Axis,
    y: Axis,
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
            .strip(number, line, super::timeline::accessibility)
        else {
            return Ok(());
        };
        if line.is_empty() {
            return Ok(());
        }
        for statement in split_statements(strip_inline_comment(line)) {
            self.statement(number, statement.trim())?;
        }
        Ok(())
    }

    fn statement(&mut self, number: usize, line: &str) -> Result<()> {
        if line.is_empty() {
            return Ok(());
        }
        let (word, rest) = line.split_once([' ', '\t']).unwrap_or((line, ""));
        let rest = rest.trim();
        match word {
            "title" if !rest.is_empty() => self.title = Some(clean_quoted(number, rest)?),
            "x-axis" if !rest.is_empty() => self.x = x_axis(number, rest)?,
            "y-axis" if !rest.is_empty() => {
                let (title, rest) = split_title(number, rest)?;
                let range = range(number, "y-axis", rest)?;
                if range.is_some_and(|(low, high)| low >= high) {
                    return Err(format!("Line {number}: y-axis min must be less than max"));
                }
                self.y = Axis {
                    title,
                    range,
                    names: Vec::new(),
                };
            }
            "bar" | "line" if !rest.is_empty() => {
                let (name, rest) = split_title(number, rest)?;
                self.series.push(Series {
                    line: word == "line",
                    name,
                    points: points(number, rest)?,
                });
            }
            _ => {
                return Err(format!(
                    "Line {number}: unexpected xychart statement `{line}`"
                ));
            }
        }
        Ok(())
    }
}

/// The title an axis or a series starts with, blank when it has none, and the text after it: a
/// `[` list, or a range such as `0 --> 10`.
fn split_title(number: usize, text: &str) -> Result<(String, &str)> {
    if let Some(quoted) = text.strip_prefix('"') {
        let (title, rest) = quoted
            .split_once('"')
            .ok_or_else(|| format!("Line {number}: the title's \" is not closed"))?;
        return Ok((clean_quoted(number, title)?, rest.trim()));
    }
    let at = if let Some(list) = text.find('[') {
        list
    } else if let Some((low, _)) = text.split_once("-->") {
        let low = low.trim_end();
        low.rfind([' ', '\t']).unwrap_or(0)
    } else {
        text.len()
    };
    Ok((clean_quoted(number, &text[..at])?, text[at..].trim()))
}

/// The ends of a range such as `0 --> 10`, if `text` is not blank.
fn range(number: usize, axis: &str, text: &str) -> Result<Option<(f64, f64)>> {
    if text.is_empty() {
        return Ok(None);
    }
    let Some((low, high)) = text.split_once("-->") else {
        return Err(format!(
            "Line {number}: `{text}` is not the {axis} range `min --> max`"
        ));
    };
    let end = |text: &str, name| {
        let value: Option<f64> = text.trim().parse().ok();
        value
            .filter(|value| value.is_finite())
            .ok_or_else(|| format!("Line {number}: invalid {axis} {name}"))
    };
    Ok(Some((end(low, "minimum")?, end(high, "maximum")?)))
}

/// The text inside the `[ ]` that `text` is.
fn list(text: &str) -> Option<&str> {
    text.strip_prefix('[')?.strip_suffix(']')
}

fn x_axis(number: usize, text: &str) -> Result<Axis> {
    let (title, rest) = split_title(number, text)?;
    let mut axis = Axis {
        title,
        ..Axis::default()
    };
    let Some(names) = list(rest) else {
        axis.range = range(number, "x-axis", rest)?;
        return Ok(axis);
    };
    for name in comma_list(names) {
        let name = clean_quoted(number, name)?;
        if name.is_empty() {
            return Err(format!("Line {number}: empty label in x-axis"));
        }
        axis.names.push(name);
    }
    Ok(axis)
}

/// The values of a series such as `[1, 2.5 "peak"]`.
fn points(number: usize, text: &str) -> Result<Vec<(f64, String)>> {
    let body = list(text).ok_or_else(|| format!("Line {number}: expected [v1, v2, ...] series"))?;
    comma_list(body)
        .map(|item| {
            if item.is_empty() {
                return Err(format!("Line {number}: empty entry in numeric series"));
            }
            let (value, label) = item.split_at(item.find('"').unwrap_or(item.len()));
            let value: f64 = value
                .trim()
                .parse()
                .map_err(|_| format!("Line {number}: invalid numeric value `{item}`"))?;
            if !value.is_finite() {
                return Err(format!("Line {number}: non-finite value `{item}`"));
            }
            Ok((value, clean_quoted(number, label)?))
        })
        .collect()
}

#[derive(Clone, Copy)]
struct RowLayout {
    lo: f64,
    span: f64,
    label_w: usize,
    bar_w: usize,
    cap: usize,
}

/// The mark of each series: bars and lines each take theirs in turn.
fn marks(series: &[Series]) -> Vec<char> {
    let mut used = [0, 0];
    series
        .iter()
        .map(|s| {
            let turn = &mut used[usize::from(s.line)];
            let marks = if s.line { LINES } else { BARS };
            *turn += 1;
            marks[(*turn - 1) % marks.len()]
        })
        .collect()
}

fn push_xy_row(
    lines: &mut Vec<String>,
    (series, marks): (&[Series], &[char]),
    points: &[Option<&(f64, String)>],
    lbl: &str,
    lay: RowLayout,
) {
    let mut bar_buf = vec!['.'; lay.bar_w];
    let mut vals = Vec::new();
    let mut drawn = Vec::new();
    for ((s, &mark), point) in series.iter().zip(marks).zip(points) {
        let Some((value, label)) = point else {
            if series.len() > 1 {
                vals.push("-".to_owned());
            }
            continue;
        };
        let frac = ((value - lay.lo) / lay.span).clamp(0.0, 1.0);
        let fill = ((frac * lay.bar_w as f64).round() as usize).min(lay.bar_w);
        drawn.push((s.line, std::cmp::Reverse(fill), mark));
        let space = if label.is_empty() { "" } else { " " };
        vals.push(format!("{}{space}{label}", number_text(*value)));
    }
    // The shorter bar is drawn over the longer one, and the lines over both.
    drawn.sort_unstable();
    for (line, std::cmp::Reverse(fill), mark) in drawn {
        if line {
            bar_buf[fill.saturating_sub(1)] = mark;
        } else {
            bar_buf[..fill].fill(mark);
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
    let inline = inline.trim_end().to_owned();
    let inline_fits = inline.chars().count() <= lay.cap;
    lines.push(if inline_fits {
        inline
    } else {
        format!("{:>w$} | {bar_str}", wrapped_lbl[0], w = lay.label_w)
    });
    for cont in &wrapped_lbl[1..] {
        lines.push(format!("{cont:>w$} |", w = lay.label_w));
    }
    if !inline_fits && !val_str.is_empty() {
        let indent = lay.label_w + 3;
        let room = lay.cap - indent;
        for part in super::graph::wrap_lines(&val_str, room) {
            lines.push(format!("{:indent$}{part}", ""));
        }
    }
}

fn check_row_limit(count: usize) -> Result<()> {
    if count > crate::MAX_HEIGHT {
        return Err(format!(
            "The xychart exceeds the {}-row limit",
            crate::MAX_HEIGHT
        ));
    }
    Ok(())
}

fn draw(r: &Reader, max_width: Option<usize>) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 10, "xychart")?;
    let min_rows = r
        .series
        .iter()
        .map(|s| s.points.len())
        .max()
        .unwrap_or(0)
        .max(r.x.names.len());
    check_row_limit(min_rows)?;
    let (mut lo, mut hi) = r.y.range.unwrap_or((0.0, f64::NEG_INFINITY));
    for (value, _) in r.series.iter().flat_map(|s| &s.points) {
        lo = lo.min(*value);
        hi = hi.max(*value);
    }
    if !hi.is_finite() || hi <= lo {
        hi = lo + 1.0;
    }
    // As in Mermaid, a series has 1 point for each name, or stands evenly from one end of the axis
    // to the other. An axis not given ends at the length of the first series.
    let first = r.series.first().map_or(1, |s| s.points.len());
    let (from, to) = r.x.range.unwrap_or((1.0, first as f64));
    let place = |at: usize, gaps: usize| {
        if r.x.names.is_empty() {
            let share = |whole: f64| whole * at as f64 / gaps as f64;
            (share(1.0), from + share(to - from))
        } else {
            (at as f64, at as f64 + 1.0)
        }
    };
    let placed: Vec<Vec<(f64, f64)>> = (r.series.iter())
        .map(|s| {
            let gaps = s.points.len().max(2) - 1;
            (0..s.points.len()).map(|at| place(at, gaps)).collect()
        })
        .collect();
    let mut rows: Vec<(f64, f64)> = placed.concat();
    rows.extend((0..r.x.names.len()).map(|at| (at as f64, 0.0)));
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.dedup_by_key(|row| row.0);
    check_row_limit(rows.len())?;
    let labels: Vec<String> = rows
        .iter()
        .map(|&(place, x)| match r.x.names.get(place as usize) {
            Some(name) => name.clone(),
            None => number_text(x),
        })
        .collect();
    let max_label_w = (cap - 10).clamp(1, 16);
    let label_w = labels
        .iter()
        .chain([&r.x.title])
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
    if !r.y.title.is_empty() {
        let (lo, hi) = (number_text(lo), number_text(hi));
        super::push_wrapped(&mut lines, &format!("{} ({lo}..{hi})", r.y.title), cap);
    }
    let marks = marks(&r.series);
    let mut series = r.series.iter().enumerate();
    // A bar and a line tell themselves apart; a name or another of either needs the key.
    if series.any(|(at, s)| !s.name.is_empty() || r.series[..at].iter().any(|t| t.line == s.line)) {
        let mut key = String::from("Key:");
        for (at, (s, mark)) in r.series.iter().zip(&marks).enumerate() {
            let slash = if at == 0 { "" } else { " /" };
            let kind = if s.line { "line" } else { "bar" };
            if s.name.is_empty() {
                key.push_str(&format!("{slash} {mark} {kind} {}", at + 1));
            } else {
                key.push_str(&format!("{slash} {mark} {}", s.name));
            }
        }
        super::push_wrapped(&mut lines, &key, cap);
    }
    if !r.x.title.is_empty() {
        for part in super::graph::wrap_lines(&r.x.title, label_w) {
            lines.push(format!("{part:>label_w$} |"));
        }
    }
    for ((place, _), lbl) in rows.iter().zip(&labels) {
        let points: Vec<_> = (r.series.iter().zip(&placed))
            .map(|(s, places)| Some(&s.points[places.iter().position(|(at, _)| at == place)?]))
            .collect();
        push_xy_row(&mut lines, (&r.series, &marks), &points, lbl, lay);
        // Too many already, which is refused below.
        if lines.len() > crate::MAX_HEIGHT {
            break;
        }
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
        assert!(text.contains("AUD (k) (0..100)"), "{text}");
        assert!(text.contains("Q1 |"), "{text}");
        assert!(text.contains('#'), "{text}");
        assert!(text.contains('*'), "{text}");

        let shifted = xy_chart(
            "xychart-beta\n  x-axis [Q1, Q2]\n  y-axis \"Temp\" 10 --> 30\n  bar [15, 25]\n  line [20, 30]\n",
        )
        .unwrap();
        let st = shifted.text();
        assert!(
            st.contains("Q1 | ########......*............... 15/20"),
            "{st}"
        );

        let mid = xychart_fitted(
            "xychart-beta\n  x-axis [Q1, Q2]\n  y-axis 0 --> 100\n  bar [50, 100]\n",
            Some(36),
        )
        .unwrap();
        let mt = mid.text();
        assert!(mt.contains("Q1 | ##########.......... 50"), "{mt}");

        let narrow = xychart_fitted(
            "xychart-beta\n  x-axis [Item1]\n  y-axis 0 --> 100\n  bar [25]\n  line [75]\n",
            Some(17),
        )
        .unwrap();
        let nt = narrow.text();
        assert!(
            nt.lines().any(|l| l.trim_end() == "Item1 | * 25/75"),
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
        let trailing = "xychart-beta\n  y-axis \"Rev\" trailing\n  bar [1]\n";
        assert_eq!(
            xy_chart(trailing).unwrap_err(),
            "Line 2: `trailing` is not the y-axis range `min --> max`"
        );
    }

    #[test]
    fn xychart_enforces_exact_max_height_row_bound() {
        let csv = |n: usize| {
            (1..=n)
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let ok = format!("xychart-beta\n  bar [{}]\n", csv(crate::MAX_HEIGHT));
        assert_eq!(xy_chart(&ok).unwrap().height(), crate::MAX_HEIGHT);

        let with_title = format!(
            "xychart-beta\n  title \"Header\"\n  bar [{}]\n",
            csv(crate::MAX_HEIGHT)
        );
        assert_eq!(
            xy_chart(&with_title).unwrap_err(),
            format!("The xychart exceeds the {}-row limit", crate::MAX_HEIGHT)
        );

        let over_series = format!("xychart-beta\n  bar [{}]\n", csv(crate::MAX_HEIGHT + 1));
        assert_eq!(
            xy_chart(&over_series).unwrap_err(),
            format!("The xychart exceeds the {}-row limit", crate::MAX_HEIGHT)
        );

        let names = (1..=crate::MAX_HEIGHT + 1)
            .map(|i| format!("c{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let over_names = format!("xychart-beta\n  x-axis [{names}]\n  bar [1]\n");
        assert_eq!(
            xy_chart(&over_names).unwrap_err(),
            format!("The xychart exceeds the {}-row limit", crate::MAX_HEIGHT)
        );

        let merged_over = format!(
            "xychart-beta\n  bar [{}]\n  line [{}]\n",
            csv(150),
            csv(151)
        );
        assert_eq!(
            xy_chart(&merged_over).unwrap_err(),
            format!("The xychart exceeds the {}-row limit", crate::MAX_HEIGHT)
        );
    }
}
