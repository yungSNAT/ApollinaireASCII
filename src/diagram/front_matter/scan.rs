// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Line-level token and scalar scanners for YAML front matter.

use super::flow::strip_double_escape;

/// Whether Mermaid's cleanupText, which turns each `="text"` between a `<word` and the next
/// `>` into `='text'`, may change line `number`, whether or not a `>` comes. `tag` carries over
/// lines: `Some` inside a tag, holding the line of a `="` whose `"` has not come.
pub(super) fn rewritten(number: usize, line: &str, tag: &mut Option<Option<usize>>) -> bool {
    let mut rest = line.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let next = tail.first().copied().unwrap_or_default();
        match (*tag, byte) {
            (None, b'<') if next.is_ascii_alphanumeric() || next == b'_' => *tag = Some(None),
            (Some(_), b'>') => *tag = None,
            (Some(None), b'=') if next == b'"' => {
                *tag = Some(Some(number));
                rest = tail.get(1..).unwrap_or(&[]);
                continue;
            }
            (Some(Some(_)), b'"') => return true,
            _ => {}
        }
        rest = tail;
    }
    false
}

/// Whether js-yaml reads a character in front matter as printable text.
pub(super) fn yaml_printable(c: char) -> bool {
    !c.is_control()
        && !matches!(
            c,
            '\u{85}' | '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}'
        )
}

/// A front matter line's key and the text after its `:` (and the spaces after that), or `None`
/// when the line does not start with a key.
pub(super) fn key_value(content: &str) -> Option<(&str, &str)> {
    let (key, rest) = match content.chars().next()? {
        quote @ ('"' | '\'') => {
            let (key, rest) = content[1..].split_once(quote)?;
            let rest = rest.trim_start_matches(' ').strip_prefix(':')?;
            (!key.contains('\\')).then_some((key, rest))?
        }
        _ => {
            let end = content
                .find(": ")
                .or_else(|| Some(content.strip_suffix(':')?.len()))?;
            let rest = content[end..].strip_prefix(':')?;
            let key = content[..end].trim_end_matches(' ');
            // YAML types `.5`, `.inf` and `.nan` as numbers, and so may repeat a key.
            let dotted = key.strip_prefix('.').is_some_and(|name| {
                name.starts_with(|c: char| c.is_ascii_alphabetic())
                    && !["inf", "nan"]
                        .iter()
                        .any(|word| name.eq_ignore_ascii_case(word))
            });
            // A null or boolean word is not a text key, so 2 of them can be one key.
            (scalar(key) == Some(Some(key)) && (dotted || text_typed(key)))
                .then_some((key, rest))?
        }
    };
    (rest.is_empty() || rest.starts_with(' ')).then_some((key, rest.trim_start_matches(' ')))
}

/// A value: `Some(None)` when there is none (at most a comment), `Some(Some(text))` for a plain
/// scalar or a quoted one without its quotes, or `None` when it is outside the grammar.
pub(super) fn scalar(rest: &str) -> Option<Option<&str>> {
    let comment = |after: &str| after.is_empty() || after.starts_with(" #");
    match rest.chars().next() {
        None | Some('#') => Some(None),
        Some('"') => {
            let start = rest.as_bytes().get(1..)?;
            let mut cur = start;
            while let Some((&b, tail)) = cur.split_first() {
                if b == b'\\' {
                    let skip = strip_double_escape(tail)?;
                    cur = tail.get(skip..)?;
                    continue;
                }
                if b == b'"' {
                    let len = start.len().checked_sub(cur.len())?;
                    let after = std::str::from_utf8(tail).ok()?.trim_end_matches(' ');
                    return comment(after)
                        .then_some(Some(std::str::from_utf8(&start[..len]).ok()?));
                }
                cur = tail;
            }
            None
        }
        Some('\'') => {
            let start = rest.as_bytes().get(1..)?;
            let mut cur = start;
            while let Some((&b, tail)) = cur.split_first() {
                if b == b'\'' {
                    if let Some(after) = tail.strip_prefix(b"'") {
                        cur = after;
                        continue;
                    }
                    let len = start.len().checked_sub(cur.len())?;
                    let after = std::str::from_utf8(tail).ok()?.trim_end_matches(' ');
                    return comment(after)
                        .then_some(Some(std::str::from_utf8(&start[..len]).ok()?));
                }
                cur = tail;
            }
            None
        }
        Some(first) => {
            let text = rest
                .find(" #")
                .map_or(rest, |at| rest[..at].trim_end_matches(' '));
            let dash_ok = first == '-'
                && rest
                    .as_bytes()
                    .get(1)
                    .is_some_and(|b| !b.is_ascii_whitespace());
            ((dash_ok || !"-?:,[]{}#&*!|>'\"%@`".contains(first))
                && !text.contains(": ")
                && !text.ends_with(':'))
            .then_some(Some(text))
        }
    }
}

/// Whether `content` carries on a plain scalar from the line before.
pub(super) fn plain_more(content: &str) -> bool {
    !content.starts_with(['#', ':'])
        && !content.contains(" #")
        && !content.contains(": ")
        && !content.ends_with(':')
}

/// Whether a line of a plain scalar over several lines is text js-yaml reads into it: a plain
/// one-line value (so not a comment) with no ` #`, which would end the scalar.
pub(super) fn plain_line(content: &str) -> bool {
    !content.starts_with(['\'', '"'])
        && !content.contains(" #")
        && matches!(scalar(content), Some(Some(_)))
}

/// A block scalar's header (`|` or `>`, at most one chomping indicator `-` or `+` and one
/// indentation indicator 1 to 9 in either order, and at most a comment): `Some` with the
/// indentation indicator, or `None` when the value is not one.
pub(super) fn block_scalar(rest: &str) -> Option<Option<usize>> {
    let header = rest.strip_prefix(['|', '>'])?;
    let header = header
        .find(" #")
        .map_or(header, |at| header[..at].trim_end_matches(' '));
    let (mut chomp, mut indent) = (false, None);
    for c in header.chars() {
        match c {
            '-' | '+' if !chomp => chomp = true,
            '1'..='9' if indent.is_none() => indent = Some(c as usize - '0' as usize),
            _ => return None,
        }
    }
    Some(indent)
}

/// Whether js-yaml's `JSON_SCHEMA` reads a plain scalar as text: its null, boolean, integer
/// and float forms are the listed words or start with a digit, `-`, `+` or `.`.
pub(super) fn text_typed(plain: &str) -> bool {
    !plain.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c))
        && ![
            "~", "null", "Null", "NULL", "true", "True", "TRUE", "false", "False", "FALSE",
        ]
        .contains(&plain)
}

#[cfg(test)]
mod tests {
    use crate::diagram::mermaid;

    #[test]
    fn front_matter_and_dispatch_boundaries() {
        for ok in [
            "---\nmeta: { color: foo#bar }\n---\npie\n  \"a\" : 1",
            "---\n_meta: ok\n---\npie\n  \"a\" : 1",
        ] {
            assert!(mermaid(ok).is_ok(), "{ok}");
        }

        let after_seq = mermaid("---\nitems:\n- a\ntitle: Pets\n---\npie\n  \"a\" : 1")
            .unwrap()
            .text();
        assert_eq!(after_seq.lines().next().map(str::trim_end), Some("Pets"));

        let titled = mermaid("---\nempty:\ntitle: Pets\n---\npie\n  \"a\" : 1")
            .unwrap()
            .text();
        assert_eq!(titled.lines().next().map(str::trim_end), Some("Pets"));

        assert!(mermaid("---\n1bad: ok\n---\npie\n  \"a\" : 1").is_err());

        let hyphen_err = mermaid("foo-bar").unwrap_err();
        assert!(
            hyphen_err.starts_with("Line 1: a Mermaid diagram starts with"),
            "{hyphen_err}"
        );
        let sym_err = mermaid("A[start] --> B").unwrap_err();
        assert!(
            !sym_err.starts_with("Line 1: a Mermaid diagram starts with"),
            "{sym_err}"
        );
        let comment_err = mermaid("A%%comment\nA-->B").unwrap_err();
        assert!(
            !comment_err.contains("timeline"),
            "unexpected timeline dispatch: {comment_err}"
        );
    }
}
