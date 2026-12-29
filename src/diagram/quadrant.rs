// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid quadrant charts (`quadrantChart`) rendered as a 2x2 ASCII plot with legend.

use super::{Accessibility, after_kind, clean_quoted, number_text, split_unquoted, timeline};
use crate::{Frame, MAX_INPUT_BYTES, Result};

const DEFAULT_PLOT_W: usize = 41;
const PLOT_H: usize = 13;
/// The letters that mark points on the plot.
const MARKS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// Draw a Mermaid `quadrantChart` in printable ASCII.
pub fn quadrant_chart(source: &str) -> Result<Frame> {
    super::with_front_title(source, quadrant_fitted)
}

pub(super) fn quadrant_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The quadrant chart exceeds the 16 MiB input limit".into());
    }
    let mut reader = Reader::default();
    super::mermaid_lines(source, |number, line| reader.line(number, line))?;
    if !reader.started {
        return Err("A quadrant chart starts with quadrantChart".into());
    }
    reader.accessibility.finish()?;
    draw(&reader, max_width)
}

struct Point {
    label: String,
    x: f64,
    y: f64,
}

#[derive(Default)]
struct Reader {
    started: bool,
    accessibility: Accessibility,
    title: Option<String>,
    x_low: Option<String>,
    x_high: Option<String>,
    y_low: Option<String>,
    y_high: Option<String>,
    quadrants: [Option<String>; 4],
    points: Vec<Point>,
}

impl Reader {
    fn line(&mut self, number: usize, raw: &str) -> Result<()> {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") {
            return Ok(());
        }
        if !self.started {
            let Some(rest) = after_kind(line, "quadrantChart") else {
                return Err(format!("Line {number}: expected quadrantChart"));
            };
            self.started = true;
            return self.line(number, rest);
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
            let (low, high) = split_axis(number, rest)?;
            self.x_low = Some(low);
            self.x_high = high;
            return Ok(());
        }
        if let Some(rest) = line.strip_prefix("y-axis ") {
            let (low, high) = split_axis(number, rest)?;
            self.y_low = Some(low);
            self.y_high = high;
            return Ok(());
        }
        for q in 1..=4 {
            let prefix = format!("quadrant-{q} ");
            if let Some(rest) = line.strip_prefix(&prefix) {
                self.quadrants[q - 1] = Some(clean_quoted(number, rest)?);
                return Ok(());
            }
        }
        // A class sets only colours and sizes.
        if line.starts_with("classDef ") {
            return Ok(());
        }
        if let Some((label, coords)) = split_unquoted(line, ":") {
            // `:::name` gives the point a class.
            let coords = match coords.strip_prefix("::") {
                Some(class) => class.split_once(':').map_or("", |(_, coords)| coords),
                None => coords,
            };
            if self.points.len() == crate::MAX_HEIGHT {
                return Err(format!(
                    "Line {number}: a quadrant chart has at most {} points",
                    crate::MAX_HEIGHT
                ));
            }
            let point = parse_point(number, label, coords)?;
            self.points.push(point);
            return Ok(());
        }
        Err(format!(
            "Line {number}: unexpected quadrantChart statement `{line}`"
        ))
    }
}

fn split_axis(number: usize, rest: &str) -> Result<(String, Option<String>)> {
    if let Some((a, b)) = rest.split_once("-->") {
        Ok((clean_quoted(number, a)?, Some(clean_quoted(number, b)?)))
    } else {
        Ok((clean_quoted(number, rest)?, None))
    }
}

fn parse_point(number: usize, label: &str, coords: &str) -> Result<Point> {
    let name = clean_quoted(number, label)?;
    if name.is_empty() {
        return Err(format!("Line {number}: point label is empty"));
    }
    let (body, style) = coords
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.split_once(']'))
        .ok_or_else(|| format!("Line {number}: expected [x, y] coordinates"))?;
    let style = style.trim();
    if !style.is_empty() && !style.split(',').all(|part| part.contains(':')) {
        return Err(format!(
            "Line {number}: only a style such as radius: 5 follows a point's coordinates, not '{style}'"
        ));
    }
    let (xs, ys) = body
        .split_once(',')
        .ok_or_else(|| format!("Line {number}: expected two coordinates in [x, y]"))?;
    let x: f64 = xs
        .trim()
        .parse()
        .map_err(|_| format!("Line {number}: invalid x coordinate"))?;
    let y: f64 = ys
        .trim()
        .parse()
        .map_err(|_| format!("Line {number}: invalid y coordinate"))?;
    if !x.is_finite() || !y.is_finite() || !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
        return Err(format!(
            "Line {number}: quadrant coordinates must be in 0..=1"
        ));
    }
    Ok(Point { label: name, x, y })
}

/// The plot, and a line for each point.
type Plot = (Vec<Vec<char>>, Vec<String>);

fn build_quadrant_grid(points: &[Point], inner_w: usize) -> Result<Plot> {
    let mid_x = inner_w / 2;
    let mid_y = PLOT_H / 2;
    let mut grid = vec![vec![' '; inner_w]; PLOT_H];
    for row in &mut grid {
        row[mid_x] = '|';
    }
    grid[mid_y].fill('-');
    grid[mid_y][mid_x] = '+';
    let mut legend = Vec::new();
    let last_col = inner_w - 1;
    let last_row = PLOT_H - 1;
    let mut marks = MARKS.iter();
    for pt in points {
        let col = ((pt.x * last_col as f64).round() as usize).min(last_col);
        let row = (((1.0 - pt.y) * last_row as f64).round() as usize).min(last_row);
        // Points in 1 cell share its letter.
        if !grid[row][col].is_ascii_alphabetic() {
            let mark = marks.next().ok_or_else(|| {
                format!(
                    "A quadrant chart has points in at most {} places",
                    MARKS.len()
                )
            })?;
            grid[row][col] = char::from(*mark);
        }
        let [x, y] = [pt.x, pt.y].map(number_text);
        legend.push(format!("{}: {} ({x}, {y})", grid[row][col], pt.label));
    }
    Ok((grid, legend))
}

/// Writes `name` across the top of quadrant `at`, on the first lines clear of points, if there
/// is room for it with no word broken. Mermaid numbers the quadrants from the top right,
/// anticlockwise.
fn write_name(grid: &mut [Vec<char>], at: usize, name: &str) -> bool {
    let (mid_x, mid_y) = (grid[0].len() / 2, PLOT_H / 2);
    let columns = if matches!(at, 0 | 3) {
        mid_x + 1..grid[0].len()
    } else {
        0..mid_x
    };
    let rows = if at < 2 { 0..mid_y } else { mid_y..PLOT_H };
    if name.split(' ').any(|word| word.len() > columns.len()) {
        return false;
    }
    let words = super::graph::wrap_lines(name, columns.len());
    // The line across the middle is never clear.
    let clear = |row: &Vec<char>| row[columns.clone()].iter().all(|&cell| cell == ' ');
    let Some(top) = grid[rows.clone()]
        .windows(words.len())
        .position(|lines| lines.iter().all(clear))
    else {
        return false;
    };
    for (row, text) in grid[rows.start + top..].iter_mut().zip(&words) {
        let left = columns.start + (columns.len() - text.len()) / 2;
        for (cell, ch) in row[left..].iter_mut().zip(text.chars()) {
            *cell = ch;
        }
    }
    true
}

fn draw(r: &Reader, max_width: Option<usize>) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 5, "quadrant chart")?;
    let inner_w = DEFAULT_PLOT_W.min(cap) - 2;
    let (mut grid, mut legend) = build_quadrant_grid(&r.points, inner_w)?;
    for (at, name) in r.quadrants.iter().enumerate() {
        let name = name.as_deref().unwrap_or_default();
        if !name.is_empty() && !write_name(&mut grid, at, name) {
            legend.push(format!("Quadrant {}: {name}", at + 1));
        }
    }

    let mut lines = Vec::new();
    if let Some(title) = &r.title {
        super::push_wrapped(&mut lines, title, cap);
    }
    if let Some(yh) = &r.y_high {
        super::push_wrapped(&mut lines, &format!("^ {yh}"), cap);
    }
    lines.push(format!("+{}+", "-".repeat(inner_w)));
    for row in &grid {
        let s: String = row.iter().collect();
        lines.push(format!("|{s}|"));
    }
    lines.push(format!("+{}+", "-".repeat(inner_w)));
    if let Some(yl) = &r.y_low {
        super::push_wrapped(&mut lines, &format!("v {yl}"), cap);
    }
    if let Some(xl) = &r.x_low {
        let xh = r.x_high.as_deref().unwrap_or("");
        let axis = if xh.is_empty() {
            format!("x: {xl}")
        } else {
            format!("{xl} ---> {xh}")
        };
        super::push_wrapped(&mut lines, &axis, cap);
    }
    for entry in legend {
        super::push_wrapped(&mut lines, &entry, cap);
    }
    super::lines_to_frame(lines, max_width, "quadrant chart")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quadrant_chart_renders_points_and_axes() {
        let src = "\
quadrantChart
  title Reach vs Effort
  x-axis Low Effort --> High Effort
  y-axis Low Reach --> High Reach
  quadrant-1 Quick Wins
  quadrant-2 Major Projects
  quadrant-3 Fill Ins
  quadrant-4 Thankless
  Campaign A: [0.3, 0.6]
  Campaign B: [0.8, 0.9]
";
        let frame = quadrant_chart(src).unwrap();
        let text = frame.text();
        assert!(text.contains("Reach vs Effort"), "{text}");
        assert!(text.contains("A: Campaign A (0.3, 0.6)"), "{text}");
        assert!(text.contains("B: Campaign B (0.8, 0.9)"), "{text}");
        assert!(text.contains("Low Effort ---> High Effort"), "{text}");
        let border = format!("+{}+", "-".repeat(DEFAULT_PLOT_W - 2));
        let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
        let top = lines.iter().position(|&l| l == border).expect("top border");
        let grid_rows = &lines[top + 1..top + 1 + PLOT_H];
        assert_eq!(
            grid_rows[PLOT_H / 2]
                .chars()
                .nth(1 + (DEFAULT_PLOT_W - 2) / 2),
            Some('+')
        );
        assert_eq!(grid_rows[5].chars().nth(1 + 11), Some('A'));
        assert_eq!(grid_rows[1].chars().nth(1 + 30), Some('B'));

        let edge = quadrant_chart("quadrantChart\n  Edge: [1.0, 0.0]\n").unwrap();
        let et = edge.text();
        let elines: Vec<&str> = et.lines().map(str::trim_end).collect();
        let etop = elines
            .iter()
            .position(|&l| l == border)
            .expect("edge border");
        assert_eq!(
            elines[etop + PLOT_H].chars().nth(DEFAULT_PLOT_W - 2),
            Some('A')
        );
    }

    #[test]
    fn quadrant_chart_rejects_out_of_range_coords() {
        let err = quadrant_chart("quadrantChart\n  Bad: [1.5, 0.5]").unwrap_err();
        assert!(err.contains("0..=1"), "{err}");
    }

    #[test]
    fn quadrant_chart_limits_its_points_and_wraps_its_title() {
        let mut src = String::from("quadrantChart\n");
        for i in 0..=crate::MAX_HEIGHT {
            src.push_str(&format!("  P{i}: [0.5, 0.5]\n"));
        }
        let err = quadrant_chart(&src).unwrap_err();
        assert!(err.contains("at most 256 points"), "{err}");

        let wide = format!(
            "quadrantChart\n  title {}\n  A: [0.5, 0.5]\n",
            "X".repeat(600)
        );
        let frame = quadrant_fitted(&wide, Some(40)).unwrap();
        assert!(frame.width() <= 40, "width={}", frame.width());
        assert_eq!(frame.text().matches('X').count(), 600);

        assert!(quadrant_chart(&"a".repeat(MAX_INPUT_BYTES + 1)).is_err());
        assert!(quadrant_chart("").is_err());
        assert!(quadrant_chart("notQuadrant\n").is_err());
        assert!(quadrant_chart("quadrantChart\n  bogus").is_err());
        assert!(quadrant_chart("quadrantChart\n  : [0.5, 0.5]").is_err());
        let single_axis =
            quadrant_chart("quadrantChart\n  accTitle: Demo\n  x-axis Effort\n  A: [0.2, 0.3]\n")
                .unwrap();
        assert!(single_axis.text().contains("x: Effort"));
    }
}
