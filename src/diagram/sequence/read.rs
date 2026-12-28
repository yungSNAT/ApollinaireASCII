// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Reading Mermaid sequence diagram text into participants and drawn events.

use super::{Diagram, Event, MAX_EVENTS, MAX_PARTICIPANTS, Place};
use crate::Result;
use crate::diagram::characters::alike;
use crate::diagram::{
    Accessibility, decode, entity_length, keyword, split_breaks, timeline, visit_line,
};
use std::{borrow::Cow, collections::HashMap};

/// Message arrows, longest first so a shorter one never matches the start of a longer one.
const ARROWS: &[(&str, Option<u8>, bool)] = &[
    ("<<-->>", Some(b'>'), true),
    ("<<->>", Some(b'>'), true),
    ("-->>", Some(b'>'), false),
    ("->>", Some(b'>'), false),
    ("--x", Some(b'x'), false),
    ("--)", Some(b')'), false),
    ("-->", None, false),
    ("-x", Some(b'x'), false),
    ("-)", Some(b')'), false),
    ("->", None, false),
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
    /// The next message's number once `autonumber` is on.
    number: Option<usize>,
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

/// `text` decoded, with `separator` for each `<br>` break.
fn broken(number: usize, text: &str, separator: &str) -> Result<String> {
    let lines: Result<Vec<_>> = split_breaks(number, text)?
        .into_iter()
        .map(|line| decode(number, line.trim()))
        .collect();
    Ok(lines?.join(separator))
}

impl Reader {
    pub(super) fn line(&mut self, number: usize, line: &str) -> Result<()> {
        if line.trim_start().starts_with("%%") {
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
        match word.as_str() {
            "participant" | "actor" => {
                // `as` in any letter case, after a name of 1 word; ASCII lowering keeps every
                // byte offset.
                let (name, label) = match rest.to_ascii_lowercase().find(" as ") {
                    Some(at) if !rest[..at].trim().contains(' ') => (
                        &rest[..at],
                        Some(broken(number, rest[at + 4..].trim(), "\n")?),
                    ),
                    _ => (rest, None),
                };
                if let Some((name, last)) = name.split_once(' ')
                    && last.trim().eq_ignore_ascii_case("as")
                {
                    return Err(format!("Line {number}: as needs text for {name} after it"));
                }
                self.participant(number, name, label).map(drop)
            }
            "title" | "title:" if !rest.is_empty() => {
                self.title = Some(decode(number, rest)?);
                Ok(())
            }
            "note" => self.note(number, rest),
            "loop" | "opt" | "alt" | "par" | "critical" | "break" => {
                self.open_block(number, &word, rest)
            }
            "rect" => {
                self.blocks.push((word, false, number));
                Ok(())
            }
            "else" | "and" | "option" => self.divide_block(number, &word, rest),
            "end" if rest.is_empty() => match self.blocks.pop() {
                Some((_, true, _)) => self.push(number, Event::End),
                Some(_) => Ok(()),
                None => Err(format!("Line {number}: end closes no block")),
            },
            "activate" | "deactivate" => self.participant(number, rest, None).map(drop),
            "autonumber" if rest.is_empty() => {
                self.number = Some(1);
                Ok(())
            }
            "autonumber" | "box" | "create" | "destroy" | "link" | "links" | "properties"
            | "details" => Err(format!("Line {number}: {word} is not supported")),
            _ => self.message(number, statement),
        }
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
        let (at, &(arrow, head, both)) = (0..bytes.len())
            .find_map(arrow)
            .ok_or_else(|| format!("Line {number}: '{statement}' is not a statement this reads"))?;
        let sender = &statement[..at];
        let rest = statement[at + arrow.len()..].trim_start();
        // An activation mark draws nothing here.
        let rest = rest.strip_prefix(['+', '-']).unwrap_or(rest);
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
        if let Some(next) = self.number.as_mut() {
            text = format!("{next}. {text}").trim_end().to_owned();
            *next += 1;
        }
        let stroke = if arrow.contains("--") { b'.' } else { b'-' };
        self.push(
            number,
            Event::Message {
                from,
                to,
                stroke,
                head,
                both,
                text,
            },
        )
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
        if self.labels.is_empty() {
            return Err("A sequence diagram needs at least one participant".into());
        }
        Ok(Diagram {
            labels: self.labels,
            events: self.events,
        })
    }
}
