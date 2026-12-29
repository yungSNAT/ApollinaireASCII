// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid sequence diagrams drawn as participant boxes over lifelines, with messages as
//! arrows between them; see [`sequence`].

use super::graph::{check_max_width, check_text_height, wrap_lines};
use crate::{Canvas, Frame, MAX_HEIGHT, MAX_INPUT_BYTES, MAX_WIDTH, Result};

mod read;
use read::Reader;

/// The narrowest participant box and the gap between boxes take 8 columns, so 64 fill the
/// 512-column limit.
const MAX_PARTICIPANTS: usize = 64;
/// Each drawn statement takes at least one row.
const MAX_EVENTS: usize = MAX_HEIGHT;
/// Blank columns between neighbouring participants' boxes and notes.
const GAP: usize = 2;

#[derive(Clone, Copy)]
enum Place {
    Left,
    Right,
    Over,
}

#[derive(Clone, Copy)]
struct Arrow {
    from: usize,
    to: usize,
    /// `-` for a solid line, `.` for a dotted one.
    stroke: u8,
    /// The arrowheads at `from` and at `to`, as drawn pointing right: `>`, `x`, `)`, or `\` or `/`
    /// for half of one.
    tail: Option<u8>,
    head: Option<u8>,
    /// Whether the lifelines of `from` and `to` have a dot where it meets them.
    dots: (bool, bool),
    /// The participant whose box this message brings in, or ends on.
    boxed: Option<usize>,
    creates: bool,
}

/// A `box` round neighbouring participants.
struct Lane {
    title: String,
    first: usize,
    last: usize,
}

enum Event {
    Message(Arrow, String),
    Note {
        first: usize,
        last: usize,
        place: Place,
        text: String,
    },
    /// A block's first line: its kind and text.
    Open(String),
    /// A block's `else`, `and` or `option` line.
    Divide(String),
    End,
}

/// Each text holds a line feed at each of its line breaks.
struct Diagram {
    labels: Vec<String>,
    events: Vec<Event>,
    lanes: Vec<Lane>,
}

enum WrappedEvent {
    Message(Arrow, Vec<String>),
    Note {
        first: usize,
        last: usize,
        place: Place,
        lines: Vec<String>,
    },
    Open(Vec<String>),
    Divide(Vec<String>),
    End,
}

struct WrappedDiagram {
    labels: Vec<Vec<String>>,
    events: Vec<WrappedEvent>,
    /// The lines of each `box`'s title and its first and last participants.
    lanes: Vec<(Vec<String>, usize, usize)>,
}

impl WrappedDiagram {
    /// `wrap` is the widest a name, message or note may be, and the widest the drawing may be,
    /// which is all that a block's text keeps to.
    fn from_diagram(diagram: &Diagram, wrap: Option<(usize, usize)>) -> Self {
        let mut depth = 0;
        let wrap_non_empty = |text: &str| {
            let lines = text.split('\n');
            match wrap {
                Some((width, _)) => lines.flat_map(|line| wrap_lines(line, width)).collect(),
                None => lines.map(str::to_owned).collect(),
            }
        };
        let wrap_opt = |text: &str| {
            if text.is_empty() {
                Vec::new()
            } else {
                wrap_non_empty(text)
            }
        };
        // A frame loses 2 columns a side to each one around it, and `+-[` and `]-+` take 6.
        let wrap_block = |text: &str, depth: usize| match wrap {
            Some((_, limit)) => wrap_lines(text, limit.saturating_sub(4 * depth + 2)),
            None => vec![text.to_owned()],
        };
        Self {
            labels: diagram.labels.iter().map(|l| wrap_non_empty(l)).collect(),
            events: diagram
                .events
                .iter()
                .map(|event| match event {
                    Event::Message(arrow, text) => WrappedEvent::Message(*arrow, wrap_opt(text)),
                    Event::Note {
                        first,
                        last,
                        place,
                        text,
                    } => WrappedEvent::Note {
                        first: *first,
                        last: *last,
                        place: *place,
                        lines: wrap_non_empty(text),
                    },
                    Event::Open(label) => {
                        depth += 1;
                        WrappedEvent::Open(wrap_block(label, depth))
                    }
                    Event::Divide(label) => WrappedEvent::Divide(wrap_block(label, depth)),
                    Event::End => {
                        depth -= 1;
                        WrappedEvent::End
                    }
                })
                .collect(),
            lanes: diagram
                .lanes
                .iter()
                .map(|lane| (wrap_non_empty(&lane.title), lane.first, lane.last))
                .collect(),
        }
    }
}

/// Draw a Mermaid sequence diagram as participant boxes, lifelines and arrows in printable
/// ASCII.
///
/// The source starts with `sequenceDiagram` and may sit inside one Markdown code block fenced
/// with ```` ``` ```` or `~~~`. Statements end at a line end or `;`; lines starting `%%` are
/// comments, and keywords may be in any letter case.
///
/// - Participants are drawn in the order they first appear. A name may hold spaces and any
///   punctuation but `<`, `>`, `:`, `,`, `;`, `@`, `+`, `()`, `--`, `-x` and `-)`. It starts with
///   none of `/`, `\`, `(`, `)`, `#` and `-`, nor with a word Mermaid keeps for itself and more
///   after it (`End User`), and does not end with `-`. `participant A` or `actor A` names one
///   early, and `as` gives a name of 1 word other text: `participant A as Alice`. Both are drawn
///   as the same box, at the top and again at the bottom.
/// - `title Text` draws the text above the diagram.
/// - `participant A@{ "type": "database", "alias": "Store" }` is drawn as the same box too.
///   `box Colour Title` up to its `end` draws a frame round the participants named in it.
/// - `create participant B` draws the box where the next message, which goes to it, arrives.
///   `destroy B` ends it at the next message, which comes from it or goes to it.
/// - Messages `A->>B: text`: `->>` and `-->>` end in `>`, `-x` and `--x` in `x`, `-)` and
///   `--)` in `)`, `<<->>` and `<<-->>` have a head at both ends, and `->` and `-->` have
///   none. A half head such as `-|\`, `--|/`, `-\\`, `/|-` or `//--` ends in the `\` or `/` it is
///   written with. `()` at either end puts a dot, `o`, on the lifeline there. A doubled `-`
///   draws a dotted line of `.`. The text is optional and sits above the arrow beside the sender,
///   clear of other lifelines; a message to its sender loops back to its own lifeline. `+` or `-`
///   before the receiver, and `activate` and `deactivate` statements, are read but draw no
///   activation bar.
/// - `autonumber` numbers the messages after it, counting those before it, from any start and by
///   any step it gives. `autonumber off` stops.
/// - The text of a participant, message or note breaks at `<br>`, `<br/>`, `<br />` or `</br>`;
///   in a block's text, which takes 1 line, the break is a space.
/// - Text may hold entity codes: `#59;` (any decimal code for a printable ASCII character)
///   and HTML names such as `#quot;`, `#amp;` or `#nbsp;` (a space), as in
///   [`flowchart`](super::flowchart); a `;` inside one does not end the statement, and a
///   hexadecimal code such as `#x3B;` or a decimal code naming no character is refused.
/// - Notes: `Note right of A: text`, `Note left of A: text`, `Note over A: text` and
///   `Note over A,B: text`.
/// - Blocks `loop`, `opt`, `alt` with `else`, `par` with `and`, `critical` with `option`
///   and `break`, each closed by `end`, are framed with their kind and text. `rect` blocks
///   are read but not drawn: they only colour a background. `accTitle` and `accDescr` are
///   skipped.
///
/// `link`, `links`, `properties` and `details` give a menu that opens on a click, and draw nothing.
/// Other entities, comments starting with `#` and any other syntax are refused
/// with their line number.
/// A `#` later in a line is drawn, where Mermaid drops it and what follows. Lines drawn later
/// cover earlier ones where they cross. At most 64 participants and 256 drawn statements, and the
/// drawing must fit 512 columns by 256 rows.
///
/// ```
/// use apollinaire_ascii::diagram::sequence;
/// let chart = sequence("sequenceDiagram\n  Alice->>Bob: Hi\n  Bob-->>Alice: Hello")?;
/// assert_eq!(
///     chart.text(),
///     [
///         "+-------+  +-----+",
///         "| Alice |  | Bob |",
///         "+---+---+  +--+--+",
///         "    |   Hi    |   ",
///         "    |-------->|   ",
///         "    |  Hello  |   ",
///         "    |<........|   ",
///         "+---+---+  +--+--+",
///         "| Alice |  | Bob |",
///         "+-------+  +-----+",
///     ]
///     .join("\n")
/// );
/// # Ok::<(), String>(())
/// ```
pub fn sequence(source: &str) -> Result<Frame> {
    super::with_front_title(source, sequence_fitted)
}

pub(super) fn sequence_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The sequence diagram exceeds the 16 MiB input limit".into());
    }
    let mut reader = Reader::default();
    super::mermaid_lines(source, |number, line| reader.line(number, line))?;
    let title = reader.title.take();
    let frame = render(reader, max_width)?;
    super::prepend_title(frame, title.as_deref(), max_width, "sequence diagram")
}

/// Preserve the source line and literal semicolons in each translated ZenUML statement.
pub(super) fn translated(
    statements: &[(usize, String)],
    max_width: Option<usize>,
) -> Result<Frame> {
    let mut reader = Reader::default();
    reader.line(1, "sequenceDiagram")?;
    for (number, statement) in statements {
        if statement == "finally" {
            reader.open_block(*number, "finally", "")?;
        } else {
            // ZenUML shows a `<br>` as text, which its entity code keeps it as.
            reader.statement(*number, &statement.replace('<', "#lt;"))?;
        }
    }
    render(reader, max_width)
}

fn render(reader: Reader, max_width: Option<usize>) -> Result<Frame> {
    let diagram = reader.finish()?;
    let Some(limit) = max_width else {
        return layout(&WrappedDiagram::from_diagram(&diagram, None), GAP);
    };
    check_max_width(limit)?;
    if let Ok(frame) = layout(&WrappedDiagram::from_diagram(&diagram, None), GAP)
        && frame.width() <= limit
    {
        return Ok(frame);
    }
    for event in &diagram.events {
        if let Event::Open(text) | Event::Divide(text) = event {
            check_text_height(text, limit, "sequence diagram")?;
        }
    }
    let max_text = diagram
        .labels
        .iter()
        .map(String::len)
        .chain(diagram.events.iter().filter_map(|e| match e {
            Event::Message(_, text) | Event::Note { text, .. } => Some(text.len()),
            Event::Open(_) | Event::Divide(_) | Event::End => None,
        }))
        .chain(diagram.lanes.iter().map(|lane| lane.title.len()))
        .max()
        .unwrap_or(1)
        .max(1);
    let mut lo = 1usize;
    let mut hi = max_text.min(limit);
    let mut best: Option<Frame> = None;
    while lo <= hi {
        let mid = usize::midpoint(lo, hi);
        match layout(
            &WrappedDiagram::from_diagram(&diagram, Some((mid, limit))),
            1,
        ) {
            Ok(frame) if frame.width() <= limit => {
                best = Some(frame);
                lo = mid + 1;
            }
            Ok(_) => {
                if mid == 1 {
                    break;
                }
                hi = mid - 1;
            }
            Err(_) => lo = mid + 1,
        }
    }
    best.ok_or_else(|| format!("The sequence diagram cannot fit within {limit} columns"))
}

// ---- Layout ----

/// The cells a box `width` wide reaches left and right of its centre column.
fn halves(width: usize) -> (usize, usize) {
    let left = (width - 1) / 2;
    (left, width - 1 - left)
}

/// The arrowhead `head` pointing left.
fn leftward(head: u8) -> u8 {
    match head {
        b'>' => b'<',
        b')' => b'(',
        other => other,
    }
}

/// The lifeline next to the sender's on the receiver's side. A message's text sits between the
/// 2, so no other lifeline runs through it.
fn beside(from: usize, to: usize) -> usize {
    if to > from { from + 1 } else { from - 1 }
}

fn max_line_len(lines: &[String]) -> usize {
    lines.iter().map(String::len).max().unwrap_or(0)
}

/// The rows of a message's own box, `height` high, above and below its arrow.
fn box_rows(arrow: Arrow, height: usize) -> (usize, usize) {
    match arrow.boxed {
        Some(_) => ((height - 1) / 2, height / 2),
        None => (0, 0),
    }
}

fn rows(event: &WrappedEvent, box_height: usize) -> usize {
    match event {
        WrappedEvent::Message(arrow, lines) if arrow.from == arrow.to => lines.len().max(3),
        WrappedEvent::Message(arrow, lines) => {
            let (above, below) = box_rows(*arrow, box_height);
            lines.len().max(above) + 1 + below
        }
        WrappedEvent::Note { lines, .. } => lines.len() + 2,
        WrappedEvent::Open(lines) | WrappedEvent::Divide(lines) => lines.len(),
        WrappedEvent::End => 1,
    }
}

fn draw_multiline_box(
    canvas: &mut Canvas,
    (x0, y0): (i32, i32),
    (x1, y1): (i32, i32),
    lines: &[String],
) -> Result<()> {
    if lines.len() == 1 {
        return canvas.diagram_box((x0, y0), (x1, y1), &lines[0]);
    }
    canvas.diagram_box((x0, y0), (x1, y1), "")?;
    let inner = (x1 - x0 - 1) as usize;
    let start_y = y0 + 1 + ((y1 - y0 - 1) as usize - lines.len()) as i32 / 2;
    for (i, line) in lines.iter().enumerate() {
        let col = x0 + 1 + ((inner - line.len()) / 2) as i32;
        canvas.text(col, start_y + i as i32, line)?;
    }
    Ok(())
}

impl Arrow {
    /// The cells left and right of `id`'s column that this message's own box takes there.
    fn reach(self, id: usize, boxes: &[(usize, usize)]) -> (usize, usize) {
        if self.boxed == Some(id) {
            boxes[id]
        } else {
            (0, 0)
        }
    }
}

/// Participants' columns left to right, then a frame around each block, 2 columns outside the
/// frame or drawing inside it.
fn layout(diagram: &WrappedDiagram, gap: usize) -> Result<Frame> {
    let count = diagram.labels.len();
    let boxes: Vec<(usize, usize)> = diagram
        .labels
        .iter()
        .map(|lines| halves(max_line_len(lines) + 4))
        .collect();
    let box_height = diagram.labels.iter().map(Vec::len).max().unwrap_or(1) + 2;
    let (mut left, mut right): (Vec<usize>, Vec<usize>) = boxes.iter().copied().unzip();
    let mut spans = Vec::new();
    let (mut depth, mut deepest) = (0, 0);
    for event in &diagram.events {
        match event {
            WrappedEvent::Message(Arrow { from, to, .. }, lines) if from == to => {
                let wide = max_line_len(lines);
                let reach = if lines.is_empty() { 3 } else { wide + 4 };
                right[*from] = right[*from].max(reach);
            }
            WrappedEvent::Message(arrow, lines) => {
                let near = beside(arrow.from, arrow.to);
                let (a, b) = (near.min(arrow.from), near.max(arrow.from));
                let taken = arrow.reach(a, &boxes).1 + arrow.reach(b, &boxes).0;
                spans.push((a, b, max_line_len(lines) + 3 + taken));
            }
            WrappedEvent::Note {
                first,
                last,
                place,
                lines,
            } => {
                let wide = max_line_len(lines);
                match place {
                    Place::Left => left[*first] = left[*first].max(wide + 5),
                    Place::Right => right[*first] = right[*first].max(wide + 5),
                    Place::Over if first == last => {
                        let (l, r) = halves(wide + 4);
                        left[*first] = left[*first].max(l);
                        right[*first] = right[*first].max(r);
                    }
                    Place::Over => spans.push((*first, *last, wide.saturating_sub(1))),
                }
            }
            WrappedEvent::Open(_) => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            WrappedEvent::End => depth -= 1,
            WrappedEvent::Divide(_) => {}
        }
    }
    let margin = 2 * deepest;
    // A `box` keeps a blank column inside each side.
    for (_, first, last) in &diagram.lanes {
        left[*first] += 2;
        right[*last] += 2;
    }
    let mut x = vec![0; count];
    for column in 0..count {
        x[column] = match column {
            0 => margin + left[0],
            _ => x[column - 1] + right[column - 1] + gap + 1 + left[column],
        };
        for &(first, _, need) in spans.iter().filter(|span| span.1 == column) {
            x[column] = x[column].max(x[first] + need);
        }
        for (title, first, _) in diagram.lanes.iter().filter(|lane| lane.2 == column) {
            let need = max_line_len(title) + 6 + x[*first] - left[*first];
            right[column] = right[column].max(need.saturating_sub(x[column]));
        }
    }
    let mut content = (0..count).map(|i| x[i] + right[i]).max().unwrap_or(0);
    for event in &diagram.events {
        let lines = match event {
            WrappedEvent::Open(lines) => {
                depth += 1;
                lines
            }
            WrappedEvent::Divide(lines) => lines,
            WrappedEvent::End => {
                depth -= 1;
                continue;
            }
            _ => continue,
        };
        let need =
            (2 * (depth - 1) + max_line_len(lines) + 5).saturating_sub(2 * (deepest - depth + 1));
        content = content.max(need);
    }
    let width = content + margin + 1;
    let top = diagram.lanes.iter().map(|lane| lane.0.len()).max();
    let top = top.unwrap_or(0);
    let events = diagram.events.iter().map(|event| rows(event, box_height));
    let height = top + 2 * box_height + events.sum::<usize>().max(1) + top.min(1);
    if width > MAX_WIDTH || height > MAX_HEIGHT {
        return Err(format!(
            "The sequence diagram needs {width} columns by {height} rows; the limit is {MAX_WIDTH} by {MAX_HEIGHT}"
        ));
    }
    let mut canvas = Canvas::new(width, height)?;
    let at = |value: usize| value as i32;
    for (title, first, last) in &diagram.lanes {
        let (l, r) = (at(x[*first] - left[*first]), at(x[*last] + right[*last]));
        canvas.diagram_box((l, 0), (r, at(height) - 1), "")?;
        for (row, line) in (0..).zip(title).filter(|(_, line)| !line.is_empty()) {
            let width = max_line_len(title) + 1;
            canvas.text(l + 2, row, &format!(" {line:<width$}"))?;
        }
    }
    // The rows each participant's 2 boxes start on. A message may bring one in or end it.
    let mut ends = vec![(top, height - top.min(1) - box_height); count];
    let mut row = top + box_height;
    for event in &diagram.events {
        if let WrappedEvent::Message(arrow, lines) = event
            && let Some(id) = arrow.boxed
        {
            let above = box_rows(*arrow, box_height).0;
            let start = row + lines.len().max(above) - above;
            if arrow.creates {
                ends[id].0 = start;
            } else {
                ends[id].1 = start;
            }
        }
        row += rows(event, box_height);
    }
    for (id, lines) in diagram.labels.iter().enumerate() {
        let (l, r) = boxes[id];
        let (a, b) = (at(x[id] - l), at(x[id] + r));
        let (first, last) = ends[id];
        for start in [first, last] {
            let bottom = at(start + box_height - 1);
            draw_multiline_box(&mut canvas, (a, at(start)), (b, bottom), lines)?;
        }
        let first = first + box_height - 1;
        canvas.line((at(x[id]), at(first)), (at(x[id]), at(last)), b'|')?;
        canvas.set(at(x[id]), at(first), b'+')?;
        canvas.set(at(x[id]), at(last), b'+')?;
    }
    let rule = |canvas: &mut Canvas, (l, r): (i32, i32), y: i32, lines: &[String]| -> Result<()> {
        canvas.line((l, y), (r, y), b'-')?;
        canvas.set(l, y, b'+')?;
        canvas.set(r, y, b'+')?;
        for (i, line) in lines.iter().enumerate() {
            let open = if i == 0 { '[' } else { ' ' };
            let close = if i + 1 == lines.len() { "]" } else { "" };
            canvas.text(l + 2, y + i as i32, &format!("{open}{line}{close}"))?;
        }
        Ok(())
    };
    let mut frames: Vec<(i32, i32, i32)> = Vec::new();
    let mut row = top + box_height;
    for event in &diagram.events {
        let y = at(row);
        row += rows(event, box_height);
        match event {
            WrappedEvent::Open(lines) => {
                let inside = frames.len();
                let sides = (at(2 * inside), at(content + 2 * (deepest - inside)));
                rule(&mut canvas, sides, y, lines)?;
                frames.push((sides.0, sides.1, y));
            }
            WrappedEvent::Divide(lines) => {
                let (l, r, _) = frames.last().copied().unwrap_or_default();
                rule(&mut canvas, (l, r), y, lines)?;
            }
            WrappedEvent::End => {
                let (l, r, top) = frames.pop().unwrap_or_default();
                rule(&mut canvas, (l, r), y, &[])?;
                for side in [l, r] {
                    for between in top + 1..y {
                        if canvas.get(side, between) == Some(b' ') {
                            canvas.set(side, between, b'|')?;
                        }
                    }
                }
            }
            WrappedEvent::Message(
                Arrow {
                    from,
                    to,
                    stroke,
                    tail,
                    head,
                    dots,
                    ..
                },
                lines,
            ) if from == to => {
                let c = at(x[*from]);
                let back = head.map_or(*stroke, leftward);
                let side = if *stroke == b'.' { b':' } else { b'|' };
                for (dx, dy, value) in [
                    (1, 0, tail.map_or(*stroke, leftward)),
                    (2, 0, *stroke),
                    (3, 0, b'+'),
                    (3, 1, side),
                    (1, 2, back),
                    (2, 2, *stroke),
                    (3, 2, b'+'),
                ] {
                    canvas.set(c + dx, y + dy, value)?;
                }
                for (dot, y) in [(dots.0, y), (dots.1, y + 2)] {
                    if dot {
                        canvas.set(c, y, b'o')?;
                    }
                }
                for (i, line) in lines.iter().enumerate() {
                    canvas.text(c + 5, y + i as i32, line)?;
                }
            }
            WrappedEvent::Message(arrow, lines) => {
                let Arrow { from, to, .. } = *arrow;
                // From what this message's own box leaves of a lifeline's right to the next's left.
                let between = |a: usize, b: usize| {
                    let (a, b) = (a.min(b), a.max(b));
                    let taken = (arrow.reach(a, &boxes).1, arrow.reach(b, &boxes).0);
                    (x[a] + taken.0, x[b] - taken.1)
                };
                let (c, d) = between(from, beside(from, to));
                let above = lines.len().max(box_rows(*arrow, box_height).0);
                let mut y = y + at(above - lines.len());
                for line in lines {
                    canvas.text(at(c + 1 + (d - c - 1 - line.len()) / 2), y, line)?;
                    y += 1;
                }
                let (a, b) = between(from, to);
                canvas.line((at(a + 1), y), (at(b - 1), y), arrow.stroke)?;
                let (left, right) = if to > from {
                    (arrow.tail, arrow.head)
                } else {
                    (arrow.head, arrow.tail)
                };
                if let Some(head) = left {
                    canvas.set(at(a + 1), y, leftward(head))?;
                }
                if let Some(head) = right {
                    canvas.set(at(b - 1), y, head)?;
                }
                for (dot, id) in [(arrow.dots.0, from), (arrow.dots.1, to)] {
                    if dot && arrow.boxed != Some(id) {
                        canvas.set(at(x[id]), y, b'o')?;
                    }
                }
            }
            WrappedEvent::Note {
                first,
                last,
                place,
                lines,
            } => {
                let wide = max_line_len(lines) + 4;
                let (a, b) = match place {
                    Place::Left => (x[*first] - 1 - wide, x[*first] - 2),
                    Place::Right => (x[*first] + 2, x[*first] + 1 + wide),
                    Place::Over if first == last => {
                        let (l, r) = halves(wide);
                        (x[*first] - l, x[*first] + r)
                    }
                    Place::Over => (x[*first] - 2, x[*last] + 2),
                };
                let bottom = y + lines.len() as i32 + 1;
                for inner_y in y + 1..bottom {
                    canvas.line((at(a + 1), inner_y), (at(b - 1), inner_y), b' ')?;
                }
                draw_multiline_box(&mut canvas, (at(a), y), (at(b), bottom), lines)?;
            }
        }
    }
    Ok(canvas.finish())
}
