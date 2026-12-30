// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Gantt charts (`gantt`) drawn as dated task bars on a shared time axis; see [`gantt`].

mod dates;
mod draw;

use super::{decode, decode_span, entity_length};
use crate::{Frame, MAX_HEIGHT, MAX_INPUT_BYTES, MAX_WIDTH, Result};
use dates::{
    DAY, HOUR, Length, MAX_SPAN, MINUTE, SECOND, WEEKDAYS, add_months, format_axis, names_date,
    parse_date, parse_length,
};
use std::collections::{HashMap, HashSet};

/// Each task takes a row, so no more can be drawn.
const MAX_TASKS: usize = MAX_HEIGHT;
/// Width of a chart drawn without `--max-width`, unless its labels need more.
const DEFAULT_WIDTH: usize = 100;

/// Draw a Mermaid Gantt chart (`gantt`) as task bars against a dated axis in printable ASCII.
///
/// The source starts with `gantt` and may sit inside one Markdown code block fenced with
/// ```` ``` ```` or `~~~`. Each line is one statement and lines starting `%%` are comments.
/// Keywords are read in any case, as Mermaid's lexer reads them. A `title` or `section` takes
/// the rest of its line, `;` included; a `;` in a setting's value or a task's metadata outside
/// an entity code such as `#59;` is refused, since Mermaid ends either there, as is a `title`,
/// `section`, `excludes`, `includes`, `todayMarker` or `tickInterval` with no value.
///
/// - `title`, `section` and tasks written `Name : metadata`, where the metadata is optional
///   tags (`done`, `active`, `crit`, `milestone`, `vert`), then an optional id, an optional start (a date
///   or `after id ...`) and an end (a date, a length such as `3d`, `20h`, `2w` or `1M`, or
///   `until id ...`). A task without a start begins where the task before it ends. As in
///   Mermaid, an end date is read only when a `dateFormat` line is written; without one the
///   task ends at its start.
/// - `dateFormat` reads dates written with `YYYY` or `YY`, `MMMM`, `MMM`, `MM` or `M`, `DD` or
///   `D`, `HH` or `H`, `mm` or `m`, `ss` or `s`, and `SSS` (default `YYYY-MM-DD`), a time alone such as `HH:mm`, or a count of seconds (`X`) or
///   milliseconds (`x`). A month with no year or a day with no month is refused, as Mermaid takes
///   what is missing from today. Mermaid 12.3.0 reads a start in `X` as milliseconds; it is
///   seconds here, as an end is.
/// - `axisFormat` labels the axis with d3's fields, such as `%Y`, `%m`, `%d`, `%b`, `%a`, `%H`,
///   `%I`, `%M`, `%p` and `%V` (default `%Y-%m-%d`, or `%H:%M` for a time alone, which takes no
///   field of a date).
/// - `excludes` (dates, weekday names or `weekends`), `includes`, `weekend friday` and
///   `inclusiveEndDates` change task ends as Mermaid does; excluded days are not drawn.
/// - Bars are drawn `=` for a task, `#` done, `>` active, `!` critical and `*` for a milestone,
///   and a `vert` task as a line of `|` down the chart, with a legend for the kinds used. Display settings (`todayMarker`, `tickInterval`,
///   `weekday` before a day name), `click <id>` with `href "link"`, `call name()` or
///   one of each, `accTitle` and `accDescr` are skipped. A line starting `weekday` or `weekend`
///   before anything but a whole day name is a task, and a `call` or `href "` outside
///   a `click` line, a date at a statement's start and more text after `topAxis` or
///   `inclusiveEndDates`
///   are refused, as Mermaid reads them.
///
/// ```
/// use apollinaire_ascii::diagram::gantt;
/// let chart = gantt("gantt\n  section Build\n  Design :a1, 2026-01-05, 1d\n  Code :after a1, 2d")?;
/// assert_eq!(
///     chart.text().lines().map(str::trim_end).collect::<Vec<_>>(),
///     [
///         "Build",
///         "  Design ==========",
///         "  Code             ====================",
///         "         +-------------------+---------",
///         "         2026-01-05          2026-01-07",
///         "= task",
///     ]
/// );
/// # Ok::<(), String>(())
/// ```
pub fn gantt(source: &str) -> Result<Frame> {
    super::with_front_title(source, gantt_fitted)
}

pub(super) fn gantt_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The Gantt chart exceeds the 16 MiB input limit".into());
    }
    let mut reader = Reader {
        date_format: (0, "YYYY-MM-DD".into()),
        axis_format: (0, "%Y-%m-%d".into()),
        ..Reader::default()
    };
    super::mermaid_lines_with(
        source,
        |_, _, _| Ok(()),
        |number, line| reader.line(number, line),
    )?;
    if let Some(held) = &reader.held {
        return Err(format!("Line {}: {UNCLOSED}", held.line));
    }
    if reader.init_directives == 1
        && reader.has_wrap
        && let Some(line) = reader.one_word_init
    {
        return Err(format!("Line {line}: {INIT_WRAP}"));
    }
    if !reader.started {
        return Err("A Gantt chart starts with gantt".into());
    }
    if reader.tasks.is_empty() {
        return Err("A Gantt chart needs at least one task".into());
    }
    let format = &reader.date_format.1;
    if format.len() > 1 && names_date(format) == Some(false) {
        let (line, axis) = &mut reader.axis_format;
        if *line == 0 {
            *axis = "%H:%M".into();
        } else if (axis.replace("%%", "").split('%').skip(1)).any(|field| {
            let field = field.trim_start_matches(['-', '_', '0']);
            field.starts_with(|c| "YyGgmdejUWVuwqbBaAcxsQ".contains(c))
        }) {
            return Err(format!(
                "Line {line}: axisFormat names a date, but the dateFormat has times alone"
            ));
        }
    }
    draw::draw(&reader, &resolve(&reader)?, max_width)
}

#[derive(Default, Clone, Copy)]
struct Tags {
    done: bool,
    active: bool,
    crit: bool,
    milestone: bool,
    vert: bool,
}

struct Task {
    line: usize,
    name: String,
    section: Option<usize>,
    id: Option<String>,
    tags: Tags,
    /// `None` starts where the task before ends.
    start: Option<String>,
    end: String,
}

#[derive(Default)]
struct Reader {
    started: bool,
    in_block: bool,
    title: Option<String>,
    date_format: (usize, String),
    axis_format: (usize, String),
    excludes: Vec<(usize, String)>,
    includes: Vec<(usize, String)>,
    inclusive_end: bool,
    friday_weekend: bool,
    sections: Vec<String>,
    tasks: Vec<Task>,
    /// Set while reading a line whose directive needs later lines: the refusal if they never
    /// come.
    open: Option<Hold>,
    held: Option<Held>,
    /// True after a whitespace-only line outside `accDescr`: Mermaid's `\s+` spans across it and
    /// any indent on the next line, exposing `%%{` to `open_directive`.
    after_ws: bool,
    /// Number of `init` or `initialize` directives seen across the diagram.
    init_directives: usize,
    /// Line of a one-word `init`/`initialize` directive, which Mermaid sets `.wrap` on and fails
    /// when it is the only `init` directive beside `%%{wrap}%%`.
    one_word_init: Option<usize>,
    /// Whether any `%%{wrap}%%` directive appeared in the diagram.
    has_wrap: bool,
}

/// A statement whose directive is not closed yet, with the lines read since.
struct Held {
    line: usize,
    text: String,
    hold: Hold,
    /// How many times the text has been read again for a later line.
    rereads: usize,
}

/// Why a statement waits for later lines, and which of them can change how it reads.
#[derive(Clone, Copy)]
enum Hold {
    /// The directive's arguments are not known yet: any word on a later line begins them.
    Pending,
    /// A word ended the line: only a `}%%` can follow it without an error.
    Word,
    /// Arguments in braces: only a line with a `}%%` can close the directive.
    Unclosed,
}

/// Keywords, in lower case, whose values Mermaid's lexer ends at a `;`.
const SETTINGS: &[&str] = &[
    "dateformat",
    "axisformat",
    "excludes",
    "includes",
    "todaymarker",
    "tickinterval",
];

/// Whether `text` holds a `;` outside an entity code such as `#59;`.
fn bare_semicolon(text: &str) -> bool {
    let mut rest = text;
    while let Some(at) = rest.find(['#', ';']) {
        rest = &rest[at..];
        if rest.starts_with(';') {
            return true;
        }
        rest = &rest[entity_length(rest).unwrap_or(1)..];
    }
    false
}

/// The refusal of a `;` where Mermaid ends a value or a task's metadata, leaving the rest of
/// the line to be read as a task name.
fn semicolon(number: usize) -> String {
    format!(
        "Line {number}: Mermaid ends a value or a task's metadata at a ;, so put each statement on its own line, or write #59; for a ; in text"
    )
}

/// Whether a statement is one of Mermaid's accessibility lines, which are skipped, and if so
/// whether it opens an `accDescr {` block. As Mermaid's lexer does, in any case: `accTitle` or
/// `accDescr` before `:`, or `accDescr` before `{`. A task named `accTitleX` is a task.
fn accessibility(stmt: &str) -> Option<bool> {
    let after = |word: &str| {
        stmt.get(..word.len())
            .filter(|head| head.eq_ignore_ascii_case(word))
            .map(|_| &stmt[word.len()..])
    };
    let title = after("accTitle").map(str::trim_start);
    let description = after("accDescr").map(str::trim_start);
    if title.is_some_and(|rest| rest.starts_with(':'))
        || description.is_some_and(|rest| rest.starts_with(':'))
    {
        return Some(false);
    }
    description
        .filter(|rest| rest.starts_with('{'))
        .map(|rest| !rest.contains('}'))
}

/// Checks the clauses after `click`'s task id as gantt.jison's `clickStatement` reads them:
/// `call name(args)` or `href "link"` straight after the id, at most one of each, then
/// nothing but a `%` comment. Its
/// `<callbackname>[^(]*`, `<callbackargs>[^)]*` and `<href>[^"]*` run over later lines until
/// the `(`, `)` or `"` comes.
fn click(number: usize, rest: &str) -> Result<()> {
    let refuse = |message: &str| Err(format!("Line {number}: {message}"));
    let rest = rest.trim_start();
    let mut clauses = rest.split_once(' ').map_or("", |(_, r)| r.trim_start());
    // Whether exactly 1 space came before `clauses` (`[^\}]\%\%*` eats 1 space before `%%{`).
    let mut single_space = true;
    let (mut called, mut linked) = (false, false);
    // Whether a clause gave the parser a name or link token.
    let mut token = false;
    loop {
        let (word, after) = clauses
            .split_once(' ')
            .map_or((clauses, ""), |(w, a)| (w, a.trim_start()));
        if word.eq_ignore_ascii_case("call") && !called && !after.is_empty() {
            called = true;
            let Some((open, close)) = after
                .find('(')
                .and_then(|open| after[open..].find(')').map(|close| (open, open + close)))
            else {
                return refuse(
                    "Mermaid reads every later line into a call with no ( and ) after its name; add (), as in call name()",
                );
            };
            if open == 0 && !after[1..close].trim().is_empty() {
                return refuse(EMPTY_CLICK);
            }
            token |= open > 0;
            single_space = single_leading_space(&after[close + 1..]);
            clauses = after[close + 1..].trim_start();
        } else if word.eq_ignore_ascii_case("href") && !linked && after.starts_with('"') {
            linked = true;
            let Some(close) = after[1..].find('"') else {
                return refuse(
                    "Mermaid reads every later line into a link with no closing \"; end the link with \"",
                );
            };
            token |= close > 0;
            single_space = single_leading_space(&after[close + 2..]);
            clauses = after[close + 2..].trim_start();
        } else if (called || linked)
            && !word.eq_ignore_ascii_case("call")
            && !word.eq_ignore_ascii_case("href")
        {
            if only_comment(clauses, single_space) {
                break;
            }
            return refuse(
                "this tool reads only a directive or a % comment after a click's last clause; put the rest on its own line",
            );
        } else {
            return refuse(
                "click needs a task id, then href \"link\" or call name(); start a task's name with another word",
            );
        }
        if clauses.is_empty() {
            break;
        }
    }
    if token { Ok(()) } else { refuse(EMPTY_CLICK) }
}

/// Mermaid deletes each directive before lexing: `%%{`, a word, then arguments up to `}%%` or
/// the end of the text, over later lines; arguments starting with a word end after that word,
/// and a `}%%` after it closes the directive too.
const UNCLOSED: &str = "Mermaid deletes a directive up to its first }%% or the end of the text, later lines included; end the directive with }%%";
const WORD_DIRECTIVE: &str = "Mermaid ends a directive whose arguments start with a word after that word, leaving the rest of the arguments in the line; write the arguments in braces, as in %%{init: {}}%%";
const LINE_END: &str = "this tool does not read %%{ at the end of a line, as Mermaid takes a word on the next line as the directive's name";
const OPEN_DIRECTIVE: &str = "Mermaid reads %%{ without a directive name as an open directive after 2 or more spaces, after a whitespace line or before gantt; write a %% comment without { or name the directive";
const INIT_WRAP: &str = "Mermaid fails when a lone one-word init directive sits beside %%{wrap}%% because it sets wrap on that string; write the init arguments in braces, as in %%{init: {}}%%";
/// The most text a statement may hold with the later lines its directive runs over, so one
/// cannot make this reader rescan the whole input for each line.
const MAX_DIRECTIVE: usize = 64 * 1024;
/// The times a statement is read again for the later lines of its directive, so that the
/// reading takes time in proportion to the input.
const MAX_REREADS: usize = 16;
const REREAD_LIMIT: &str = "this tool reads a statement again at most 16 times for the later lines of its directive; end the directive with }%% sooner";
const LONG_DIRECTIVE: &str = "this tool reads a statement and the later lines of its directive over at most 64 KiB together; end the directive with }%% sooner";

/// Summary of complete directives removed from one statement.
#[derive(Default)]
struct Directives {
    inits: usize,
    one_word_init: bool,
    wrap: bool,
}

/// `text` with each directive Mermaid deletes cut out. A directive that needs a later line is
/// recorded in `open` as the refusal for a text that ends first, and what is left of `text`
/// is then not read.
fn without_directives(
    number: usize,
    text: &str,
    open: &mut Option<Hold>,
) -> Result<(String, Directives)> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let (mut kept, mut text, mut seen) = (String::new(), text, Directives::default());
    while let Some((at, body)) = text
        .match_indices("%%{")
        .map(|(at, _)| (at, &text[at + 3..]))
        .find(|(_, body)| body.trim_start().is_empty() || body.trim_start().starts_with(word))
    {
        if body.trim_start().is_empty() {
            return Err(format!("Line {number}: {LINE_END}"));
        }
        kept.push_str(&text[..at]);
        let trimmed = body.trim_start();
        let name_end = trimmed.find(|c: char| !word(c)).unwrap_or(trimmed.len());
        let name = &trimmed[..name_end];
        let is_init = name.ends_with("init") || name.ends_with("initialize");
        let is_wrap = name == "wrap";
        let args = trimmed[name_end..].trim_start();
        let args = args.strip_prefix(':').map_or(args, str::trim_start);
        if args.starts_with(word) {
            let tail = args.trim_start_matches(word).trim_start();
            if tail.is_empty() {
                *open = Some(Hold::Word);
                return Ok((String::new(), Directives::default()));
            }
            let Some(after) = tail.strip_prefix("}%%") else {
                return Err(format!("Line {number}: {WORD_DIRECTIVE}"));
            };
            if is_init {
                seen.inits += 1;
                seen.one_word_init = true;
            }
            seen.wrap |= is_wrap;
            text = after;
            continue;
        }
        let Some(end) = body.find("}%%") else {
            *open = Some(if args.is_empty() {
                Hold::Pending
            } else {
                Hold::Unclosed
            });
            return Ok((String::new(), Directives::default()));
        };
        if is_init {
            seen.inits += 1;
        }
        seen.wrap |= is_wrap;
        text = &body[end + 3..];
    }
    kept.push_str(text);
    Ok((kept, seen))
}

/// Whether `after` starts with exactly 1 space before its next non-space character: Mermaid's
/// `[^\}]\%\%*` skips `%%{` after 1 space, whilst 0 spaces or 2+ spaces (eaten by `\s+`) reach
/// its `open_directive` rule.
fn single_leading_space(after: &str) -> bool {
    after.starts_with(' ') && !after[1..].starts_with(' ')
}

/// `text` with each `</br>` as a `<br>`, which Mermaid 13 reads it as in a section's title alone.
fn closing_breaks(text: &str) -> String {
    let mut parts = text.split("</");
    let mut read = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let name = part.get(..2).unwrap_or_default();
        let rest = part.get(2..).unwrap_or_default().trim_start();
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        let breaks = name.eq_ignore_ascii_case("br") && rest.starts_with('>');
        read.push_str(if breaks { "<" } else { "</" });
        read.push_str(part);
    }
    read
}

/// Whether `text`, the trimmed rest of a line after a token (`single_space` if exactly 1 space
/// came before it) with its directives deleted, is nothing Mermaid reads: the lexer skips a `%`
/// comment, but reads `%%{` without a single preceding space as an open directive.
fn only_comment(text: &str, single_space: bool) -> bool {
    text.is_empty() || (text.starts_with('%') && (single_space || !text.starts_with("%%{")))
}

/// `<callbackname>\([\s]*\)` and `<href>["]` return no token for an empty name or link.
const EMPTY_CLICK: &str = "Mermaid reads no token for an empty call name or link; name the function, as in call name(), or write the link";

impl Reader {
    /// Read one line, or hold it with the later lines a directive in it needs to be closed.
    fn line(&mut self, number: usize, line: &str) -> Result<()> {
        let (number, line, rereads) = match self.held.take() {
            Some(mut held) => {
                held.text.push('\n');
                held.text.push_str(line);
                if held.text.len() > MAX_DIRECTIVE {
                    return Err(format!("Line {}: {LONG_DIRECTIVE}", held.line));
                }
                // A blank line changes nothing. Until the arguments begin, any other line may
                // be their first word; after, only a line with a `}%%` can close the
                // directive. The rest are not read again.
                if line.trim().is_empty()
                    || (matches!(held.hold, Hold::Unclosed) && !line.contains("}%%"))
                {
                    self.held = Some(held);
                    return Ok(());
                }
                if held.rereads == MAX_REREADS {
                    return Err(format!("Line {}: {REREAD_LIMIT}", held.line));
                }
                (held.line, held.text, held.rereads + 1)
            }
            None => (number, line.to_owned(), 0),
        };
        let result = self.read(number, &line);
        if let Some(hold) = self.open.take() {
            self.held = Some(Held {
                line: number,
                text: line,
                hold,
                rereads,
            });
            return Ok(());
        }
        result
    }

    fn read(&mut self, number: usize, line: &str) -> Result<()> {
        // A tab inside a name, title or format is drawn as a space.
        let owned;
        let line = if line.contains('\t') {
            owned = line.replace('\t', " ");
            owned.as_str()
        } else {
            line
        };
        super::visit_line(number, line, &mut |n, l| self.read_spaced(n, l))
    }

    fn read_spaced(&mut self, number: usize, orig: &str) -> Result<()> {
        let (stripped, seen) = without_directives(number, orig, &mut self.open)?;
        self.init_directives += seen.inits;
        if seen.one_word_init {
            self.one_word_init = Some(number);
        }
        self.has_wrap |= seen.wrap;
        if stripped.as_str() == orig {
            self.read_stripped(number, orig)
        } else {
            super::visit_line(number, &stripped, &mut |n, l| self.read_stripped(n, l))
        }
    }

    fn read_stripped(&mut self, number: usize, line: &str) -> Result<()> {
        // Mermaid's Gantt lexer reads one statement a line: `;` ends no statement.
        let indent = line.len() - line.trim_start().len();
        let stmt = line.trim();
        if stmt.is_empty() {
            if !self.in_block && !line.is_empty() {
                self.after_ws = true;
            }
            return Ok(());
        }
        if stmt.starts_with("%%") {
            if !self.in_block
                && stmt.starts_with("%%{")
                && (!self.started || indent >= 2 || self.after_ws)
            {
                return Err(format!("Line {number}: {OPEN_DIRECTIVE}"));
            }
            self.after_ws = false;
            return Ok(());
        }
        if self.in_block {
            self.in_block = !stmt.contains('}');
            return Ok(());
        }
        self.after_ws = false;
        if !self.started {
            let alone = |after: &str| only_comment(after.trim_start(), single_leading_space(after));
            if !stmt.strip_prefix("gantt").is_some_and(alone) {
                return Err(format!("Line {number}: a Gantt chart starts with gantt"));
            }
            self.started = true;
            return Ok(());
        }
        self.statement(number, stmt)
    }

    fn statement(&mut self, number: usize, mut stmt: &str) -> Result<()> {
        if let Some(open) = accessibility(stmt) {
            self.in_block = open;
            return Ok(());
        }
        // The lexer's `\d\d\d\d-\d\d-\d\d\b` returns a token no grammar rule takes.
        let bytes = stmt.as_bytes();
        if bytes.len() >= 10
            && bytes[..10]
                .iter()
                .enumerate()
                .all(|(index, &byte)| match index {
                    4 | 7 => byte == b'-',
                    _ => byte.is_ascii_digit(),
                })
            && !bytes
                .get(10)
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        {
            return Err(format!(
                "Line {number}: Mermaid reads a date at a statement's start as no statement; start a task's name with another word"
            ));
        }
        // These settings end at a word boundary, and the rest of the line is the next statement
        // unless it is a comment.
        for setting in ["topAxis", "inclusiveEndDates"] {
            if let Some((head, after)) = stmt.split_at_checked(setting.len())
                && head.eq_ignore_ascii_case(setting)
                && after.starts_with(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            {
                if !only_comment(after.trim_start(), single_leading_space(after)) {
                    return Err(format!(
                        "Line {number}: Mermaid reads {head} as a setting; put the rest on its own line"
                    ));
                }
                stmt = head;
            }
        }
        let (word, mut rest) = stmt
            .split_once([' ', '\t'])
            .map_or((stmt, ""), |(w, r)| (w, r.trim()));
        // Mermaid's lexer reads keywords in any case.
        let keyword = word.to_ascii_lowercase();
        // `weekday` and `weekend` are settings only before a whole day name, as Mermaid's
        // compiled lexer reads them (`weekday\s+monday\b`, `weekend\s+friday\b`).
        let days: &[&str] = match keyword.as_str() {
            "weekday" => &WEEKDAYS,
            "weekend" => &["friday", "saturday"],
            _ => &[],
        };
        let day = days.iter().copied().find(|day| {
            rest.get(..day.len())
                .is_some_and(|r| r.eq_ignore_ascii_case(day))
                && !rest[day.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        });
        if let Some(day) = day {
            let after = &rest[day.len()..];
            if !only_comment(after.trim_start(), single_leading_space(after)) {
                return Err(format!(
                    "Line {number}: Mermaid reads {word} {} as a setting; put the rest on its own line",
                    &rest[..day.len()]
                ));
            }
            rest = &rest[..day.len()];
        }
        if SETTINGS.contains(&keyword.as_str()) && bare_semicolon(rest) {
            return Err(semicolon(number));
        }
        let tokens = || {
            rest.split([',', ' ', '\t'])
                .filter(|t| !t.is_empty())
                .map(|t| (number, t.to_owned()))
                .collect::<Vec<_>>()
        };
        match keyword.as_str() {
            "dateformat" | "axisformat" if rest.is_empty() => {
                return Err(format!("Line {number}: {word} needs a format"));
            }
            // Mermaid reads the next line as the value of one with none.
            "title" | "section" | "excludes" | "includes" | "todaymarker" | "tickinterval"
                if rest.is_empty() =>
            {
                return Err(format!("Line {number}: {word} needs a value"));
            }
            "title" => self.title = Some(decode(number, rest)?),
            "dateformat" => self.date_format = (number, rest.to_owned()),
            "axisformat" => {
                self.axis_format = (number, super::characters::name(number, rest)?);
            }
            "excludes" => self.excludes.extend(tokens()),
            "includes" => self.includes.extend(tokens()),
            "inclusiveenddates" => self.inclusive_end = true,
            "weekend" if day.is_some() => self.friday_weekend = day == Some("friday"),
            "weekend" if !rest.contains(':') => {
                return Err(format!(
                    "Line {number}: weekend is friday or saturday, not '{rest}'"
                ));
            }
            "call" => {
                return Err(format!(
                    "Line {number}: Mermaid reads call only after click and a task id; start a task's name with another word"
                ));
            }
            "href" if rest.starts_with('"') => {
                return Err(format!(
                    "Line {number}: Mermaid reads href \" only after click and a task id; start a task's name with another word"
                ));
            }
            "click" => click(number, rest)?,
            "section" => {
                if self.sections.len() == MAX_TASKS {
                    return Err(format!(
                        "Line {number}: a Gantt chart has at most {MAX_TASKS} sections"
                    ));
                }
                let text = closing_breaks(rest);
                self.sections.push(decode_span(number, &text, rest)?);
            }
            "weekday" if day.is_some() => {}
            // The axis is drawn once, at the foot.
            "topaxis" | "todaymarker" | "tickinterval" => {}
            _ => self.task(number, stmt)?,
        }
        Ok(())
    }

    fn task(&mut self, number: usize, stmt: &str) -> Result<()> {
        let Some((name, meta)) = stmt.split_once(':') else {
            return Err(format!(
                "Line {number}: '{stmt}' is not a Gantt statement; a task is written Name : metadata"
            ));
        };
        if bare_semicolon(meta) {
            return Err(semicolon(number));
        }
        let name = decode(number, name.trim())?;
        if name.is_empty() {
            return Err(format!("Line {number}: a task needs a name before ':'"));
        }
        if self.tasks.len() == MAX_TASKS {
            return Err(format!(
                "Line {number}: a Gantt chart has at most {MAX_TASKS} tasks"
            ));
        }
        let items: Vec<&str> = meta.split(',').map(str::trim).collect();
        let mut rest = items.as_slice();
        let mut tags = Tags::default();
        while let Some((&first, tail)) = rest.split_first() {
            match first {
                "done" => tags.done = true,
                "active" => tags.active = true,
                "crit" => tags.crit = true,
                "milestone" => tags.milestone = true,
                "vert" => tags.vert = true,
                _ => break,
            }
            rest = tail;
        }
        let (id, start, end) = match rest {
            [end] => (None, None, *end),
            [start, end] => (None, Some(*start), *end),
            [id, start, end] => (Some(*id).filter(|id| !id.is_empty()), Some(*start), *end),
            _ => {
                return Err(format!(
                    "Line {number}: a task's metadata is tags, then [id,] [start,] end"
                ));
            }
        };
        // As in Mermaid, a task whose end is left empty ends at its start.
        if start.map_or(end.is_empty(), str::is_empty) {
            return Err(format!(
                "Line {number}: a task's metadata has an empty item"
            ));
        }
        self.tasks.push(Task {
            line: number,
            name,
            section: self.sections.len().checked_sub(1),
            id: id.map(str::to_owned),
            tags,
            start: start.map(str::to_owned),
            end: end.to_owned(),
        });
        Ok(())
    }
}

/// Each task's start and end in milliseconds since 1970, in source order.
fn resolve(reader: &Reader) -> Result<Vec<(i64, i64, i64)>> {
    let (format_line, format) = (&reader.date_format.0, reader.date_format.1.as_str());
    let Some(dated) = names_date(format) else {
        return Err(format!(
            "Line {format_line}: dateFormat is X, x or made of YYYY or YY, MMMM, MMM, MM or M, DD or D, HH or H, mm or m, ss or s and SSS, each once, with a year if it has a month and a month if it has a day"
        ));
    };
    if let (false, true, Some((number, _))) = (dated, format.len() > 1, reader.excludes.first()) {
        return Err(format!(
            "Line {number}: excludes needs a dateFormat with a year"
        ));
    }
    // As in Mermaid, a word that is no date stands for no day.
    let day_of = |token: &str| {
        let date = parse_date(format, token).or_else(|| parse_date("YYYY-MM-DD", token));
        date.map(|at| at.div_euclid(DAY))
    };
    let mut excluded_days = HashSet::new();
    let mut excluded_weekdays = HashSet::new();
    for (_, token) in &reader.excludes {
        let lower = token.to_ascii_lowercase();
        if lower == "weekends" {
            excluded_weekdays.extend(if reader.friday_weekend {
                [5, 6]
            } else {
                [6, 0]
            });
        } else if let Some(weekday) = WEEKDAYS.iter().position(|w| *w == lower) {
            excluded_weekdays.insert(weekday as i64);
        } else {
            excluded_days.extend(day_of(token));
        }
    }
    let included: HashSet<i64> = reader
        .includes
        .iter()
        .filter_map(|(_, token)| day_of(token))
        .collect();
    let excluded = |at: i64| {
        let day = at.div_euclid(DAY);
        !included.contains(&day)
            && (excluded_days.contains(&day)
                || excluded_weekdays.contains(&(day + 4).rem_euclid(7)))
    };
    let mut ids = HashMap::new();
    // As in Mermaid, an id used twice names its last task.
    for (index, task) in reader.tasks.iter().enumerate() {
        if let Some(id) = &task.id {
            ids.insert(id.as_str(), index);
        }
    }
    let before = |index: usize| {
        let id = reader.tasks[index].id.as_deref();
        id.and_then(|id| ids.get(id)).copied().unwrap_or(index)
    };
    let lookup = |task: &Task, id: &str| {
        ids.get(id)
            .copied()
            .ok_or_else(|| format!("Line {}: no task has the id '{id}'", task.line))
    };
    let date = |task: &Task, text: &str| {
        parse_date(format, text).ok_or_else(|| {
            format!(
                "Line {}: '{text}' is neither a date in the dateFormat {format} nor a length in ms, s, m, h, d, w, M or y",
                task.line
            )
        })
    };
    // Each `after` and `until` list as task indexes, once, without repeats.
    let indexes = |task: &Task, list: &str| -> Result<Vec<usize>> {
        let mut found = list
            .split_whitespace()
            .map(|id| lookup(task, id))
            .collect::<Result<Vec<_>>>()?;
        found.sort_unstable();
        found.dedup();
        Ok(found)
    };
    let mut after = Vec::with_capacity(reader.tasks.len());
    let mut until = Vec::with_capacity(reader.tasks.len());
    for task in &reader.tasks {
        let start = task.start.as_deref().and_then(|t| t.strip_prefix("after "));
        after.push(start.map(|list| indexes(task, list)).transpose()?);
        let end = task.end.strip_prefix("until ");
        until.push(end.map(|list| indexes(task, list)).transpose()?);
    }
    // The end as written, or the earliest `until` start, then moved as Mermaid's
    // checkTaskDates moves it: unless the end is written as a YYYY-MM-DD date, each excluded
    // day from the day after the start to the end, inclusive, pushes the end a day later.
    // The bar stops at the end before the last run of excluded days pushed it.
    let finish = |task: &Task, start: i64, until: Option<i64>| -> Result<(i64, i64)> {
        let end = match (until, parse_length(&task.end)) {
            (Some(end), _) => end,
            (None, None) if task.end.is_empty() => return Ok((start, start)),
            (None, Some(Length::Fixed(length))) => start + length,
            (None, Some(Length::Months(months))) => add_months(start, months),
            // With no dateFormat line Mermaid reads no end date, so the task ends at its start.
            (None, None) if reader.date_format.0 == 0 => {
                date(task, &task.end)?;
                return Ok((start, start));
            }
            (None, None) if written_iso(&task.end) => {
                let end = date(task, &task.end)? + if reader.inclusive_end { DAY } else { 0 };
                return Ok((end, end));
            }
            (None, None) => date(task, &task.end)? + if reader.inclusive_end { DAY } else { 0 },
        };
        let (mut at, mut end, mut drawn, mut skipped) = (start + DAY, end, end, false);
        while at <= end && end - start <= MAX_SPAN {
            if !skipped {
                drawn = end;
            }
            skipped = excluded(at);
            if skipped {
                end += DAY;
            }
            at += DAY;
        }
        Ok((end, drawn))
    };
    let links = Links {
        previous: (0..reader.tasks.len().saturating_sub(1))
            .map(before)
            .collect(),
        after,
        until,
    };
    let mut walk = Walk {
        times: vec![None; reader.tasks.len()],
        visiting: vec![false; reader.tasks.len()],
    };
    for index in 0..reader.tasks.len() {
        visit(index, &reader.tasks, &links, &mut walk, &date, &finish)?;
    }
    Ok(walk.times.into_iter().flatten().collect())
}

/// Whether an end is written as a YYYY-MM-DD date, which Mermaid never moves for excluded days.
fn written_iso(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, &byte)| match index {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
        && parse_date("YYYY-MM-DD", text).is_some()
}

/// Each task's `after` and `until` tasks, by index.
struct Links {
    /// For each task but the first, the one it follows when it has no start.
    previous: Vec<usize>,
    after: Vec<Option<Vec<usize>>>,
    until: Vec<Option<Vec<usize>>>,
}

/// Each task's start, end and drawn end, resolved so far, and the tasks being resolved now.
struct Walk {
    times: Vec<Option<(i64, i64, i64)>>,
    visiting: Vec<bool>,
}

/// A task's end and drawn end, from its start and the earliest start of its `until` tasks.
type Finish<'a> = dyn Fn(&Task, i64, Option<i64>) -> Result<(i64, i64)> + 'a;

/// Resolve task `index`, first resolving each task it refers to, so each task is resolved once.
fn visit(
    index: usize,
    tasks: &[Task],
    links: &Links,
    walk: &mut Walk,
    date: &dyn Fn(&Task, &str) -> Result<i64>,
    finish: &Finish<'_>,
) -> Result<(i64, i64, i64)> {
    if let Some(times) = walk.times[index] {
        return Ok(times);
    }
    let task = &tasks[index];
    if walk.visiting[index] {
        return Err(format!(
            "Line {}: the task's start or end refers to tasks in a loop",
            task.line
        ));
    }
    walk.visiting[index] = true;
    let mut times_of = |other: usize| visit(other, tasks, links, walk, date, finish);
    let start = match (&task.start, &links.after[index]) {
        (None, _) if index == 0 => {
            return Err(format!(
                "Line {}: the first task needs a start date",
                task.line
            ));
        }
        (None, _) => times_of(links.previous[index - 1])?.1,
        (Some(_), Some(list)) => {
            let mut latest = None;
            for &other in list {
                let end = times_of(other)?.1;
                latest = Some(latest.map_or(end, |at: i64| at.max(end)));
            }
            latest.ok_or_else(|| format!("Line {}: after needs a task id", task.line))?
        }
        (Some(text), None) => date(task, text)?,
    };
    let until = match &links.until[index] {
        Some(list) => {
            let mut earliest = None;
            for &other in list {
                let begin = times_of(other)?.0;
                earliest = Some(earliest.map_or(begin, |at: i64| at.min(begin)));
            }
            Some(earliest.ok_or_else(|| format!("Line {}: until needs a task id", task.line))?)
        }
        None => None,
    };
    let (end, drawn) = finish(task, start, until)?;
    if end < start {
        return Err(format!(
            "Line {}: the task ends before it starts",
            task.line
        ));
    }
    if end - start > MAX_SPAN {
        return Err(format!(
            "Line {}: a task lasts at most 100 years",
            task.line
        ));
    }
    walk.times[index] = Some((start, end, drawn));
    Ok((start, end, drawn))
}
