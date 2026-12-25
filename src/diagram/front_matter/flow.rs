// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Strictly validated YAML 1.2 flow collections (`{...}` / `[...]`) and double-quoted escape
//! checking for unused Mermaid front-matter settings.

use super::scan::text_typed;

pub(super) const MAX_FLOW_BYTES: usize = 4096;
pub(super) const MAX_FLOW_LINES: usize = 64;
const MAX_FLOW_DEPTH: usize = 16;

/// Number of bytes consumed from `after_slash` by one valid YAML 1.2 double-quoted escape.
pub(super) fn strip_double_escape(after_slash: &[u8]) -> Option<usize> {
    let (&esc, tail) = after_slash.split_first()?;
    let hex = match esc {
        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' | b'0' | b'a' | b'v' | b'e'
        | b' ' | b'_' | b'N' | b'L' | b'P' => 0,
        b'x' => 2,
        b'u' => 4,
        b'U' => 8,
        _ => return None,
    };
    let (digits, _) = tail.split_at_checked(hex)?;
    digits.iter().all(u8::is_ascii_hexdigit).then_some(1 + hex)
}

pub(super) fn validate_single_flow(rest: &str) -> bool {
    if !rest.starts_with(['{', '[']) || rest.len() > MAX_FLOW_BYTES {
        return false;
    }
    let mut stack = Vec::new();
    scan_flow_brackets(rest, &mut stack) && stack.is_empty() && validate_flow(rest)
}

fn step_quoted(b: u8, tail: &[u8], quote: &mut Option<u8>) -> Option<usize> {
    match (*quote, b) {
        (Some(b'"'), b'\\') => strip_double_escape(tail),
        (Some(b'"'), b'"') => {
            *quote = None;
            Some(0)
        }
        (Some(b'\''), b'\'') => {
            if tail.starts_with(b"'") {
                Some(1)
            } else {
                *quote = None;
                Some(0)
            }
        }
        _ => Some(0),
    }
}

/// Advance flow-collection bracket stack (`{}` / `[]`) across one line, skipping quoted strings
/// and trailing `#` comments. Returns `false` on unmatched closers, invalid escapes, unclosed
/// quotes or stray tokens after the collection closes.
pub(super) fn scan_flow_brackets(line: &str, stack: &mut Vec<u8>) -> bool {
    let mut rest = line.as_bytes();
    let mut quote: Option<u8> = None;
    let mut started = !stack.is_empty();
    let mut prev_space = true;
    while let Some((&b, tail)) = rest.split_first() {
        if quote.is_some() {
            let Some(skip) = step_quoted(b, tail, &mut quote) else {
                return false;
            };
            rest = tail.get(skip..).unwrap_or(&[]);
            prev_space = false;
            continue;
        }
        if started && stack.is_empty() {
            if b == b' ' {
                prev_space = true;
                rest = tail;
                continue;
            }
            return b == b'#' && prev_space;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'#' if prev_space => break,
            b'{' => {
                started = true;
                stack.push(b'}');
            }
            b'[' => {
                started = true;
                stack.push(b']');
            }
            b'}' | b']' if stack.pop() != Some(b) => return false,
            _ => {}
        }
        prev_space = b == b' ';
        rest = tail;
    }
    quote.is_none()
}

struct FlowParser<'a> {
    rest: &'a [u8],
    prev_ws: bool,
}

pub(super) fn validate_flow(src: &str) -> bool {
    let mut parser = FlowParser {
        rest: src.as_bytes(),
        prev_ws: true,
    };
    parser.skip_ws_and_comments();
    if parser.parse_value(0).is_none() {
        return false;
    }
    parser.skip_ws_and_comments();
    parser.rest.is_empty()
}

impl<'a> FlowParser<'a> {
    fn skip_ws_and_comments(&mut self) {
        while let Some((&b, tail)) = self.rest.split_first() {
            if b == b' ' || b == b'\n' {
                self.prev_ws = true;
                self.rest = tail;
            } else if b == b'#' && self.prev_ws {
                self.rest = tail.splitn(2, |&c| c == b'\n').nth(1).unwrap_or(&[]);
                self.prev_ws = true;
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> Option<()> {
        if depth > MAX_FLOW_DEPTH {
            return None;
        }
        match *self.rest.first()? {
            b'{' => self.parse_map(depth + 1),
            b'[' => self.parse_seq(depth + 1),
            b'"' => self.parse_double_quoted().map(|_| ()),
            b'\'' => self.parse_single_quoted().map(|_| ()),
            _ => self.parse_plain_scalar(),
        }
    }

    fn parse_map(&mut self, depth: usize) -> Option<()> {
        self.rest = self.rest.get(1..)?;
        self.prev_ws = false;
        self.skip_ws_and_comments();
        if let Some(tail) = self.rest.strip_prefix(b"}") {
            self.rest = tail;
            self.prev_ws = false;
            return Some(());
        }
        let mut seen: Vec<&'a str> = Vec::new();
        loop {
            let (key, quoted) = self.parse_map_key()?;
            if key == "mainBranchName" || seen.contains(&key) {
                return None;
            }
            seen.push(key);
            self.skip_ws_and_comments();
            self.rest = self.rest.strip_prefix(b":")?;
            self.prev_ws = false;
            if !quoted && !matches!(self.rest.first(), Some(b' ' | b'\n')) {
                return None;
            }
            self.skip_ws_and_comments();
            self.parse_value(depth)?;
            self.skip_ws_and_comments();
            match self.rest.split_first() {
                Some((&b',', tail)) => {
                    self.rest = tail;
                    self.prev_ws = false;
                    self.skip_ws_and_comments();
                    if self.rest.starts_with(b"}") {
                        return None;
                    }
                }
                Some((&b'}', tail)) => {
                    self.rest = tail;
                    self.prev_ws = false;
                    return Some(());
                }
                _ => return None,
            }
        }
    }

    fn parse_seq(&mut self, depth: usize) -> Option<()> {
        self.rest = self.rest.get(1..)?;
        self.prev_ws = false;
        self.skip_ws_and_comments();
        if let Some(tail) = self.rest.strip_prefix(b"]") {
            self.rest = tail;
            self.prev_ws = false;
            return Some(());
        }
        loop {
            self.parse_value(depth)?;
            self.skip_ws_and_comments();
            match self.rest.split_first() {
                Some((&b',', tail)) => {
                    self.rest = tail;
                    self.prev_ws = false;
                    self.skip_ws_and_comments();
                    if self.rest.starts_with(b"]") {
                        return None;
                    }
                }
                Some((&b']', tail)) => {
                    self.rest = tail;
                    self.prev_ws = false;
                    return Some(());
                }
                _ => return None,
            }
        }
    }

    fn parse_map_key(&mut self) -> Option<(&'a str, bool)> {
        match *self.rest.first()? {
            b'"' => {
                let key = self.parse_double_quoted()?;
                (!key.contains('\\')).then_some((key, true))
            }
            b'\'' => {
                let key = self.parse_single_quoted()?;
                (!key.contains("''")).then_some((key, true))
            }
            _ => {
                let start = self.rest;
                while let Some((&b, tail)) = self.rest.split_first() {
                    if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                        self.rest = tail;
                    } else {
                        break;
                    }
                }
                self.prev_ws = false;
                let len = start.len().checked_sub(self.rest.len())?;
                let key = std::str::from_utf8(&start[..len]).ok()?;
                (key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && text_typed(key))
                    .then_some((key, false))
            }
        }
    }

    fn parse_double_quoted(&mut self) -> Option<&'a str> {
        let start = self.rest.get(1..)?;
        let mut cur = start;
        while let Some((&b, tail)) = cur.split_first() {
            if b == b'\n' {
                return None;
            }
            if b == b'\\' {
                let skip = strip_double_escape(tail)?;
                cur = tail.get(skip..)?;
                continue;
            }
            if b == b'"' {
                let len = start.len().checked_sub(cur.len())?;
                self.rest = tail;
                self.prev_ws = false;
                return std::str::from_utf8(&start[..len]).ok();
            }
            cur = tail;
        }
        None
    }

    fn parse_single_quoted(&mut self) -> Option<&'a str> {
        let start = self.rest.get(1..)?;
        let mut cur = start;
        while let Some((&b, tail)) = cur.split_first() {
            if b == b'\n' {
                return None;
            }
            if b == b'\'' {
                if let Some(after) = tail.strip_prefix(b"'") {
                    cur = after;
                    continue;
                }
                let len = start.len().checked_sub(cur.len())?;
                self.rest = tail;
                self.prev_ws = false;
                return std::str::from_utf8(&start[..len]).ok();
            }
            cur = tail;
        }
        None
    }

    fn parse_plain_scalar(&mut self) -> Option<()> {
        let start = self.rest;
        while let Some((&b, tail)) = self.rest.split_first() {
            if matches!(b, b' ' | b'\n' | b',' | b'[' | b']' | b'{' | b'}') {
                break;
            }
            self.rest = tail;
        }
        self.prev_ws = false;
        let len = start.len().checked_sub(self.rest.len())?;
        let tok = std::str::from_utf8(&start[..len]).ok()?;
        let first = *tok.as_bytes().first()?;
        let dash_ok = first == b'-' && tok.as_bytes().get(1).is_some_and(u8::is_ascii_digit);
        if (!dash_ok && b"-?:,[]{}#&*!|>'\"%@`".contains(&first)) || tok.ends_with(':') {
            return None;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_validator_covers_escapes_quotes_comments_and_rejections() {
        assert_eq!(strip_double_escape(b"x41z"), Some(3));
        assert_eq!(strip_double_escape(b"u0042z"), Some(5));
        assert_eq!(strip_double_escape(b"nz"), Some(1));
        let exact_depth = format!(
            "{}1{}",
            "[".repeat(MAX_FLOW_DEPTH),
            "]".repeat(MAX_FLOW_DEPTH)
        );
        let exact_bytes = format!("[{}]", "a".repeat(MAX_FLOW_BYTES - 2));
        for ok in [
            "{}",
            "[]",
            "{ a-b: \"\\x41z\", _c: \"\\u0042z\", d_1: \"\\U00000043z\", 'e': 'it''s' }",
            "[\n  # comment with { and \"\n  -5,\n  a1,\n  foo#bar,\n  \"ok\\n\",\n  'ok'\n]  # tail",
            "{ \"k\":1, 'm':2, nested: [ { x: true } ] }",
            &exact_depth,
            &exact_bytes,
        ] {
            let mut stack = Vec::new();
            for line in ok.lines() {
                assert!(scan_flow_brackets(line, &mut stack), "{ok}");
            }
            assert!(stack.is_empty(), "{ok}");
            assert!(validate_flow(ok), "{ok}");
        }
        assert!(validate_single_flow(&exact_bytes));
        assert!(!validate_single_flow(&format!(
            "[{}]",
            "a".repeat(MAX_FLOW_BYTES - 1)
        )));
        assert!(!validate_single_flow("{ a: 1"));
        assert!(!validate_single_flow("{ a: : }"));
        let mut s = Vec::new();
        assert!(scan_flow_brackets("# lead comment", &mut s));
        assert!(!scan_flow_brackets("{ a: 1 }#nospace", &mut s));
        for bad_scan in [
            "{ a: \"\\q\" }",
            "{ a: \"unclosed }",
            "{ a: 'unclosed }",
            "{ a: 1 } junk",
            "{ a: [1} ]",
        ] {
            let mut stack = Vec::new();
            assert!(!scan_flow_brackets(bad_scan, &mut stack), "{bad_scan}");
        }
        let deep = format!(
            "{}1{}",
            "[".repeat(MAX_FLOW_DEPTH + 1),
            "]".repeat(MAX_FLOW_DEPTH + 1)
        );
        let deep_map = format!(
            "{}1{}",
            "{ a: ".repeat(MAX_FLOW_DEPTH + 1),
            " }".repeat(MAX_FLOW_DEPTH + 1)
        );
        for bad in [
            "",
            "{ a: 1, }",
            "[1, ]",
            "{ a 1 }",
            "{ a:1 }",
            "{ a: 1 b: 2 }",
            "{ 1: 2 }",
            "{ true: 1 }",
            "{ -a: 1 }",
            "{ \"a\\nb\": 1 }",
            "{ 'a''b': 1 }",
            "{ a: \"x\ny\" }",
            "{ a: 'x\ny' }",
            "{ a: \"\\q\" }",
            "{ a: \"\\x4g\" }",
            "{ a: \"unclosed",
            "{ a: 'unclosed",
            "{ a: 1 } extra",
            "[-]",
            "[-a]",
            "[a:]",
            &deep,
            &deep_map,
        ] {
            assert!(!validate_flow(bad), "{bad}");
        }
        assert!(!validate_single_flow("plain"));
    }
}
