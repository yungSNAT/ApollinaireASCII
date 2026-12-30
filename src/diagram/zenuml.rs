// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid ZenUML sequence diagrams (`zenuml`) drawn as participant boxes, lifelines, messages
//! and control-flow blocks; see [`zenuml`].

use std::collections::HashMap;

use super::characters::given_indices;
use super::sequence::{
    Arrow, Diagram, Event, Lane, MAX_EVENTS, MAX_PARTICIPANTS, Place, draw_fitted,
};
use super::{decode_codes, parse_kind_lines, prepend_title, split_linked_breaks, without_marks};
use crate::{Frame, Result};

/// How deep blocks nest.
const MAX_NESTING: usize = 64;
/// The name of the caller of a message that no participant sends, which no chart can write.
const STARTER: &str = "";

/// Draw a Mermaid ZenUML diagram in printable ASCII.
///
/// A message that no participant sends comes from `(*)`, as Mermaid draws it from a dot.
///
/// ```
/// use apollinaire_ascii::diagram::zenuml;
/// let chart = zenuml("zenuml\n  Alice->Bob: Hello\n  Bob.reply() { return ok }")?;
/// assert!(chart.text().contains("Hello"));
/// # Ok::<(), String>(())
/// ```
pub fn zenuml(source: &str) -> Result<Frame> {
    super::with_front_title(source, zenuml_fitted)
}

pub(super) fn zenuml_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut text = String::new();
    let mut lines = Vec::new();
    parse_kind_lines(
        source,
        "zenuml diagram",
        &["zenuml"],
        true,
        |number, _, line| {
            lines.push((text.len(), number));
            text.push_str(line);
            text.push('\n');
            Ok(())
        },
    )?;
    let mut reader = Reader {
        text: &text,
        lines,
        ..Reader::default()
    };
    reader.block(None, None, 0)?;
    let title = reader.title.take();
    let frame = draw_fitted(&reader.finish()?, max_width)?;
    prepend_title(frame, title.as_deref(), max_width, "zenuml diagram")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A line break or `;`.
    Break,
    /// `// text`, to the end of its line.
    Comment,
    Name,
    Quoted,
    Number,
    /// `@Actor`.
    Annotator,
    /// `<<text>>`.
    Stereotype,
    Colour,
    /// `->`.
    Arrow,
    /// `-->`.
    Reply,
    /// Any other character.
    Mark(u8),
    End,
}

/// The part of the text from `start` to `end`.
#[derive(Clone, Copy)]
struct Token {
    kind: Kind,
    start: usize,
    end: usize,
}

struct Person<'a> {
    label: String,
    /// The `[emoji]` before its name.
    emoji: &'a str,
    /// Its `@Actor` or other kind.
    annotator: Option<&'a str>,
    stereotype: Option<String>,
    group: Option<usize>,
}

/// Which participants a note is over.
#[derive(Clone, Copy)]
enum Over {
    /// Those the message after it joins.
    Next,
    All,
    These(usize, usize),
}

enum Step {
    Message {
        from: usize,
        to: usize,
        stroke: u8,
        /// Whether it brings in the participant it goes to.
        creates: bool,
        text: String,
    },
    Note(Over, String),
    Block(Event),
}

/// What an assignment such as `Order x = shop.buy()` names.
#[derive(Clone, Copy, Default)]
struct Assigned<'a>(Option<&'a str>);

#[derive(Default)]
struct Reader<'a> {
    text: &'a str,
    at: usize,
    /// Where each line starts in the text, and its number in the source.
    lines: Vec<(usize, usize)>,
    title: Option<String>,
    ids: HashMap<String, usize>,
    people: Vec<Person<'a>>,
    groups: Vec<String>,
    starter: Option<usize>,
    steps: Vec<Step>,
    /// The comments to draw above the next message or block.
    comments: Vec<&'a str>,
}

/// The end of the string that opens at `open`, past its closing quote if it has one on its line.
fn quoted_end(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut taken = false;
    for at in open + 1..bytes.len() {
        if bytes[at] == b'\n' {
            break;
        }
        if std::mem::take(&mut taken) {
            continue;
        }
        match bytes[at] {
            b'\\' => taken = true,
            b'"' if at > open + 1 && bytes.get(at + 1) == Some(&b'"') => taken = true,
            b'"' => return Some(at + 1),
            _ => {}
        }
    }
    None
}

/// The text a string stands for.
fn unescaped(quoted: &str) -> String {
    let mut text = String::new();
    let mut chars = quoted[1..].chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'r' | 't') => text.push(' '),
                other => text.extend(other),
            },
            // Another quote follows it, or nothing does at the end.
            '"' => text.extend(chars.next()),
            _ => text.push(c),
        }
    }
    text
}

/// A string's text, or any other text as it is.
fn unquoted(text: &str) -> String {
    if text.starts_with('"') && quoted_end(text, 0) == Some(text.len()) {
        unescaped(text)
    } else {
        text.to_owned()
    }
}

/// `text` on 1 line.
fn joined(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A block's kind, and its text if it has any.
fn headed(kind: &str, text: &str) -> String {
    let text = text.replace('\n', " ");
    format!("{kind} {text}").trim_end().to_owned()
}

fn is_name(c: char) -> bool {
    c.is_alphabetic() || c.is_ascii_digit() || matches!(c, '_' | '$')
}

impl<'a> Reader<'a> {
    /// The first token at or after `from`.
    fn token(&self, from: usize) -> Token {
        let text = self.text;
        let mut rest = &text[from..];
        // Only looked for by what reads to it, so that a long line is not read again for each word.
        let line_length = |rest: &str| rest.find('\n').unwrap_or(rest.len());
        loop {
            rest = rest.trim_start_matches(' ');
            if rest.starts_with("%%") {
                rest = &rest[line_length(rest)..];
            } else if rest.starts_with("/*") {
                rest = rest.split_once("*/").map_or("", |(_, after)| after);
            } else {
                break;
            }
        }
        let start = text.len() - rest.len();
        let mut given = given_indices(rest);
        let Some((_, first)) = given.next() else {
            return Token {
                kind: Kind::End,
                start,
                end: start,
            };
        };
        let word = |part: fn(char) -> bool| rest.len() - rest[1..].trim_start_matches(part).len();
        let (kind, length) = match first {
            '\n' | ';' => (Kind::Break, 1),
            '/' if rest.starts_with("//") => (Kind::Comment, line_length(rest)),
            '"' => match quoted_end(rest, 0) {
                Some(end) => (Kind::Quoted, end),
                None => (Kind::Mark(b'"'), 1),
            },
            '@' if rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') => (
                Kind::Annotator,
                word(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')),
            ),
            '<' if rest.starts_with("<<") => match rest.find(">>") {
                Some(end) if !rest[..end].contains('\n') => (Kind::Stereotype, end + 2),
                _ => (Kind::Mark(b'<'), 1),
            },
            '#' => (Kind::Colour, word(|c| c.is_ascii_alphanumeric())),
            '-' if rest.starts_with("-->") => (Kind::Reply, 3),
            '-' if rest.starts_with("->") => (Kind::Arrow, 2),
            _ if is_name(first) => {
                // A `-` before more of a name is part of it.
                let more = |at: usize| given_indices(&rest[at..]).next();
                let end = given_indices(rest).find(|&(i, c)| {
                    !(is_name(c) || c == '-' && more(i + 1).is_some_and(|(_, c)| is_name(c)))
                });
                let end = end.map_or(rest.len(), |(i, _)| i);
                let digits = rest[..end].bytes().all(|b| b.is_ascii_digit());
                (if digits { Kind::Number } else { Kind::Name }, end)
            }
            _ => {
                let length = given.next().map_or(rest.len(), |(next, _)| next);
                (Kind::Mark(rest.as_bytes()[0]), length)
            }
        };
        Token {
            kind,
            start,
            end: start + length,
        }
    }

    /// The token after the next `skip`, not counting any `[emoji]` before them.
    fn ahead(&self, skip: usize) -> Token {
        let first = self.token(self.past_emoji());
        (0..skip).fold(first, |token, _| self.token(token.end))
    }

    fn peek(&self) -> Token {
        self.token(self.at)
    }

    fn word(&self, token: Token) -> &'a str {
        &self.text[token.start..token.end]
    }

    /// Take the next token if it is `kind`.
    fn eat(&mut self, kind: Kind) -> Option<Token> {
        let token = self.peek();
        (token.kind == kind).then(|| {
            self.at = token.end;
            token
        })
    }

    /// The line `at` is on.
    fn line(&self, at: usize) -> usize {
        let next = self.lines.partition_point(|&(start, _)| start <= at);
        next.checked_sub(1).map_or(1, |line| self.lines[line].1)
    }

    fn fault(&self, at: usize, message: &str) -> String {
        format!("Line {}: {message}", self.line(at))
    }

    /// The error that the next token is not `what`.
    fn expected(&self, what: &str) -> String {
        let token = self.peek();
        let found = match token.kind {
            Kind::End => "the end of the diagram".to_owned(),
            Kind::Break if self.word(token) == "\n" => "the end of the line".to_owned(),
            Kind::Mark(b'"') => "a quote that does not close".to_owned(),
            _ => format!("'{}'", super::characters::restored(self.word(token))),
        };
        // A line break is on the line it ends.
        self.fault(token.start, &format!("expected {what}, not {found}"))
    }

    fn step(&mut self, step: Step) -> Result<()> {
        if self.steps.len() == MAX_EVENTS {
            return Err(self.fault(
                self.at.saturating_sub(1),
                &format!(
                    "a zenuml diagram has at most {MAX_EVENTS} messages, notes and block lines"
                ),
            ));
        }
        self.steps.push(step);
        Ok(())
    }

    fn message(&mut self, from: usize, to: usize, stroke: u8, text: String) -> Result<()> {
        self.step(Step::Message {
            from,
            to,
            stroke,
            creates: false,
            text,
        })
    }

    /// Text as it is drawn, with a new line for each line break. ZenUML shows a code such as `#35;`
    /// as it is written.
    fn shown(&self, text: &str) -> Result<String> {
        self.drawn(text, false, &mut false)
    }

    /// Text [`shown`](Self::shown), without its Markdown marks where `marks` says it has some.
    /// `link` is whether an `<a>` is open.
    fn drawn(&self, text: &str, marks: bool, link: &mut bool) -> Result<String> {
        let at = self.at.saturating_sub(1);
        let lines = split_linked_breaks(self.line(at), &joined(text), marks, link)?;
        let lines = lines.iter().map(|line| {
            let unmarked = marks.then(|| without_marks(line, false));
            decode_codes(unmarked.as_ref().unwrap_or(line).trim(), &['&'])
        });
        let lines: Vec<_> = lines
            .collect::<Result<_>>()
            .map_err(|error| self.fault(at, &error))?;
        Ok(lines.join("\n"))
    }

    /// The participant called `name`, added after the others when it is new.
    fn person(&mut self, name: &str) -> Result<usize> {
        if let Some(&id) = self.ids.get(name) {
            return Ok(id);
        }
        if self.people.len() == MAX_PARTICIPANTS {
            return Err(self.fault(
                self.at.saturating_sub(1),
                &format!("a zenuml diagram has at most {MAX_PARTICIPANTS} participants"),
            ));
        }
        let label = if name == STARTER {
            "(*)".into()
        } else {
            self.shown(name)?
        };
        self.ids.insert(name.to_owned(), self.people.len());
        self.people.push(Person {
            label,
            emoji: "",
            annotator: None,
            stereotype: None,
            group: None,
        });
        Ok(self.people.len() - 1)
    }

    /// Who sends a message in no participant's block.
    fn top(&mut self, caller: Option<usize>) -> Result<usize> {
        match caller.or(self.starter) {
            Some(id) => Ok(id),
            None => self.person(STARTER),
        }
    }

    /// Where any `[emoji]` that is next ends, or `at`.
    fn past_emoji(&self) -> usize {
        let open = self.peek();
        if open.kind != Kind::Mark(b'[') {
            return self.at;
        }
        let rest = &self.text[open.end..];
        match rest.find([']', '\n']) {
            Some(end) if end > 0 && rest[end..].starts_with(']') => open.end + end + 1,
            _ => self.at,
        }
    }

    /// Any `[emoji]` before a name, which is drawn as it is written.
    fn emoji(&mut self) -> &'a str {
        let text = self.text[self.at..self.past_emoji()].trim();
        self.at = self.past_emoji();
        text
    }

    /// A name or string, and any `[emoji]` before it.
    fn name(&mut self, what: &str) -> Result<(String, &'a str)> {
        let emoji = self.emoji();
        let token = self.peek();
        let name = match token.kind {
            Kind::Name => self.word(token).to_owned(),
            Kind::Quoted => unescaped(self.word(token)),
            _ => return Err(self.expected(what)),
        };
        self.at = token.end;
        Ok((name, emoji))
    }

    fn participant(&mut self, what: &str) -> Result<usize> {
        self.participant_as(None, what)
    }

    /// The participant named next, or the one that `variable` holds.
    fn participant_as(&mut self, variable: Option<&str>, what: &str) -> Result<usize> {
        let (mut name, emoji) = self.name(what)?;
        if name.trim().is_empty() {
            return Err(self.fault(self.at, "a participant's name in quotes needs some text"));
        }
        if let Some(variable) = variable {
            name = format!("{variable}:{name}");
        }
        let id = self.person(&name)?;
        // As in Mermaid, the first one stays.
        if self.people[id].emoji.is_empty() {
            self.people[id].emoji = emoji;
        }
        Ok(id)
    }

    /// The first byte from `start` on that is in no string and that `stop` takes.
    fn outside_strings(
        &self,
        start: usize,
        mut stop: impl FnMut(usize, u8) -> bool,
    ) -> Option<usize> {
        let mut string_end = 0;
        // After a quote that does not close, the other quotes on its line are ordinary characters.
        let mut unclosed = false;
        let mut bytes = self.text.bytes().enumerate().skip(start);
        let found = bytes.find(|&(at, byte)| {
            if at < string_end {
                return false;
            }
            match byte {
                b'\n' => unclosed = false,
                b'"' => {
                    string_end = if unclosed {
                        0
                    } else {
                        quoted_end(self.text, at).unwrap_or_default()
                    };
                    unclosed = string_end == 0;
                }
                _ => {}
            }
            stop(at, byte)
        });
        found.map(|(at, _)| at)
    }

    /// What is in the brackets that open here, which may run over several lines.
    fn brackets(&mut self) -> Result<Option<&'a str>> {
        let Some(open) = self.eat(Kind::Mark(b'(')) else {
            return Ok(None);
        };
        let mut depth = 1;
        let close = self.outside_strings(open.end, |_, byte| {
            match byte {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            depth == 0
        });
        let close = close.ok_or_else(|| self.fault(open.start, "the ( here is not closed"))?;
        self.at = close + 1;
        Ok(Some(self.text[open.end..close].trim()))
    }

    /// The rest of a message's line. In a block it ends at the `}` that closes the block.
    fn said(&mut self, depth: usize) -> Result<String> {
        if self.eat(Kind::Mark(b':')).is_none() {
            let next = self.peek();
            if !matches!(
                next.kind,
                Kind::Break | Kind::Comment | Kind::End | Kind::Mark(b'}')
            ) {
                return Err(self.expected("the : before a message's text"));
            }
            return Ok(String::new());
        }
        let line = self.text[self.at..].split('\n').next().unwrap_or_default();
        let mut inner = 0;
        let end = line.find(|c| {
            match c {
                '{' => inner += 1,
                '}' if inner == 0 => return depth > 0,
                '}' => inner -= 1,
                _ => {}
            }
            false
        });
        let line = &line[..end.unwrap_or(line.len())];
        self.at += line.len();
        self.shown(line)
    }

    /// Skip line breaks and wrappers such as `@startuml`, keeping the comments between them.
    fn skip(&mut self) {
        loop {
            let token = self.peek();
            match token.kind {
                Kind::Break => {}
                Kind::Comment => self.comments.push(&self.word(token)[2..]),
                Kind::Annotator
                    if ["@startuml", "@enduml", "@startzenuml", "@endzenuml"]
                        .iter()
                        .any(|wrapper| self.word(token).eq_ignore_ascii_case(wrapper)) => {}
                _ => return,
            }
            self.at = token.end;
        }
    }

    /// Draw the comments above what comes next.
    fn comment(&mut self) -> Result<()> {
        let comments = std::mem::take(&mut self.comments);
        if comments.is_empty() {
            return Ok(());
        }
        let mut link = false;
        let lines: Result<Vec<String>> = comments
            .iter()
            .map(|comment| self.drawn(comment, true, &mut link))
            .collect();
        self.step(Step::Note(Over::Next, lines?.join("\n")))
    }

    /// Read statements to the end of the text, or in a block to the `}` that closes it.
    fn block(&mut self, caller: Option<usize>, parent: Option<usize>, depth: usize) -> Result<()> {
        loop {
            self.skip();
            let token = self.peek();
            match token.kind {
                Kind::End => return Ok(()),
                Kind::Mark(b'}') if depth > 0 => return Ok(()),
                Kind::Mark(b'}') => return Err(self.fault(token.start, "this } closes no block")),
                _ => self.statement(token, caller, parent, depth)?,
            }
            debug_assert!(self.at > token.start, "a statement was read");
        }
    }

    /// Read the block in braces that `kind` needs.
    fn braces(
        &mut self,
        kind: &str,
        caller: Option<usize>,
        parent: Option<usize>,
        depth: usize,
    ) -> Result<()> {
        while self.eat(Kind::Break).is_some() {}
        let Some(open) = self.eat(Kind::Mark(b'{')) else {
            return Err(self.expected(&format!("a {{ to start the block of {kind}")));
        };
        if depth == MAX_NESTING {
            let deepest = format!("blocks nest at most {MAX_NESTING} deep");
            return Err(self.fault(open.start, &deepest));
        }
        self.block(caller, parent, depth + 1)?;
        self.comments.clear();
        if self.eat(Kind::Mark(b'}')).is_none() {
            return Err(self.fault(open.start, "the block that starts here is not closed"));
        }
        Ok(())
    }

    fn statement(
        &mut self,
        token: Token,
        caller: Option<usize>,
        parent: Option<usize>,
        depth: usize,
    ) -> Result<()> {
        let word = self.word(token);
        let next = self.token(token.end);
        match word {
            "title"
                if (token.start == 0 || self.text.as_bytes()[token.start - 1] == b'\n')
                    && !matches!(
                        next.kind,
                        Kind::Mark(b'=' | b'.' | b'(' | b':') | Kind::Arrow | Kind::Reply
                    ) =>
            {
                let line = self.text[token.end..]
                    .split('\n')
                    .next()
                    .unwrap_or_default();
                self.at = token.end + line.len();
                self.title = Some(self.shown(line)?).filter(|title| !title.is_empty());
                self.comments.clear();
                return Ok(());
            }
            "group" => return self.group(),
            "if" | "while" | "for" | "forEach" | "foreach" | "loop" | "opt" | "par"
            | "critical" | "section" | "frame" | "try" | "{" => {
                self.comment()?;
                self.at = if word == "{" { token.start } else { token.end };
                return self.fragment(word, caller, parent, depth);
            }
            "ref" => {
                self.comment()?;
                self.at = token.end;
                return self.reference();
            }
            "return" => {
                self.comment()?;
                self.at = token.end;
                let from = self.top(caller)?;
                let value = self.value()?;
                return self.message(from, parent.unwrap_or(from), b'.', value);
            }
            "const" | "readonly" | "static" => {
                self.at = token.end;
                let assigned = self.assigned()?;
                return self.call(assigned, caller, depth);
            }
            "await" | "new" => return self.call(Assigned(None), caller, depth),
            "else" | "catch" | "finally" => {
                let first = if word == "else" { "if" } else { "try" };
                return Err(self.fault(token.start, &format!("{word} follows no {first}")));
            }
            _ => {}
        }
        if self.text[token.start..].starts_with("==") {
            let line = self.text[token.start..]
                .split('\n')
                .next()
                .unwrap_or_default();
            self.at = token.start + line.len();
            self.comment()?;
            let text = self.shown(line)?;
            return self.step(Step::Note(Over::All, text));
        }
        if token.kind == Kind::Annotator {
            if word.eq_ignore_ascii_case("@return") || word.eq_ignore_ascii_case("@reply") {
                self.at = token.end;
                self.skip();
                return self.arrow(depth, true);
            }
            if word.eq_ignore_ascii_case("@starter") && next.kind == Kind::Mark(b'(') {
                self.at = next.end;
                let id = self.participant("the starter's name")?;
                self.starter = Some(id);
                self.comments.clear();
                return match self.eat(Kind::Mark(b')')) {
                    Some(_) => Ok(()),
                    None => Err(self.expected("a ) after the starter's name")),
                };
            }
        }
        // What follows any `[emoji]` says what this is.
        let (token, next) = (self.ahead(0), self.ahead(1));
        let named = token.kind == Kind::Name;
        if !named && token.kind != Kind::Quoted {
            return self.declaration(None);
        }
        match next.kind {
            Kind::Arrow | Kind::Reply => self.arrow(depth, false),
            Kind::Mark(b':') => {
                self.comment()?;
                let from = self.top(caller)?;
                let to = self.participant("a participant")?;
                let text = self.said(depth)?;
                self.message(from, to, b'-', text)
            }
            Kind::Mark(b'.' | b'(') => self.call(Assigned(None), caller, depth),
            Kind::Mark(b'=') => {
                let assigned = self.assigned()?;
                self.call(assigned, caller, depth)
            }
            Kind::Name if named && self.token(next.end).kind == Kind::Mark(b'=') => {
                let assigned = self.assigned()?;
                self.call(assigned, caller, depth)
            }
            // Once there is a message, a name on its own is a call.
            _ if self.word(next) == "as"
                || matches!(next.kind, Kind::Colour | Kind::Number)
                || depth == 0 && self.steps.is_empty() && self.starter.is_none() =>
            {
                self.declaration(None)
            }
            _ => self.call(Assigned(None), caller, depth),
        }
    }

    /// `Type name =`, with or without the type.
    fn assigned(&mut self) -> Result<Assigned<'a>> {
        let mut name = self.peek();
        self.name("a variable's name")?;
        if self.peek().kind == Kind::Name {
            name = self.peek();
            self.at = name.end;
        }
        match self.eat(Kind::Mark(b'=')) {
            Some(_) => Ok(Assigned(Some(self.word(name)))),
            None => Err(self.expected("the = after a variable's name")),
        }
    }

    /// What `return` gives back.
    fn value(&mut self) -> Result<String> {
        let bytes = self.text.as_bytes();
        let start = self.at;
        let end = self.outside_strings(start, |at, byte| {
            matches!(byte, b'\n' | b';' | b'}') || bytes[at..].starts_with(b"//")
        });
        self.at = end.unwrap_or(bytes.len());
        self.shown(&unquoted(self.text[start..self.at].trim()))
    }

    /// `A->B: text`, `A-->B: text` or `A->B.method()`.
    fn arrow(&mut self, depth: usize, reply: bool) -> Result<()> {
        let from = self.participant("the participant that replies")?;
        let stroke = if self.eat(Kind::Reply).is_some() {
            b'.'
        } else if self.eat(Kind::Arrow).is_some() {
            if reply { b'.' } else { b'-' }
        } else {
            return Err(self.expected("an arrow"));
        };
        let new = self.word(self.peek()) == "new";
        if stroke == b'-' && (new || self.ahead(1).kind == Kind::Mark(b'.')) {
            return self.call(Assigned(None), Some(from), depth);
        }
        self.comment()?;
        let to = self.participant("a participant after the arrow")?;
        let text = self.said(depth)?;
        self.message(from, to, stroke, text)
    }

    /// `A.method()`, `method()`, `method`, `new A()` or `A->B.method()`, and any block it opens.
    fn call(&mut self, assigned: Assigned, mut caller: Option<usize>, depth: usize) -> Result<()> {
        if self.word(self.peek()) == "await" {
            self.at = self.peek().end;
        }
        self.comment()?;
        if self.ahead(1).kind == Kind::Arrow {
            caller = Some(self.participant("a participant")?);
            self.eat(Kind::Arrow);
        }
        let from = self.top(caller)?;
        let known = self.people.len();
        let new = self.word(self.peek()) == "new";
        let mut text = String::new();
        let to = if new {
            self.at = self.peek().end;
            let name = unquoted(self.word(self.ahead(0)));
            let to = self.participant_as(assigned.0, "the participant that new makes")?;
            let args = self.brackets()?.unwrap_or_default();
            text = format!("new {name}({args})");
            to
        } else if self.ahead(1).kind == Kind::Mark(b'.') {
            let to = self.participant("a participant")?;
            while self.eat(Kind::Mark(b'.')).is_some() {
                let method = self.peek();
                if !matches!(method.kind, Kind::Name | Kind::Quoted | Kind::Number) {
                    return Err(self.expected("a method after the ."));
                }
                self.at = method.end;
                if !text.is_empty() {
                    text.push('.');
                }
                text.push_str(&unquoted(self.word(method)));
                if let Some(args) = self.brackets()? {
                    text.extend(["(", args, ")"]);
                }
            }
            to
        } else {
            let (name, emoji) = self.name("a statement")?;
            text = format!("{emoji}{name}");
            if let Some(args) = self.brackets()? {
                text.extend(["(", args, ")"]);
            }
            from
        };
        let text = self.shown(&text)?;
        self.step(Step::Message {
            from,
            to,
            stroke: b'-',
            creates: new && to == known,
            text,
        })?;
        if self.peek().kind == Kind::Mark(b'{') {
            self.braces("a call", Some(to), Some(from), depth)?;
        }
        if let Assigned(Some(variable)) = assigned {
            let variable = self.shown(variable)?;
            self.message(to, from, b'.', variable)?;
        }
        Ok(())
    }

    /// A block's text: in brackets, in quotes or in words.
    fn heading(&mut self) -> Result<String> {
        let text = match self.brackets()? {
            Some(text) => unquoted(text),
            None => {
                let emoji = self.emoji();
                let start = self.peek().start;
                if let Some(quoted) = self.eat(Kind::Quoted) {
                    format!("{emoji} {}", unescaped(self.word(quoted)))
                } else {
                    while matches!(self.peek().kind, Kind::Name | Kind::Number) {
                        self.at = self.peek().end;
                    }
                    format!("{emoji} {}", &self.text[start..self.at.max(start)])
                }
            }
        };
        self.shown(&text)
    }

    /// The word after any line breaks, if it is `word`.
    fn follows(&mut self, word: &str) -> bool {
        let mut token = self.peek();
        while self.word(token) == "\n" {
            token = self.token(token.end);
        }
        let found = self.word(token) == word;
        if found {
            self.at = token.end;
        }
        found
    }

    fn fragment(
        &mut self,
        kind: &str,
        caller: Option<usize>,
        parent: Option<usize>,
        depth: usize,
    ) -> Result<()> {
        let drawn = match kind {
            "if" => "alt",
            "while" | "for" | "forEach" | "foreach" => "loop",
            "frame" | "{" => "section",
            _ => kind,
        };
        let text = match kind {
            "try" => String::new(),
            _ => self.heading()?,
        };
        self.step(Step::Block(Event::Open(headed(drawn, &text))))?;
        self.braces(kind, caller, parent, depth)?;
        while kind == "if" && self.follows("else") {
            let last = !self.follows("if");
            let text = if last { String::new() } else { self.heading()? };
            self.step(Step::Block(Event::Divide(headed("else", &text))))?;
            self.braces("else", caller, parent, depth)?;
            if last {
                break;
            }
        }
        if kind == "try" {
            while self.follows("catch") {
                let text = self.brackets()?.unwrap_or_default();
                let text = self.shown(text)?;
                self.step(Step::Block(Event::Divide(headed("catch", &text))))?;
                self.braces("catch", caller, parent, depth)?;
            }
            if self.follows("finally") {
                self.step(Step::Block(Event::Divide("finally".into())))?;
                self.braces("finally", caller, parent, depth)?;
            }
        }
        self.step(Step::Block(Event::End))
    }

    /// `ref("title", A, B)`.
    fn reference(&mut self) -> Result<()> {
        if self.eat(Kind::Mark(b'(')).is_none() {
            return Err(self.expected("a ( after ref"));
        }
        while self.eat(Kind::Break).is_some() {}
        let title = self.name("a title")?.0;
        let mut over: Option<(usize, usize)> = None;
        loop {
            while self.eat(Kind::Break).is_some() {}
            if self.eat(Kind::Mark(b')')).is_some() {
                break;
            }
            if self.eat(Kind::Mark(b',')).is_none() {
                return Err(self.expected("a , or ) in ref"));
            }
            while self.eat(Kind::Break).is_some() {}
            let id = self.participant("a participant in ref")?;
            let (first, last) = over.unwrap_or((id, id));
            over = Some((first.min(id), last.max(id)));
        }
        let text = headed("ref", &self.shown(&title)?);
        let over = over.map_or(Over::All, |(first, last)| Over::These(first, last));
        self.step(Step::Note(over, text))
    }

    /// `group name { A B }`.
    fn group(&mut self) -> Result<()> {
        self.at = self.peek().end;
        self.comments.clear();
        let mut name = String::new();
        while self.peek().kind != Kind::Mark(b'{') {
            if self.eat(Kind::Colour).is_some() || self.eat(Kind::Break).is_some() {
                continue;
            }
            let (word, emoji) = self.name("a group's name or {")?;
            name.extend([" ", emoji, " ", &word]);
        }
        let open = self.peek();
        self.at = open.end;
        let id = self.groups.len();
        let name = self.shown(&name)?.replace('\n', " ");
        self.groups.push(name);
        loop {
            self.skip();
            let token = self.peek();
            match token.kind {
                Kind::Mark(b'}') => break,
                Kind::End => return Err(self.fault(open.start, "the group here is not closed")),
                _ if self.word(token) == "group" => {
                    return Err(self.fault(token.start, "a group holds no other group"));
                }
                _ => self.declaration(Some(id))?,
            }
            debug_assert!(self.at > token.start, "a declaration was read");
        }
        self.at = self.peek().end;
        self.comments.clear();
        Ok(())
    }

    /// `@Actor <<text>> A as "Alice" #colour`, in `group` if it is in one.
    fn declaration(&mut self, group: Option<usize>) -> Result<()> {
        self.comments.clear();
        let (mut annotator, mut stereotype) = (None, None);
        let mut starts = false;
        loop {
            let token = self.peek();
            match token.kind {
                Kind::Annotator if self.word(token).eq_ignore_ascii_case("@starter") => {
                    starts = true;
                }
                Kind::Annotator => annotator = Some(self.word(token)),
                Kind::Stereotype => {
                    self.at = token.end;
                    let text = self.word(token);
                    let text = self.shown(&text[2..text.len() - 2])?;
                    stereotype = Some(format!("<<{}>>", text.replace('\n', " ")));
                }
                _ => break,
            }
            self.at = token.end;
        }
        let id = self.participant("a statement")?;
        if self.word(self.peek()) == "as" {
            self.at = self.peek().end;
            let (name, emoji) = self.name("a name after as")?;
            self.people[id].label = self.shown(&format!("{emoji} {name}"))?;
        }
        while self.eat(Kind::Colour).is_some() || self.eat(Kind::Number).is_some() {}
        let person = &mut self.people[id];
        person.annotator = annotator.or(person.annotator);
        person.stereotype = stereotype.or(person.stereotype.take());
        person.group = group.or(person.group);
        if starts {
            self.starter = Some(id);
        }
        let next = self.peek();
        match next.kind {
            Kind::Name
            | Kind::Quoted
            | Kind::Annotator
            | Kind::Stereotype
            | Kind::Break
            | Kind::Comment
            | Kind::End
            | Kind::Mark(b'[' | b'{' | b'}') => Ok(()),
            _ => Err(self.expected("a message or another participant")),
        }
    }

    /// The chart with its participants in the order they are drawn: whoever sends the first
    /// message unnamed, then each as it comes, with those of a group side by side.
    fn finish(self) -> Result<Diagram> {
        if self.people.is_empty() {
            return Err("A zenuml diagram needs at least one participant".into());
        }
        let place = |id: usize| {
            let group = self.people[id].group;
            let first =
                (self.people.iter()).position(|other| group.is_some() && other.group == group);
            (self.ids.get(STARTER) != Some(&id), first.unwrap_or(id), id)
        };
        let mut order: Vec<usize> = (0..self.people.len()).collect();
        order.sort_by_key(|&id| place(id));
        let mut places = vec![0; order.len()];
        for (at, &id) in order.iter().enumerate() {
            places[id] = at;
        }
        let mut lanes = Vec::new();
        for (group, title) in self.groups.into_iter().enumerate() {
            let members = order.iter().map(|&id| self.people[id].group == Some(group));
            let members: Vec<bool> = members.collect();
            if let Some(first) = members.iter().position(|&member| member) {
                let count = members.iter().filter(|&&member| member).count();
                lanes.push(Lane {
                    title,
                    first,
                    last: first + count - 1,
                });
            }
        }
        let mut labels = vec![String::new(); order.len()];
        for (person, &at) in self.people.into_iter().zip(&places) {
            let label = format!("{} {}", person.emoji, person.label);
            let mut lines: Vec<&str> = person.annotator.into_iter().collect();
            lines.extend(person.stereotype.as_deref());
            lines.push(label.trim());
            labels[at] = lines.join("\n");
        }
        // From the last, so that each comment finds the message after it.
        let mut next = (0, labels.len() - 1);
        let mut events = Vec::with_capacity(self.steps.len());
        for step in self.steps.into_iter().rev() {
            events.push(match step {
                Step::Message {
                    from,
                    to,
                    stroke,
                    creates,
                    text,
                } => {
                    let (from, to) = (places[from], places[to]);
                    next = (from.min(to), from.max(to));
                    Event::Message(
                        Arrow {
                            from,
                            to,
                            stroke,
                            tail: None,
                            head: Some(b'>'),
                            dots: (false, false),
                            boxed: creates.then_some(to),
                            creates,
                        },
                        text,
                    )
                }
                Step::Note(over, text) => {
                    let (first, last) = match over {
                        Over::Next => next,
                        Over::All => (0, labels.len() - 1),
                        Over::These(a, b) => {
                            // Those between them may be drawn elsewhere.
                            (places[a].min(places[b]), places[a].max(places[b]))
                        }
                    };
                    Event::Note {
                        first,
                        last,
                        place: Place::Over,
                        text,
                    }
                }
                Step::Block(event) => event,
            });
        }
        events.reverse();
        Ok(Diagram {
            labels,
            events,
            lanes,
        })
    }
}

#[cfg(test)]
mod tests;
