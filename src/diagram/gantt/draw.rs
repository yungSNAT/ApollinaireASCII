// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Drawing a resolved Gantt chart: task labels, bars, the dated axis and the legend.

use super::*;
use crate::diagram::graph::wrap_lines;

/// How wide a short chart's bars may grow in all, and for each unit of time.
const WIDE: i64 = 60;
const MAX_SCALE: i64 = 10;
/// How many times 52 weeks are doubled to be longer than every date Mermaid holds.
const LONGEST: u32 = 20;

/// The shortest time between ticks that is wide enough: a round part of a second, minute, hour
/// or day, or a whole number of days or weeks.
fn tick(wide: impl Fn(i64) -> bool) -> i64 {
    let parts = [1, 10, 100]
        .into_iter()
        .flat_map(|unit| [unit, 2 * unit, 5 * unit]);
    let clock = [SECOND, MINUTE]
        .into_iter()
        .flat_map(|unit| [1, 2, 5, 10, 15, 30].map(|count| count * unit));
    let hours = [1, 2, 3, 6, 12].map(|count| count * HOUR);
    let days = [DAY, 2 * DAY].into_iter();
    let weeks = (1..52).map(|count| count * 7 * DAY);
    // The last is longer than any chart.
    let years = (0..LONGEST).map(|double| (364 * DAY) << double);
    let mut times = (parts.chain(clock).chain(hours))
        .chain(days)
        .chain(weeks)
        .chain(years);
    times
        .find(|time| wide(*time))
        .unwrap_or((364 * DAY) << LONGEST)
}

/// Draw each task's bar from its start to its drawn end; `times` holds each task's start, end and
/// drawn end.
pub(super) fn draw(
    reader: &Reader,
    times: &[(i64, i64, i64)],
    max_width: Option<usize>,
) -> Result<Frame> {
    if max_width.is_some_and(|width| width < 3) {
        return Err("A Gantt chart needs a --max-width of at least 3 columns".into());
    }
    let budget = max_width.unwrap_or(MAX_WIDTH);
    let indent = |task: &Task| if task.section.is_some() { 2 } else { 0 };
    let natural = reader
        .sections
        .iter()
        .map(String::len)
        .chain(reader.tasks.iter().map(|t| indent(t) + t.name.len()))
        .max()
        .unwrap_or(0)
        .max(1);
    let label_width = natural.min(((budget - 2) / 2).max(1));
    let width = max_width.unwrap_or_else(|| DEFAULT_WIDTH.max(label_width + 21).min(MAX_WIDTH));
    let room = (width - label_width - 1) as i64;

    let first = times.iter().map(|t| t.0).min().unwrap_or(0);
    let last = times.iter().map(|t| t.1).max().unwrap_or(0);
    let span = last - first;
    let base = [DAY, HOUR, MINUTE, SECOND, 1]
        .into_iter()
        .find(|unit| {
            times
                .iter()
                .all(|t| (t.0 - first) % unit == 0 && (t.1 - first) % unit == 0)
        })
        .unwrap_or(1);
    let units = (span + base - 1) / base;
    let step = base * ((units + room - 1) / room).max(1);
    // A short chart has several columns for each unit.
    let scale = (room.min(WIDE) / units.max(1)).clamp(1, MAX_SCALE);
    let column = |at: i64| (at - first) * scale / step;
    let after = |at: i64| ((at - first) * scale + step - 1) / step;
    // A milestone or marker at the last moment gets a column of its own, room allowing.
    let point = |task: &Task, start: i64, end: i64| {
        let middle = if task.tags.vert { 0 } else { (end - start) / 2 };
        column(start + middle)
    };
    let last_point = reader
        .tasks
        .iter()
        .zip(times)
        .filter(|(task, _)| task.tags.milestone || task.tags.vert)
        .map(|(task, &(start, end, _))| point(task, start, end) + 1)
        .max()
        .unwrap_or(0);
    let columns = after(last).max(last_point.min(room)).max(1);

    let mut lines: Vec<String> = Vec::new();
    if let Some(title) = &reader.title {
        lines.extend(wrap_lines(title, width));
        lines.push(String::new());
    }
    let mut used = Tags::default();
    let mut plain = false;
    let mut section = None;
    // The columns of the markers, and the lines that hold bars.
    let (mut markers, mut rows) = (Vec::new(), Vec::new());
    for (task, &(start, end, drawn)) in reader.tasks.iter().zip(times) {
        if task.section != section {
            section = task.section;
            if let Some(index) = section {
                lines.extend(wrap_lines(&reader.sections[index], label_width));
            }
        }
        let pad = if label_width > indent(task) {
            indent(task)
        } else {
            0
        };
        let mut bar = vec![b' '; columns as usize];
        let tags = task.tags;
        if tags.milestone || tags.vert {
            let at = point(task, start, end).min(columns - 1) as usize;
            bar[at] = if tags.vert { b'|' } else { b'*' };
            if tags.vert {
                markers.push(at);
            }
        } else {
            let mark = if tags.done {
                b'#'
            } else if tags.crit {
                b'!'
            } else if tags.active {
                b'>'
            } else {
                b'='
            };
            let from = column(start).min(columns - 1);
            let to = after(drawn).clamp(from + 1, columns);
            bar[from as usize..to as usize].fill(mark);
        }
        let bar_drawn = !(tags.milestone || tags.vert);
        used.vert |= tags.vert;
        used.milestone |= tags.milestone && !tags.vert;
        used.done |= bar_drawn && tags.done;
        used.crit |= bar_drawn && !tags.done && tags.crit;
        used.active |= bar_drawn && !tags.done && !tags.crit && tags.active;
        plain |= bar_drawn && !(tags.done || tags.crit || tags.active);
        for (row, label) in wrap_lines(&task.name, label_width - pad)
            .into_iter()
            .enumerate()
        {
            let mut line = format!("{:pad$}{label:<w$}", "", w = label_width - pad);
            if row == 0 {
                rows.push(lines.len());
                line.push(' ');
                line.push_str(std::str::from_utf8(&bar).unwrap_or_default());
            }
            lines.push(line);
        }
    }

    // A marker runs down the chart behind the bars.
    markers.sort_unstable();
    markers.dedup();
    for row in rows {
        let line = std::mem::take(&mut lines[row]);
        let mut cells = line.into_bytes();
        for at in &markers {
            let cell = &mut cells[label_width + 1 + at];
            if *cell == b' ' {
                *cell = b'|';
            }
        }
        lines[row] = String::from_utf8(cells).unwrap_or_default();
    }
    // The axis: a rule with + at each labelled tick, then the labels, none overlapping.
    let mut rule = vec![b'-'; columns as usize];
    let mut labels = String::new();
    let label = |at: i64| format_axis(reader.axis_format.0, &reader.axis_format.1, at);
    let start_label = label(first)?;
    let every = tick(|time| time * scale / step > start_label.len() as i64 + 1);
    // Times of day are labelled on the hour, half hour and so on; days, from the first.
    let mut shown = String::new();
    let origin = if every < DAY {
        (first + every - 1).div_euclid(every) * every
    } else {
        first
    };
    // Each tick is at least a column after the one before.
    for tick in 0..columns {
        let time = origin + tick * every;
        if column(time) >= columns {
            break;
        }
        let (at, text) = (column(time) as usize, label(time)?);
        // A label may run past the bars, but not past the width.
        if label_width + 1 + at + text.len() > width {
            break;
        }
        // A format without the smaller parts of the time gives several ticks 1 label.
        if text != shown && (labels.is_empty() || at > labels.len() + 1) {
            rule[at] = b'+';
            labels.push_str(&format!("{:1$}", "", at - labels.len()));
            labels.push_str(&text);
            shown = text;
        }
    }
    let separate_label = labels.trim().is_empty().then(|| {
        rule[0] = b'+';
        start_label
    });
    let margin = " ".repeat(label_width + 1);
    lines.push(format!(
        "{margin}{}",
        std::str::from_utf8(&rule).unwrap_or_default()
    ));
    if let Some(label) = separate_label {
        // The axis is printable ASCII. Count its rows before allocating them.
        let rows = label.len().div_ceil(width);
        if rows > MAX_HEIGHT.saturating_sub(lines.len()) {
            return Err(format!(
                "The Gantt axis label is too long for a drawing of {MAX_HEIGHT} rows"
            ));
        }
        lines.extend(
            label
                .as_bytes()
                .chunks(width)
                .map(|part| String::from_utf8_lossy(part).into_owned()),
        );
    } else if !labels.is_empty() {
        lines.push(format!("{margin}{labels}"));
    }
    let legend: Vec<&str> = [
        (plain, "= task"),
        (used.done, "# done"),
        (used.active, "> active"),
        (used.crit, "! critical"),
        (used.milestone, "* milestone"),
        (used.vert, "| marker"),
    ]
    .into_iter()
    .filter_map(|(on, text)| on.then_some(text))
    .collect();
    lines.extend(wrap_lines(&legend.join("  "), width));
    if lines.len() > MAX_HEIGHT {
        return Err(format!(
            "The Gantt chart needs {} rows; a drawing has at most {MAX_HEIGHT}",
            lines.len()
        ));
    }
    Frame::from_text_padded(&lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::{DAY, HOUR, MINUTE, SECOND, tick};

    #[test]
    fn ticks_are_round_times() {
        let mut ticks = vec![tick(|_| true)];
        for _ in 1..98 {
            let last = ticks[ticks.len() - 1];
            ticks.push(tick(|time| time > last));
        }
        let mut round = vec![1, 2, 5, 10, 20, 50, 100, 200, 500];
        round.extend([1, 2, 5, 10, 15, 30].map(|count| count * SECOND));
        round.extend([1, 2, 5, 10, 15, 30].map(|count| count * MINUTE));
        round.extend([1, 2, 3, 6, 12, 24, 48].map(|count| count * HOUR));
        round.extend((1..=52).map(|count| count * 7 * DAY));
        round.extend([728, 1456, 2912, 5824, 11648, 23296].map(|count| count * DAY));
        assert_eq!(ticks[..round.len()], round);
        assert_eq!(tick(|_| false), 364 * 1_048_576 * DAY);
    }
}
