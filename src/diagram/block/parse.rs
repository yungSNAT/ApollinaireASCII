// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Node, shape, block-arrow and link token parsers for Mermaid block diagrams.

use super::super::grid::{Cursor, EndMark, Stroke, decode_text, decode_text_span};
use super::super::{check_dropped_tags, unmarked_lines};
use crate::{MAX_WIDTH, Result};

pub(super) struct ParsedNode {
    pub(super) id: String,
    pub(super) label: Option<String>,
    pub(super) explicit_label: bool,
    pub(super) span: usize,
    pub(super) dirs: Vec<&'static str>,
}

/// Shape openings Mermaid's block lexer reads; it tries `))` before `)))`, so `)))` opens nothing.
const OPENERS: &[&str] = &[
    "(((", "((", "(-", "-)", "([", "[[", "[(", "[|", "[\\", "[/", "{{", "))", ")", "(", "{", ">",
    "[",
];

/// Shape endings in the order Mermaid's block lexer tries them; as there, any ending closes any
/// opening, and a pair Mermaid has no shape for is drawn as a plain box.
const CLOSERS: &[&str] = &[
    "(((", ")))", "))", "}}", "}", "(-", "-)", "((", "]]", "(", "])", "\\]", "/]", ")]", ")", "]>",
    "]",
];

fn is_id_byte(b: u8) -> bool {
    !matches!(
        b,
        b'(' | b'['
            | b'\n'
            | b'-'
            | b')'
            | b'{'
            | b'}'
            | b' '
            | b'\t'
            | b'<'
            | b'>'
            | b':'
            | b'='
            | b'"'
    )
}

pub(super) fn parse_node(cur: &mut Cursor<'_>, allow_span: bool) -> Result<ParsedNode> {
    let number = cur.number;
    let start = cur.at;
    while let Some(&b) = cur.rest().as_bytes().first() {
        if cur.rest().starts_with("~~~") || !is_id_byte(b) {
            break;
        }
        cur.at += 1;
    }
    let id = cur.src[start..cur.at].to_owned();
    if id.is_empty() {
        return Err(format!("Line {number}: unexpected syntax `{}`", cur.rest()));
    }

    // A block's shape may stand apart from its name.
    let after = cur.rest().trim_start();
    if after.starts_with(['(', '[', '{']) || after.starts_with("<[") {
        cur.skip_ws();
    }

    let mut label = None;
    let mut explicit_label = false;
    let mut dirs = Vec::new();

    if cur.rest().starts_with("<[") {
        cur.at += 2;
        let text = read_quoted_label(cur)?;
        if !cur.rest().starts_with("]>") {
            return Err(format!("Line {number}: expected ]> closing block arrow"));
        }
        cur.at += 2;
        cur.skip_ws();
        if !cur.rest().starts_with('(') {
            return Err(format!(
                "Line {number}: expected direction list (...) on block arrow"
            ));
        }
        cur.at += 1;
        dirs = parse_dirs(cur)?;
        label = Some(text);
        explicit_label = true;
    } else if let Some(opener) = OPENERS.iter().find(|&&d| cur.rest().starts_with(d)) {
        cur.at += opener.len();
        let text = read_quoted_label(cur)?;
        let closer = CLOSERS
            .iter()
            .find(|&&d| cur.rest().starts_with(d))
            .ok_or_else(|| format!("Line {number}: unclosed block shape on `{id}`"))?;
        cur.at += closer.len();
        label = Some(text);
        explicit_label = true;
    }

    let mut span = 1;
    if allow_span && let Some(after) = cur.rest().strip_prefix(':') {
        let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
        let n = digits
            .parse::<usize>()
            .ok()
            .filter(|&n| (1..=MAX_WIDTH).contains(&n))
            .ok_or_else(|| {
                format!("Line {number}: block span must be an integer between 1 and {MAX_WIDTH}")
            })?;
        cur.at += 1 + digits.len();
        if !cur.rest().is_empty() && !cur.rest().starts_with([' ', '\t']) {
            return Err(format!(
                "Line {number}: unexpected `{}` after block span",
                cur.rest()
            ));
        }
        span = n;
    }

    Ok(ParsedNode {
        id,
        label,
        explicit_label,
        span,
        dirs,
    })
}

fn read_quoted_label(cur: &mut Cursor<'_>) -> Result<String> {
    let number = cur.number;
    if !cur.rest().starts_with('"') {
        return Err(format!("Line {number}: block labels must be double-quoted"));
    }
    cur.at += 1;
    let start = cur.at;
    let end = cur
        .rest()
        .find('"')
        .ok_or_else(|| format!("Line {number}: unterminated quoted block label"))?;
    let raw = &cur.src[start..start + end];
    cur.at = start + end + 1;
    match raw.strip_prefix('`').and_then(|raw| raw.strip_suffix('`')) {
        Some(text) => {
            check_dropped_tags(number, text, text, true, false)?;
            let lines = unmarked_lines(number, text)?;
            decode_text_span(number, &lines, &lines)
        }
        None => decode_text(number, raw),
    }
}

fn parse_dirs(cur: &mut Cursor<'_>) -> Result<Vec<&'static str>> {
    let number = cur.number;
    let mut dirs = Vec::new();
    loop {
        cur.skip_ws();
        if cur.rest().starts_with(')') {
            cur.at += 1;
            break;
        }
        if !dirs.is_empty() {
            if !cur.rest().starts_with(',') {
                return Err(format!(
                    "Line {number}: expected `,` or `)` in block arrow directions"
                ));
            }
            cur.at += 1;
            cur.skip_ws();
        }
        let found = ["right", "left", "down", "up", "x", "y"]
            .into_iter()
            .find(|&dir| {
                cur.rest().strip_prefix(dir).is_some_and(|after| {
                    after.is_empty() || after.starts_with([' ', '\t', ',', ')'])
                })
            })
            .ok_or_else(|| format!("Line {number}: unknown block arrow direction"))?;
        cur.at += found.len();
        dirs.push(found);
    }
    if dirs.is_empty() {
        return Err(format!(
            "Line {number}: block arrow needs at least one direction"
        ));
    }
    Ok(dirs)
}

pub(super) struct ParsedLink {
    pub(super) tail: Option<EndMark>,
    pub(super) head: Option<EndMark>,
    pub(super) stroke: Stroke,
    pub(super) label: String,
    pub(super) invisible: bool,
}

struct ScannedLink {
    len: usize,
    tail: Option<EndMark>,
    head: Option<EndMark>,
    stroke: Stroke,
    label_open: bool,
    valid_closed: bool,
}

pub(super) fn try_parse_link(cur: &mut Cursor<'_>) -> Result<Option<ParsedLink>> {
    let number = cur.number;
    let rest = cur.rest();
    if let Some(tildes) = take_run(rest, b'~')
        && tildes >= 3
    {
        cur.at += tildes;
        return Ok(Some(ParsedLink {
            tail: None,
            head: None,
            stroke: Stroke::Solid,
            label: String::new(),
            invisible: true,
        }));
    }

    let Some(tok) = scan_link_token(rest) else {
        return Ok(None);
    };
    if tok.label_open {
        let saved = cur.at;
        cur.at += tok.len;
        cur.skip_ws();
        if cur.rest().starts_with('"') {
            let label = read_quoted_label(cur)?;
            cur.skip_ws();
            let Some(end_tok) = scan_link_token(cur.rest()).filter(|t| t.valid_closed) else {
                return Err(format!("Line {number}: expected closing link after label"));
            };
            cur.at += end_tok.len;
            // As in Mermaid's block grammar, the closing link sets both ends and the stroke.
            return Ok(Some(ParsedLink {
                tail: end_tok.tail,
                head: end_tok.head,
                stroke: end_tok.stroke,
                label,
                invisible: false,
            }));
        }
        cur.at = saved;
    }

    if !tok.valid_closed {
        return Ok(None);
    }
    cur.at += tok.len;
    Ok(Some(ParsedLink {
        tail: tok.tail,
        head: tok.head,
        stroke: tok.stroke,
        label: String::new(),
        invisible: false,
    }))
}

fn take_run(s: &str, ch: u8) -> Option<usize> {
    let n = s.bytes().take_while(|&b| b == ch).count();
    (n > 0).then_some(n)
}

fn parse_mark(b: u8, open: bool) -> Option<EndMark> {
    match (b, open) {
        (b'<', true) | (b'>', false) => Some(EndMark::Arrow),
        (b'o', _) => Some(EndMark::Circle),
        (b'x', _) => Some(EndMark::Cross),
        _ => None,
    }
}

fn has_mark_boundary(bytes: &[u8], pos: usize, b: u8) -> bool {
    !matches!(b, b'o' | b'x')
        || !bytes
            .get(pos + 1)
            .is_some_and(|n| n.is_ascii_alphanumeric() || *n == b'_')
}

fn scan_link_token(s: &str) -> Option<ScannedLink> {
    let bytes = s.as_bytes();
    let (tail, pos) = match bytes.first().copied().and_then(|b| parse_mark(b, true)) {
        Some(mark) => (Some(mark), 1),
        None => (None, 0),
    };
    let after = &s[pos..];
    let (body_len, stroke, can_label_open, ends_dash) = if after.starts_with("==") {
        let run = after.bytes().take_while(|&b| b == b'=').count();
        (run, Stroke::Thick, run == 2, false)
    } else if after.starts_with("-.") || after.starts_with(".-") || after.starts_with("..") {
        let mut run = 0;
        while matches!(after.as_bytes().get(run), Some(b'-' | b'.')) {
            run += 1;
        }
        let open = after.get(..2) == Some("-.")
            && after
                .as_bytes()
                .get(2)
                .is_none_or(|b| matches!(b, b' ' | b'\t' | b'"'));
        let has_dash = after.as_bytes()[..run].contains(&b'-');
        let ends_dash = after.as_bytes()[run - 1] == b'-';
        if !open && (!has_dash || !ends_dash) {
            return None;
        }
        (run, Stroke::Dotted, open, ends_dash)
    } else if after.starts_with("--") {
        let run = after.bytes().take_while(|&b| b == b'-').count();
        (run, Stroke::Solid, run == 2, true)
    } else {
        return None;
    };

    let end_pos = pos + body_len;
    let end_byte = bytes.get(end_pos).copied();
    if let Some(b) = end_byte
        && has_mark_boundary(bytes, end_pos, b)
        && let Some(head) = parse_mark(b, false)
    {
        return Some(ScannedLink {
            len: end_pos + 1,
            tail,
            head: Some(head),
            stroke,
            label_open: false,
            valid_closed: true,
        });
    }
    let valid_closed = body_len >= 3 || tail.is_some() || (stroke == Stroke::Dotted && ends_dash);
    let label_open = can_label_open && end_byte.is_some_and(|b| matches!(b, b' ' | b'\t' | b'"'));
    (label_open || valid_closed).then_some(ScannedLink {
        len: end_pos,
        tail,
        head: None,
        stroke,
        label_open,
        valid_closed,
    })
}
