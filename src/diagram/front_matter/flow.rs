// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Strictly validated YAML 1.2 flow collections (`{...}` / `[...]`) and double-quoted escape
//! checking for unused Mermaid front-matter settings.

use super::scan::text_typed;

pub(super) const MAX_FLOW_BYTES: usize = 4096;
pub(super) const MAX_FLOW_LINES: usize = 64;
const MAX_FLOW_DEPTH: usize = 16;

/// Validate a YAML 1.2 double-quoted escape starting at `bytes[at] == b'\\'`, returning the
/// byte count consumed (`2`, `4`, `6` or `10`) or `None` when the escape is invalid.
pub(super) fn valid_double_escape(bytes: &[u8], at: usize) -> Option<usize> {
    let esc = *bytes.get(at + 1)?;
    match esc {
        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' | b'0' | b'a' | b'v' | b'e'
        | b' ' | b'_' | b'N' | b'L' | b'P' => Some(2),
        b'x' => hex_run(bytes, at + 2, 2).then_some(4),
        b'u' => hex_run(bytes, at + 2, 4).then_some(6),
        b'U' => hex_run(bytes, at + 2, 8).then_some(10),
        _ => None,
    }
}

fn hex_run(bytes: &[u8], start: usize, len: usize) -> bool {
    bytes
        .get(start..start + len)
        .is_some_and(|slice| slice.iter().all(u8::is_ascii_hexdigit))
}

pub(super) fn validate_single_flow(rest: &str) -> bool {
    if !rest.starts_with(['{', '[']) || rest.len() > MAX_FLOW_BYTES {
        return false;
    }
    let mut stack = Vec::new();
    scan_flow_brackets(rest, &mut stack) && stack.is_empty() && validate_flow(rest)
}

fn step_quoted(bytes: &[u8], i: &mut usize, quote: &mut Option<u8>) -> bool {
    let b = bytes[*i];
    match *quote {
        Some(b'"') if b == b'\\' => {
            let Some(step) = valid_double_escape(bytes, *i) else {
                return false;
            };
            *i += step;
            true
        }
        Some(b'"') if b == b'"' => {
            *quote = None;
            *i += 1;
            true
        }
        Some(b'\'') if b == b'\'' => {
            if bytes.get(*i + 1) == Some(&b'\'') {
                *i += 2;
                return true;
            }
            *quote = None;
            *i += 1;
            true
        }
        _ => {
            *i += 1;
            true
        }
    }
}

/// Advance flow-collection bracket stack (`{}` / `[]`) across one line, skipping quoted strings
/// and trailing `#` comments. Returns `false` on unmatched closers, invalid escapes, unclosed
/// quotes or stray tokens after the collection closes.
pub(super) fn scan_flow_brackets(line: &str, stack: &mut Vec<u8>) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    let mut started = !stack.is_empty();
    while i < bytes.len() {
        if quote.is_some() {
            if !step_quoted(bytes, &mut i, &mut quote) {
                return false;
            }
            continue;
        }
        let b = bytes[i];
        if started && stack.is_empty() {
            if b == b' ' {
                i += 1;
                continue;
            }
            return b == b'#' && (i == 0 || bytes[i - 1] == b' ');
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'#' if i == 0 || bytes[i - 1] == b' ' => break,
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
        i += 1;
    }
    quote.is_none()
}

struct FlowParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

pub(super) fn validate_flow(src: &str) -> bool {
    let mut parser = FlowParser {
        src,
        bytes: src.as_bytes(),
        pos: 0,
    };
    parser.skip_ws_and_comments();
    if parser.parse_value(0).is_none() {
        return false;
    }
    parser.skip_ws_and_comments();
    parser.pos == parser.bytes.len()
}

impl<'a> FlowParser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws_and_comments(&mut self) {
        while let Some(b) = self.peek() {
            if b == b' ' || b == b'\n' {
                self.pos += 1;
            } else if b == b'#'
                && (self.pos == 0 || matches!(self.bytes[self.pos - 1], b' ' | b'\n'))
            {
                while let Some(c) = self.peek() {
                    self.pos += 1;
                    if c == b'\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> Option<()> {
        if depth > MAX_FLOW_DEPTH {
            return None;
        }
        match self.peek()? {
            b'{' => self.parse_map(depth + 1),
            b'[' => self.parse_seq(depth + 1),
            b'"' => self.parse_double_quoted().map(|_| ()),
            b'\'' => self.parse_single_quoted().map(|_| ()),
            _ => self.parse_plain_scalar(),
        }
    }

    fn parse_map(&mut self, depth: usize) -> Option<()> {
        self.pos += 1;
        self.skip_ws_and_comments();
        if self.peek() == Some(b'}') {
            self.pos += 1;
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
            if self.peek() != Some(b':') {
                return None;
            }
            self.pos += 1;
            if !quoted && !matches!(self.peek(), Some(b' ' | b'\n')) {
                return None;
            }
            self.skip_ws_and_comments();
            self.parse_value(depth)?;
            self.skip_ws_and_comments();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws_and_comments();
                    if self.peek() == Some(b'}') {
                        return None;
                    }
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Some(());
                }
                _ => return None,
            }
        }
    }

    fn parse_seq(&mut self, depth: usize) -> Option<()> {
        self.pos += 1;
        self.skip_ws_and_comments();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(());
        }
        loop {
            self.parse_value(depth)?;
            self.skip_ws_and_comments();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws_and_comments();
                    if self.peek() == Some(b']') {
                        return None;
                    }
                }
                Some(b']') => {
                    self.pos += 1;
                    return Some(());
                }
                _ => return None,
            }
        }
    }

    fn parse_map_key(&mut self) -> Option<(&'a str, bool)> {
        match self.peek()? {
            b'"' => {
                let key = self.parse_double_quoted()?;
                (!key.contains('\\')).then_some((key, true))
            }
            b'\'' => {
                let key = self.parse_single_quoted()?;
                (!key.contains("''")).then_some((key, true))
            }
            _ => {
                let start = self.pos;
                while let Some(b) = self.peek() {
                    if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                let key = &self.src[start..self.pos];
                (key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && text_typed(key))
                    .then_some((key, false))
            }
        }
    }

    fn parse_double_quoted(&mut self) -> Option<&'a str> {
        self.pos += 1;
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b == b'\n' {
                return None;
            }
            if b == b'\\' {
                self.pos += valid_double_escape(self.bytes, self.pos)?;
                continue;
            }
            if b == b'"' {
                let text = &self.src[start..self.pos];
                self.pos += 1;
                return Some(text);
            }
            self.pos += 1;
        }
        None
    }

    fn parse_single_quoted(&mut self) -> Option<&'a str> {
        self.pos += 1;
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b == b'\n' {
                return None;
            }
            if b == b'\'' {
                if self.bytes.get(self.pos + 1) == Some(&b'\'') {
                    self.pos += 2;
                    continue;
                }
                let text = &self.src[start..self.pos];
                self.pos += 1;
                return Some(text);
            }
            self.pos += 1;
        }
        None
    }

    fn parse_plain_scalar(&mut self) -> Option<()> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\n' | b',' | b'[' | b']' | b'{' | b'}') {
                break;
            }
            self.pos += 1;
        }
        let tok = &self.src[start..self.pos];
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
        for ok in [
            "{}",
            "[]",
            "{ a: 1, \"b\": \"x\\n\\x41\\u0042\\U00000043\", 'c': 'it''s' }",
            "[\n  # comment\n  -5,\n  \"ok\",\n  'ok'\n] # tail",
            "{ \"k\":1, 'm':2, nested: [ { x: true } ] }",
        ] {
            let mut stack = Vec::new();
            for line in ok.lines() {
                assert!(scan_flow_brackets(line, &mut stack), "{ok}");
            }
            assert!(stack.is_empty(), "{ok}");
            assert!(validate_flow(ok), "{ok}");
        }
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
        let deep = format!("{}{}", "[".repeat(18), "]".repeat(18));
        for bad in [
            "",
            "{ a: 1, }",
            "[1, ]",
            "{ a 1 }",
            "{ a:1 }",
            "{ a: 1 b: 2 }",
            "{ 1: 2 }",
            "{ \"a\\nb\": 1 }",
            "{ 'a''b': 1 }",
            "{ a: \"x\ny\" }",
            "{ a: 'x\ny' }",
            "{ a: \"\\q\" }",
            "{ a: \"unclosed",
            "{ a: 'unclosed",
            "{ a: 1 } extra",
            &deep,
        ] {
            assert!(!validate_flow(bad), "{bad}");
        }
        assert!(!validate_single_flow("plain"));
        assert!(!validate_single_flow(&format!("[{}]", "1,".repeat(2500))));
    }
}
