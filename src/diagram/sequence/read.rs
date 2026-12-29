// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Reading Mermaid sequence diagram text into participants and drawn events.

use super::{Arrow, Diagram, Event, Lane, MAX_EVENTS, MAX_PARTICIPANTS, Place};
use crate::Result;
use crate::diagram::characters::alike;
use crate::diagram::flowchart::{entries, scalar};
use crate::diagram::{
    Accessibility, decode, entity_length, keyword, text_lines, timeline, visit_line,
};
use std::{borrow::Cow, collections::HashMap};

/// Message arrows, a longer one before one it starts with, and the heads they have at the sender
/// and at the receiver. `\` is the top half of a head pointing right and `/` the bottom half.
const ARROWS: &[(&str, Option<u8>, Option<u8>)] = &[
    ("<<-->>", Some(b'>'), Some(b'>')),
    ("<<->>", Some(b'>'), Some(b'>')),
    (r"/|--", Some(b'/'), None),
    (r"\|--", Some(b'\\'), None),
    (r"//--", Some(b'/'), None),
    (r"\\--", Some(b'\\'), None),
    (r"--|\", None, Some(b'\\')),
    (r"--|/", None, Some(b'/')),
    (r"--\\", None, Some(b'\\')),
    (r"--//", None, Some(b'/')),
    ("-->>", None, Some(b'>')),
    ("--x", None, Some(b'x')),
    ("--)", None, Some(b')')),
    ("-->", None, None),
    (r"/|-", Some(b'/'), None),
    (r"\|-", Some(b'\\'), None),
    (r"//-", Some(b'/'), None),
    (r"\\-", Some(b'\\'), None),
    (r"-|\", None, Some(b'\\')),
    (r"-|/", None, Some(b'/')),
    (r"-\\", None, Some(b'\\')),
    (r"-//", None, Some(b'/')),
    ("->>", None, Some(b'>')),
    ("-x", None, Some(b'x')),
    ("-)", None, Some(b')')),
    ("->", None, None),
];

/// What ends a participant's name.
const SYNTAX: [char; 7] = ['<', '>', ':', ',', ';', '@', '+'];

/// Words that Mermaid reads on their own wherever a name starts with one.
const WORDS: [&str; 24] = [
    "activate",
    "actor",
    "alt",
    "and",
    "autonumber",
    "box",
    "break",
    "create",
    "critical",
    "deactivate",
    "destroy",
    "else",
    "end",
    "loop",
    "note",
    "off",
    "opt",
    "option",
    "over",
    "par",
    "par_over",
    "participant",
    "rect",
    "sequencediagram",
];

/// Words that Mermaid reads on their own before a space.
const SPACED_WORDS: [&str; 5] = ["details", "link", "links", "properties", "title"];

/// What `type` may be in a participant's `@{ }`. Each is drawn as the same box.
const TYPES: [&str; 8] = [
    "participant",
    "actor",
    "boundary",
    "control",
    "entity",
    "database",
    "collections",
    "queue",
];

/// The words CSS reads as a colour, `gray` for `grey` too. A `box` may start with one.
const COLOURS: &str = "accentcolor accentcolortext activeborder activecaption activetext aliceblue \
    antiquewhite appworkspace aqua aquamarine azure background beige bisque black \
    blanchedalmond blue blueviolet brown burlywood buttonborder buttonface buttonhighlight \
    buttonshadow buttontext cadetblue canvas canvastext captiontext chartreuse chocolate \
    coral cornflowerblue cornsilk crimson currentcolor cyan darkblue darkcyan darkgoldenrod \
    darkgray darkgreen darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred \
    darksalmon darkseagreen darkslateblue darkslategray darkturquoise darkviolet deeppink \
    deepskyblue dimgray dodgerblue field fieldtext firebrick floralwhite forestgreen \
    fuchsia gainsboro ghostwhite gold goldenrod gray graytext green greenyellow highlight \
    highlighttext honeydew hotpink inactiveborder inactivecaption inactivecaptiontext \
    indianred indigo infobackground infotext inherit initial ivory khaki lavender \
    lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan \
    lightgoldenrodyellow lightgray lightgreen lightpink lightsalmon lightseagreen \
    lightskyblue lightslategray lightsteelblue lightyellow lime limegreen linen linktext \
    magenta mark marktext maroon mediumaquamarine mediumblue mediumorchid mediumpurple \
    mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred menu \
    menutext midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive \
    olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred \
    papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red revert \
    rosybrown royalblue saddlebrown salmon sandybrown scrollbar seagreen seashell \
    selecteditem selecteditemtext sienna silver skyblue slateblue slategray snow \
    springgreen tan teal thistle threeddarkshadow threedface threedhighlight \
    threedlightshadow threedshadow transparent turquoise unset violet visitedtext wheat \
    white whitesmoke window windowframe windowtext yellow yellowgreen";

/// Whether `text` is a colour written as a CSS function, such as `rgb(33, 66, 99)`.
fn colour_function(text: &str) -> bool {
    let Some((name, inner)) = text.split_once('(') else {
        return false;
    };
    let parts: Vec<&str> = inner
        .trim_end_matches(')')
        .split([',', ' ', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    let number = |part: &str| part.parse::<f64>().is_ok();
    let percent = |part: &str| part.strip_suffix('%').is_some_and(number);
    let angle = |part: &str| number(part.strip_suffix("deg").unwrap_or(part));
    let any = |part: &&str| number(part) || percent(part);
    matches!(parts.len(), 3 | 4)
        && match name {
            "rgb" | "rgba" => parts.iter().all(any),
            "hsl" | "hsla" => {
                angle(parts[0])
                    && parts[1..3].iter().all(|part| percent(part))
                    && parts[3..].iter().all(any)
            }
            _ => false,
        }
}

/// The title of a `box`, without the colour Mermaid reads at its start, `wrap:` or a comment.
fn box_title(text: &str) -> &str {
    // The `#` of a code such as `#35;` is text.
    let comment = text
        .match_indices('#')
        .find(|(at, _)| entity_length(&text[*at..]).is_none());
    let text = text[..comment.map_or(text.len(), |(at, _)| at)].trim();
    let title = match text.rfind(')') {
        Some(end) if colour_function(&text[..=end]) => &text[end + 1..],
        _ => {
            let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
            let (word, rest) = text.split_at(end.unwrap_or(text.len()));
            let word = word.to_ascii_lowercase().replace("grey", "gray");
            if COLOURS.split(' ').any(|colour| colour == word) {
                rest
            } else {
                text
            }
        }
    };
    let title = title.trim();
    let wrapped = ["wrap:", "nowrap:"]
        .iter()
        .find_map(|word| title.strip_prefix(word));
    wrapped.unwrap_or(title).trim()
}

#[derive(Default)]
pub(super) struct Reader {
    pub(super) title: Option<String>,
    started: bool,
    ids: HashMap<String, usize>,
    /// The name behind each name drawn.
    drawn: HashMap<String, String>,
    labels: Vec<String>,
    events: Vec<Event>,
    /// Open blocks: their keyword, whether they are drawn, and the line that opened them.
    blocks: Vec<(String, bool, usize)>,
    /// The next message's number and the step to the one after, both in hundredths, and whether
    /// `autonumber` is on.
    number: u64,
    step: u64,
    numbered: bool,
    /// Each `box` read so far.
    lanes: Vec<Lane>,
    /// The participant `create` or `destroy` names, which the next message is to bring in or end,
    /// and the line.
    created: Option<(usize, usize)>,
    destroyed: Option<(usize, usize)>,
    gone: Vec<usize>,
    accessibility: Accessibility,
}

/// The statements in a line, split at each `;` outside an entity.
fn statements(line: &str) -> Vec<&str> {
    let (mut parts, mut start, mut at) = (Vec::new(), 0, 0);
    while let Some(&byte) = line.as_bytes().get(at) {
        let entity = (byte == b'#').then(|| entity_length(&line[at..])).flatten();
        if byte == b';' {
            parts.push(&line[start..at]);
            start = at + 1;
        }
        at += entity.unwrap_or(1);
    }
    parts.push(&line[start..]);
    parts
}

/// `text` decoded, with `separator` for each break.
fn broken(number: usize, text: &str, separator: &str) -> Result<String> {
    Ok(text_lines(number, text)?.join(separator))
}

/// The text of a participant's `@{ }`: its alias, if it gives one.
fn participant_alias(number: usize, data: &str) -> Result<Option<String>> {
    let mut alias = None;
    for entry in entries(data) {
        let entry = entry.trim();
        let (key, value) = entry.split_once(':').unwrap_or((entry, ""));
        let read = |text: &str| scalar(text.trim()).map(str::to_owned);
        match (read(key).as_deref(), read(value)) {
            (Ok("type"), Ok(kind)) if TYPES.contains(&kind.as_str()) => {}
            (Ok("alias"), Ok(text)) if !text.trim().is_empty() => {
                alias = Some(broken(number, &text, "\n")?);
            }
            _ => {
                return Err(format!(
                    "Line {number}: a participant's @{{ }} holds a type ({}) and an alias, not '{entry}'",
                    TYPES.join(", ")
                ));
            }
        }
    }
    Ok(alias)
}

/// `text`, or what is left of it without the `()` that ends an arrow in a dot, and whether it had
/// one.
fn strip_dot<'a>(text: &'a str, without: Option<&'a str>) -> (&'a str, bool) {
    without.map_or((text, false), |rest| (rest, true))
}

impl Reader {
    pub(super) fn line(&mut self, number: usize, line: &str) -> Result<()> {
        let text = line.trim_start();
        if text.starts_with("%%") || text.starts_with('#') {
            return Ok(());
        }
        match if line.contains('\t') {
            Cow::Owned(line.replace('\t', " "))
        } else {
            Cow::Borrowed(line)
        } {
            Cow::Borrowed(line) => self.read_line(number, line),
            Cow::Owned(line) => visit_line(number, &line, &mut |n, l| self.read_line(n, l)),
        }
    }

    fn read_line(&mut self, number: usize, line: &str) -> Result<()> {
        for statement in statements(line) {
            let statement = statement.trim();
            if statement.is_empty() {
                continue;
            }
            if !self.started {
                (self.number, self.step) = (100, 100);
                if statement != "sequenceDiagram" {
                    return Err(format!(
                        "Line {number}: a sequence diagram starts with sequenceDiagram"
                    ));
                }
                self.started = true;
                continue;
            }
            let Some(statement) =
                self.accessibility
                    .strip(number, statement, timeline::accessibility)
            else {
                return Ok(());
            };
            if !statement.is_empty() {
                self.statement(number, statement)?;
            }
        }
        Ok(())
    }

    pub(super) fn statement(&mut self, number: usize, statement: &str) -> Result<()> {
        let (word, rest) = statement.split_once(' ').unwrap_or((statement, ""));
        let rest = rest.trim();
        let word = word.to_ascii_lowercase();
        if self.blocks.last().is_some_and(|block| block.0 == "box")
            && !matches!(word.as_str(), "participant" | "actor" | "end")
        {
            return Err(format!(
                "Line {number}: only participants go in a box; put end before '{statement}'"
            ));
        }
        match word.as_str() {
            "participant" | "actor" => {
                let (rest, alias) = match rest.split_once("@{") {
                    Some((name, data)) => {
                        let (data, after) = data.split_once('}').ok_or_else(|| {
                            format!("Line {number}: the participant's @{{ is not closed")
                        })?;
                        let rest = format!("{} {}", name.trim(), after.trim());
                        (Cow::Owned(rest), participant_alias(number, data)?)
                    }
                    None => (Cow::Borrowed(rest), None),
                };
                let rest = rest.trim();
                // `as` in any letter case, after a name of 1 word; ASCII lowering keeps every
                // byte offset.
                let (name, label) = match rest.to_ascii_lowercase().find(" as ") {
                    Some(at) if !rest[..at].trim().contains(' ') => (
                        &rest[..at],
                        Some(broken(number, rest[at + 4..].trim(), "\n")?),
                    ),
                    _ => (rest, alias),
                };
                if let Some((name, last)) = name.split_once(' ')
                    && last.trim().eq_ignore_ascii_case("as")
                {
                    return Err(format!("Line {number}: as needs text for {name} after it"));
                }
                let id = self.participant(number, name, label)?;
                if self.blocks.last().is_some_and(|block| block.0 == "box")
                    && self.lanes.last().is_some_and(|lane| id < lane.first)
                {
                    return Err(format!(
                        "Line {number}: {} is in the diagram before this box; name it first here",
                        name.trim()
                    ));
                }
                Ok(())
            }
            "create" => {
                let known = self.labels.len();
                let inner = rest.split_whitespace().next().unwrap_or_default();
                if !["participant", "actor"].iter().any(|w| inner.eq_ignore_ascii_case(w)) {
                    return Err(format!(
                        "Line {number}: create goes before participant or actor"
                    ));
                }
                self.statement(number, rest)?;
                if self.labels.len() == known {
                    return Err(format!(
                        "Line {number}: create names a participant already in the diagram"
                    ));
                }
                self.created = Some((known, number));
                Ok(())
            }
            "destroy" => {
                let known = self.labels.len();
                let id = self.participant(number, rest, None)?;
                if id == known || self.gone.contains(&id) {
                    return Err(format!(
                        "Line {number}: destroy names a participant not in the diagram"
                    ));
                }
                self.destroyed = Some((id, number));
                Ok(())
            }
            "box" => {
                let title = box_title(rest);
                self.lanes.push(Lane {
                    title: if title.is_empty() {
                        String::new()
                    } else {
                        broken(number, title, " ")?
                    },
                    first: self.labels.len(),
                    last: 0,
                });
                self.blocks.push((word, false, number));
                Ok(())
            }
            // A participant's menu, which opens on a click.
            "link" | "links" | "properties" | "details" if rest.contains(':') => {
                let name = rest.split(':').next().unwrap_or_default();
                self.participant(number, name, None).map(drop)
            }
            "title" | "title:" if !rest.is_empty() => {
                self.title = Some(decode(number, rest)?);
                Ok(())
            }
            "note" => self.note(number, rest),
            "loop" | "opt" | "alt" | "par" | "critical" | "break" => {
                self.open_block(number, &word, rest)
            }
            "par_over" => self.open_block(number, "par", rest),
            "rect" => {
                self.blocks.push((word, false, number));
                Ok(())
            }
            "else" | "and" | "option" => self.divide_block(number, &word, rest),
            "end" if rest.is_empty() => match self.blocks.pop() {
                Some((_, true, _)) => self.push(number, Event::End),
                Some((word, ..)) if word == "box" => {
                    let count = self.labels.len();
                    match self.lanes.last_mut() {
                        Some(lane) if lane.first < count => lane.last = count - 1,
                        _ => return Err(format!("Line {number}: the box holds no participants")),
                    }
                    Ok(())
                }
                Some(_) => Ok(()),
                None => Err(format!("Line {number}: end closes no block")),
            },
            "activate" | "deactivate" => self.participant(number, rest, None).map(drop),
            "autonumber" => self.autonumber(rest).ok_or_else(|| {
                format!(
                    "Line {number}: autonumber takes off, or a start and a step of up to 2 decimal places"
                )
            }),
            _ => self.message(number, statement),
        }
    }

    /// Read what follows `autonumber`. As in Mermaid, messages before it count towards the number.
    fn autonumber(&mut self, rest: &str) -> Option<()> {
        let hundredths = |text: &str| {
            let (whole, part) = text.split_once('.').unwrap_or((text, "0"));
            let digits = whole.len() <= 9
                && matches!(part.len(), 1 | 2)
                && whole
                    .bytes()
                    .chain(part.bytes())
                    .all(|b| b.is_ascii_digit());
            let whole = if whole.is_empty() { "0" } else { whole };
            digits.then(|| format!("{whole}{part:0<2}").parse::<u64>().ok())?
        };
        let mut words = rest.split_whitespace();
        self.numbered = !rest.eq_ignore_ascii_case("off");
        if self.numbered
            && let Some(start) = words.next()
        {
            let step = words.next().map_or(Some(100), hundredths)?;
            // As in Mermaid, a 0 leaves the number or the step as it is.
            for (value, new) in [
                (&mut self.number, hundredths(start)?),
                (&mut self.step, step),
            ] {
                if new > 0 {
                    *value = new;
                }
            }
        }
        (!self.numbered || words.next().is_none()).then_some(())
    }

    pub(super) fn open_block(&mut self, number: usize, word: &str, rest: &str) -> Result<()> {
        self.blocks.push((word.to_owned(), true, number));
        let label = if rest.is_empty() {
            word.to_owned()
        } else {
            format!("{word} {}", broken(number, rest, " ")?)
        };
        self.push(number, Event::Open(label))
    }

    fn divide_block(&mut self, number: usize, word: &str, rest: &str) -> Result<()> {
        let parent = match word {
            "else" => "alt",
            "and" => "par",
            _ => "critical",
        };
        if self.blocks.last().map(|block| block.0.as_str()) != Some(parent) {
            return Err(format!(
                "Line {number}: {word} is only read inside {parent}"
            ));
        }
        let label = if rest.is_empty() {
            word.to_owned()
        } else {
            format!("{word} {}", broken(number, rest, " ")?)
        };
        self.push(number, Event::Divide(label))
    }

    fn push(&mut self, number: usize, event: Event) -> Result<()> {
        if self.events.len() == MAX_EVENTS {
            return Err(format!(
                "Line {number}: a sequence diagram has at most {MAX_EVENTS} messages, notes and block lines"
            ));
        }
        self.events.push(event);
        Ok(())
    }

    /// The participant called `name`, added after the others when it is new, with its text set
    /// to any `label`.
    fn participant(&mut self, number: usize, name: &str, label: Option<String>) -> Result<usize> {
        let name = name.trim();
        if name.is_empty()
            || name.starts_with(['/', '\\', '(', ')', '#'])
            || name.contains(SYNTAX)
            || name.contains("()")
        {
            return Err(format!(
                "Line {number}: a participant's name holds none of < > : , ; @ + () and starts with none of / \\ ( ) #, unlike '{name}'"
            ));
        }
        let lower = name.to_ascii_lowercase();
        let end = name.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        let word = end.map(|end| name.split_at(end)).filter(|(word, rest)| {
            let word = word.to_ascii_lowercase();
            WORDS.contains(&word.as_str())
                || rest.starts_with(' ') && SPACED_WORDS.contains(&word.as_str())
        });
        let read = if let Some((word, _)) = word {
            Some((word, "a word of its own"))
        } else if let Some(mark) = ["--", "-x", "-)"].into_iter().find(|m| lower.contains(m)) {
            Some((mark, "part of an arrow"))
        } else {
            (name.starts_with('-') || name.ends_with('-')).then_some(("-", "part of an arrow"))
        };
        if let Some((part, what)) = read {
            return Err(format!(
                "Line {number}: Mermaid reads the {part} in '{name}' as {what}; name the participant another way"
            ));
        }
        if let Some(&id) = self.ids.get(name) {
            if let Some(label) = label {
                self.labels[id] = label;
            }
            return Ok(id);
        }
        if self.labels.len() == MAX_PARTICIPANTS {
            return Err(format!(
                "Line {number}: a sequence diagram has at most {MAX_PARTICIPANTS} participants"
            ));
        }
        let label = match label {
            Some(label) => label,
            None => {
                let label = decode(number, name)?;
                if let Some(other) = self.drawn.insert(label.clone(), name.to_owned()) {
                    return Err(format!("Line {number}: {}", alike(&other, name, &label)));
                }
                label
            }
        };
        self.ids.insert(name.to_owned(), self.labels.len());
        self.labels.push(label);
        Ok(self.labels.len() - 1)
    }

    fn note(&mut self, number: usize, rest: &str) -> Result<()> {
        let (place, text) = rest
            .split_once(':')
            .ok_or_else(|| format!("Line {number}: a note is written Note over A: text"))?;
        let (place, names) = if let Some(names) = keyword(place, "over") {
            (Place::Over, names)
        } else if let Some(names) = keyword(place, "left").and_then(|of| keyword(of, "of")) {
            (Place::Left, names)
        } else if let Some(names) = keyword(place, "right").and_then(|of| keyword(of, "of")) {
            (Place::Right, names)
        } else {
            return Err(format!(
                "Line {number}: a note is placed right of, left of or over a participant"
            ));
        };
        let (first, last) = match (place, names.split_once(',')) {
            (Place::Over, Some((a, b))) => {
                let (a, b) = (
                    self.participant(number, a, None)?,
                    self.participant(number, b, None)?,
                );
                (a.min(b), a.max(b))
            }
            _ => {
                let id = self.participant(number, names, None)?;
                (id, id)
            }
        };
        let text = broken(number, text, "\n")?;
        self.push(
            number,
            Event::Note {
                first,
                last,
                place,
                text,
            },
        )
    }

    fn message(&mut self, number: usize, statement: &str) -> Result<()> {
        let bytes = statement.as_bytes();
        let arrow = |at| {
            let arrow = |(arrow, ..): &&(&str, _, _)| bytes[at..].starts_with(arrow.as_bytes());
            Some((at, ARROWS.iter().find(arrow)?))
        };
        let (at, &(arrow, tail, head)) = (0..bytes.len())
            .find_map(arrow)
            .ok_or_else(|| format!("Line {number}: '{statement}' is not a statement this reads"))?;
        let sender = statement[..at].trim_end();
        let rest = statement[at + arrow.len()..].trim_start();
        // An activation mark draws nothing here.
        let rest = rest.strip_prefix(['+', '-']).unwrap_or(rest);
        let (sender, from_dot) = strip_dot(sender, sender.strip_suffix("()"));
        let (rest, to_dot) = strip_dot(rest, rest.strip_prefix("()"));
        let (receiver, text) = rest.split_once(':').unwrap_or((rest, ""));
        // On its own, each of these starts a new part of a block whatever follows it.
        let divider = sender.trim().to_ascii_lowercase();
        if let "and" | "else" | "option" = divider.as_str() {
            return Err(format!(
                "Line {number}: Mermaid reads {divider} as the start of a new part of a block; name the participant another way"
            ));
        }
        let from = self.participant(number, sender, None)?;
        let to = self.participant(number, receiver, None)?;
        let mut text = broken(number, text, "\n")?;
        if self.numbered {
            let (whole, part) = (self.number / 100, self.number % 100);
            let part = format!(".{part:02}");
            let part = part.trim_end_matches('0').trim_end_matches('.');
            text = format!("{whole}{part}. {text}").trim_end().to_owned();
        }
        self.number = self.number.saturating_add(self.step);
        let creates = self.created.take();
        if let Some((id, line)) = creates
            && (to != id || from == id)
        {
            return Err(format!(
                "Line {number}: the participant created on line {line} needs this message to go to it"
            ));
        }
        let destroys = if creates.is_some() {
            None
        } else {
            self.destroyed.take()
        };
        if let Some((id, line)) = destroys
            && (from == to || from != id && to != id)
        {
            return Err(format!(
                "Line {number}: the participant destroyed on line {line} needs this message to join it to another"
            ));
        }
        if self.gone.contains(&from) || self.gone.contains(&to) {
            return Err(format!(
                "Line {number}: a message joins a participant destroyed before it"
            ));
        }
        self.gone.extend(destroys.map(|(id, _)| id));
        let arrow = Arrow {
            from,
            to,
            stroke: if arrow.contains("--") { b'.' } else { b'-' },
            tail,
            head,
            dots: (from_dot, to_dot),
            boxed: creates.or(destroys).map(|(id, _)| id),
            creates: creates.is_some(),
        };
        self.push(number, Event::Message(arrow, text))
    }

    pub(super) fn finish(self) -> Result<Diagram> {
        if !self.started {
            return Err("A sequence diagram starts with sequenceDiagram".into());
        }
        if let Some((word, _, line)) = self.blocks.last() {
            return Err(format!(
                "The {word} block opened on line {line} is not closed"
            ));
        }
        self.accessibility.finish()?;
        if let Some((_, line)) = self.created.or(self.destroyed) {
            return Err(format!(
                "Line {line}: create and destroy each need a message after them"
            ));
        }
        if self.labels.is_empty() {
            return Err("A sequence diagram needs at least one participant".into());
        }
        Ok(Diagram {
            labels: self.labels,
            events: self.events,
            lanes: self.lanes,
        })
    }
}
