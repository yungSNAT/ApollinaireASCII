// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid text in characters outside ASCII, written in ASCII for the drawing.
//!
//! The ASCII for a curly quote or an arrow is a mark Mermaid reads as syntax, and the ASCII for
//! an accented name may be another thing's name. So whilst a diagram is parsed each such
//! character is held as control characters, which no parser reads as syntax or as part of a name,
//! and [`drawn`] writes its ASCII in the text to draw.

use super::{front_lines, latin, numbered_lines};
use crate::{Result, lettering::typed};
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::HashMap,
};

/// Starts a held character. Its code follows in base 16, as [`DIGITS`] digits from [`ZERO`] up.
pub(super) const HELD: char = '\u{1e}';
/// Stands where [`super::without_marks`] took a mark out. It is no character of the text.
pub(super) const SEAM: char = '\u{7f}';
/// Stands where [`super::split_breaks`] took an HTML tag out. It is drawn as nothing, though names
/// with and without a tag are not the same.
pub(super) const TAG: char = '\u{1f}';
const DIGITS: u32 = 5;
const ZERO: u32 = 0x0e;

/// The accented letters from U+00C0 and from U+1E00, without their accents. A `?` is written in
/// [`MARKS`] or not at all.
const LATIN: &str = "AAAAAA?CEEEEIIII?NOOOOO?OUUUUY??aaaaaa?ceeeeiiii?nooooo?ouuuuy?y\
    AaAaAaCcCcCcCcDdDdEeEeEeEeEeGgGgGgGgHhHhIiIiIiIiIi??JjKk?LlLlLlLlLlNnNnNn???OoOoOo??RrRr\
    RrSsSsSsSsTtTtTtUuUuUuUuUuUuWwYyYZzZzZzs????????????????????????????????Oo?????????????U\
    u????????????????????????????AaIiOoUuUuUuUuUu?AaAa????GgKkOoOo??j???Gg??NnAa????AaAaEeEe\
    IiIiOoOoRrRrUuUuSsTt??Hh??????AaEeOoOoOoOoYy";
const LATIN_ADDITIONAL: &str = "AaBbBbBbCcDdDdDdDdDdEeEeEeEeEeFfGgHhHhHhHhHhIiIiKkKkKkLlLlLlLl\
    MmMmMmNnNnNnNnOoOoOoOoPpPpRrRrRrRrSsSsSsSsSsTtTtTtTtUuUuUuUuUuVvVvWwWwWwWwWwXxXxYyZzZzZz\
    htwyas????AaAaAaAaAaAaAaAaAaAaAaAaEeEeEeEeEeEeEeEeIiIiOoOoOoOoOoOoOoOoOoOoOoOoUuUuUuUuUuUu\
    UuYyYyYyYy??????";

/// The full-width forms from U+FF01.
const WIDE: &str = "!\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`\
    abcdefghijklmnopqrstuvwxyz{|}~";

/// Other characters and the ASCII for them. Nothing is written for the first: a soft hyphen,
/// joiners, direction marks and what turns a character into an emoji.
const MARKS: &[(&str, &str)] = &[
    (
        "\u{ad}\u{200b}\u{200c}\u{200d}\u{200e}\u{200f}\u{2060}\u{20e3}\u{fe0e}\u{fe0f}¿¡",
        "",
    ),
    ("„″「」『』", "\""),
    ("、", ","),
    ("。", "."),
    ("・", " "),
    ("«", "<<"),
    ("»", ">>"),
    ("‚‹›′", "'"),
    ("─━➖", "-"),
    ("•·∙⋅●▪▫★⭐", "*"),
    ("→➜➔➡⟶↪", "->"),
    ("←⬅↩", "<-"),
    ("↔⇄⇆", "<->"),
    ("⇒", "=>"),
    ("⇔", "<=>"),
    ("↑⬆▲△⤴", "^"),
    ("↓⬇▼▽⤵", "v"),
    ("▶►▸", ">"),
    ("◀◄", "<"),
    ("×✕✖", "x"),
    ("÷", "/"),
    ("±", "+/-"),
    ("➕", "+"),
    ("≥", ">="),
    ("≤", "<="),
    ("≠", "!="),
    ("≈", "~"),
    ("≡", "=="),
    ("✅✓✔☑", "[ok]"),
    ("❌✗✘⛔🚫", "[no]"),
    ("☐", "[ ]"),
    ("☒❎", "[x]"),
    ("ℹ", "[i]"),
    ("⚠", "[!]"),
    ("❗", "!"),
    ("❓？", "?"),
    ("‼", "!!"),
    ("⁉", "!?"),
    ("©", "(c)"),
    ("®", "(R)"),
    ("™", "(TM)"),
    ("°", " deg"),
    ("§", "sec."),
    ("€", "EUR"),
    ("£", "GBP"),
    ("₹", "INR"),
    ("¹", "1"),
    ("²", "2"),
    ("³", "3"),
    ("µ", "u"),
    ("Æ", "AE"),
    ("æ", "ae"),
    ("Œ", "OE"),
    ("œ", "oe"),
    ("ß", "ss"),
    ("Þ", "Th"),
    ("þ", "th"),
    ("Ð", "D"),
    ("ð", "d"),
    ("ª", "a"),
    ("º", "o"),
];

thread_local! {
    /// In a diagram whose things are named by their text, the held text behind each text drawn.
    static NAMES: RefCell<Option<HashMap<String, String>>> = const { RefCell::new(None) };
    /// Whether the diagram being read is in Greek, so its shortest words are no symbols.
    static GREEK: Cell<bool> = const { Cell::new(false) };
    /// Byte length of the original input passed to [`held`] before non-ASCII expansion.
    static SOURCE_BYTES: Cell<Option<usize>> = const { Cell::new(None) };
}

struct SourceLen(Option<usize>);

impl Drop for SourceLen {
    fn drop(&mut self) {
        SOURCE_BYTES.set(self.0);
    }
}

/// Byte length of `source` before [`encode`] expanded non-ASCII characters into held codes.
pub(super) fn source_len(source: &str) -> usize {
    SOURCE_BYTES.get().unwrap_or(source.len())
}

/// The diagram being read names things by their text, so no 2 of its texts may be drawn alike,
/// unless only HTML tags tell them apart.
pub(super) fn named_by_text() {
    NAMES.set(Some(HashMap::new()));
}

/// The ASCII for a character outside it, or `None` for one with no ASCII form.
fn written(c: char) -> Option<&'static str> {
    let letter = |table: &'static str, first: u32| {
        let at = (c as u32).checked_sub(first)? as usize;
        table.get(at..=at).filter(|letter| *letter != "?")
    };
    // The letters of a flag are not seen either.
    if accent(c) || ('\u{e0020}'..='\u{e007f}').contains(&c) {
        return Some("");
    }
    letter(LATIN, 0xc0)
        .or_else(|| letter(LATIN_ADDITIONAL, 0x1e00))
        .or_else(|| letter(WIDE, 0xff01))
        .or_else(|| typed(c))
        .or_else(|| MARKS.iter().find(|mark| mark.0.contains(c)).map(|m| m.1))
}

/// Whether a character is an accent written after its letter.
fn accent(c: char) -> bool {
    ('\u{300}'..='\u{333}').contains(&c)
}

/// The letters outside Latin that are spelt as another when an accent is written after them.
const ACCENTED: [(char, char, char); 11] = [
    ('г', '\u{301}', 'ѓ'),
    ('к', '\u{301}', 'ќ'),
    ('α', '\u{301}', 'ά'),
    ('ε', '\u{301}', 'έ'),
    ('ο', '\u{301}', 'ό'),
    ('и', '\u{306}', 'й'),
    ('у', '\u{306}', 'ў'),
    ('е', '\u{308}', 'ё'),
    ('і', '\u{308}', 'ї'),
    ('ι', '\u{308}', 'ϊ'),
    ('υ', '\u{308}', 'ϋ'),
];

/// `text` with no accent on its own: each is joined to its letter, or left out.
fn letters(text: impl Iterator<Item = char>) -> impl Iterator<Item = char> {
    let mut text = text.peekable();
    let joined = std::iter::from_fn(move || {
        let c = text.next()?;
        let accent = text.peek().copied().filter(|c| accent(*c));
        let small = c.to_lowercase().next();
        let known = |known: &&(char, char, char)| Some(known.0) == small && Some(known.1) == accent;
        Some(match ACCENTED.iter().find(known) {
            Some(known) if Some(c) == small => known.2,
            Some(known) => known.2.to_uppercase().next().unwrap_or(c),
            None => c,
        })
    });
    joined.filter(|c| !accent(*c))
}

/// Whether a character is a picture, such as an emoji.
fn picture(c: char) -> bool {
    matches!(c, '\u{2300}'..='\u{23ff}' | '\u{25fb}'..='\u{25fe}' | '\u{2600}'..='\u{27bf}' | '\u{2b00}'..='\u{2bff}')
        || matches!(c, '\u{1f000}'..='\u{1faff}')
}

/// Add a character to text a parser reads, unless it can be neither drawn nor left out.
pub(super) fn hold(text: &mut String, c: char) -> bool {
    if matches!(c, '\t' | ' '..='~') {
        text.push(c);
    } else if !c.is_ascii() && c.is_whitespace() {
        text.push(' ');
    } else if written(c).is_some() || latin::is_spelt(c) || picture(c) {
        text.push(HELD);
        let digits = (0..DIGITS).rev().map(|at| c as u32 >> (4 * at) & 0xf);
        text.extend(digits.filter_map(|digit| char::from_u32(ZERO + digit)));
    } else {
        return false;
    }
    true
}

/// Each character of held text as it was given, and where it is held.
pub(super) fn given_indices(held: &str) -> impl Iterator<Item = (usize, char)> {
    let mut held = held.char_indices();
    std::iter::from_fn(move || {
        let (at, first) = held.find(|(_, c)| *c != SEAM)?;
        if first != HELD {
            return Some((at, first));
        }
        let digits = held.by_ref().take(DIGITS as usize);
        let code = digits.fold(0, |code, (_, digit)| code * 16 + digit as u32 - ZERO);
        Some((at, char::from_u32(code)?))
    })
}

/// Each character of held text as it was given.
pub(super) fn given(held: &str) -> impl Iterator<Item = char> {
    given_indices(held).map(|(_, c)| c)
}

/// Whether `c` is part of a held character.
pub(super) fn is_held(c: char) -> bool {
    matches!(c, '\u{0e}'..=HELD)
}

/// Held text as it was given, with `<...>` for a tag.
pub(super) fn restored(held: &str) -> String {
    given(&held.replace(TAG, "<...>")).collect()
}

/// Whether held text ends in a letter or digit, so a `'` after it is an apostrophe.
pub(super) fn ends_in_word(held: &str) -> bool {
    let last = held.len().checked_sub(1 + DIGITS as usize);
    let last = last.and_then(|at| held.get(at..)).unwrap_or_default();
    let last = if last.starts_with(HELD) {
        given(last).next()
    } else {
        held.chars().next_back()
    };
    last.is_some_and(|c| c.is_alphanumeric() || accent(c))
}

/// Where to read syntax in `text`, which is `raw` as drawn: what a held character is drawn as is
/// not syntax.
pub(super) fn syntax<'a>(raw: &'a str, text: &'a str) -> &'a str {
    if raw.contains(HELD) { raw } else { text }
}

/// Draw Mermaid text with the characters outside ASCII held.
pub(super) fn held<T>(source: &str, draw: impl FnOnce(&str) -> Result<T>) -> Result<T> {
    NAMES.set(None);
    let _len = SourceLen(SOURCE_BYTES.replace(Some(source.len())));
    if source.len() > crate::MAX_INPUT_BYTES {
        return draw(source);
    }
    let source = super::treeview::unboxed(source);
    GREEK.set(is_greek(&source)?);
    draw(&encode(&source)?).map_err(|error| restored(&error))
}

/// Whether a line of `source` that is no comment holds a Greek word.
fn is_greek(source: &str) -> Result<bool> {
    if source.is_ascii() {
        return Ok(false);
    }
    let body = body(source)?;
    Ok(numbered_lines(source).any(|(number, line)| {
        let start = line.trim_start();
        let comment = if number < body { "#" } else { "%%" };
        !start.starts_with(comment) && latin::is_greek_text(letters(line.chars()))
    }))
}

/// The number of the first line after front matter.
fn body(source: &str) -> Result<usize> {
    let mut unread = |_, _: &[&str], _: &str| Ok(());
    let body = front_lines(source, &mut unread)?
        .0
        .peek()
        .map(|line| line.0);
    Ok(body.unwrap_or(usize::MAX))
}

/// Mermaid text with each character outside ASCII held. Front matter is left as it is, and a
/// comment may hold any character.
fn encode(source: &str) -> Result<Cow<'_, str>> {
    if source
        .bytes()
        .all(|b| matches!(b, b'\t' | b'\n' | b'\r' | b' '..=b'~'))
    {
        return Ok(source.into());
    }
    let body = body(source)?;
    let mut text = String::with_capacity(source.len());
    for (number, line) in numbered_lines(source) {
        if number > 1 {
            text.push('\n');
        }
        if number < body {
            text.push_str(line);
            continue;
        }
        let start = line.trim_start();
        if start.starts_with("%%") && !start.starts_with("%%{") {
            // A space for each, as joining what is beside it could make a `%%{` directive.
            let ascii = |c| {
                if matches!(c, '\t' | ' '..='~') {
                    c
                } else {
                    ' '
                }
            };
            text.extend(line.chars().map(ascii));
        } else if let Some(c) = line.chars().find(|c| !hold(&mut text, *c)) {
            return Err(format!(
                "Line {number}: {} (U+{:04X}) cannot be written in ASCII",
                c.escape_debug(),
                c as u32
            ));
        }
    }
    Ok(text.into())
}

/// A name written with no quotes, as it is drawn.
pub(super) fn name(number: usize, held: &str) -> Result<String> {
    drawn(held).map_err(|error| format!("Line {number}: {error}"))
}

/// Why 2 names that would be drawn as the same `text` are refused.
pub(super) fn alike(first: &str, second: &str, text: &str) -> String {
    format!("{first} and {second} would both be drawn as {text}")
}

/// Held text from a diagram as it is drawn.
pub(super) fn drawn(held: &str) -> Result<String> {
    let text = plain(held).ok_or("this text has nothing to draw in ASCII")?;
    // The space beside a tag may be drawn or not.
    let words = held.replace([SEAM, TAG], "");
    let held = &words.split_whitespace().collect::<Vec<_>>().join(" ");
    let other = NAMES.with_borrow_mut(|names| {
        let first = names.as_mut()?.entry(text.clone()).or_insert(held.clone());
        (first != held).then(|| first.clone())
    });
    match other {
        Some(other) => Err(alike(&other, held, &text)),
        None => Ok(text),
    }
}

/// Held text as it is drawn, or `None` when that leaves nothing of it.
pub(super) fn plain(held: &str) -> Option<String> {
    let mut text = String::with_capacity(held.len());
    // Whether a picture or tag was the last thing read, after a space or at the start.
    let mut gap = false;
    let greek_text = GREEK.get() || latin::is_greek_text(letters(given(held)));
    let mut before = None;
    let mut chars = letters(given(held)).peekable();
    while let Some(c) = chars.next() {
        if c == ' ' && gap {
            // A picture goes with the space after it, or else the one before it.
        } else if c.is_ascii() && c != TAG {
            text.push(c);
            gap = false;
        } else if latin::is_spelt(c) {
            latin::spell(&mut text, c, before, chars.peek().copied(), greek_text);
            gap = false;
        } else {
            let ascii = written(c).unwrap_or_default();
            text += ascii;
            gap = ascii.is_empty() && (text.is_empty() || text.ends_with(' '));
        }
        before = Some(c);
    }
    if gap {
        text.truncate(text.trim_end().len());
    }
    // Mermaid draws no text for one that holds only tags.
    (!text.is_empty() || given(held).all(|c| matches!(c, TAG | ' '))).then_some(text)
}

/// Text that no parser reads, such as a title in front matter, as it is drawn.
pub(super) fn ascii(text: &str) -> Option<String> {
    plain(&hold_all(text)?)
}

/// Text with each character outside ASCII held, or `None` when 1 cannot be.
pub(super) fn hold_all(text: &str) -> Option<String> {
    let mut held = String::with_capacity(text.len());
    text.chars().all(|c| hold(&mut held, c)).then_some(held)
}
