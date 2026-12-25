// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! YAML front matter reader matching Mermaid 12.3.0's `matchFrontMatter` and js-yaml's
//! `JSON_SCHEMA` for the subset of YAML it admits.

use crate::Result;

const MAX_MAPPING_DEPTH: usize = 16;
const MAX_FLOW_DEPTH: usize = 16;
const MAX_FLOW_BYTES: usize = 4096;
const MAX_FLOW_LINES: usize = 64;

const NOT_READ: &str = "front matter is read only as block key: value lines";
const OWN_LINE: &str = "mainBranchName is read only on its own line under config: and gitGraph:";
const PLAIN_BRANCH: &str = "mainBranchName is read only as a plain or quoted name on its line";
const BAD_TITLE: &str = "title in front matter must be a single-line printable ASCII string";
const REPEAT_KEY: &str = "a key repeated in front matter is not YAML";

/// The indent of a line that opens front matter (`---` after spaces or tabs, then only
/// whitespace), or `None`.
pub(super) fn front_matter_indent(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches([' ', '\t']);
    (rest.trim_end() == "---").then(|| &line[..line.len() - rest.len()])
}

/// Read front matter opened on line `opened`, as Mermaid 12.3.0's `matchFrontMatter` does
/// (`diagram-api/regexes.ts`). A closing line has the opening's indent, `---` and only
/// whitespace, and a line after it. The opening runs on over the blank lines after it whilst a
/// closing line stays at least 2 lines further on; the body is the lines after that, up to the
/// first closing line past its first line.
///
/// The body is YAML, which Mermaid dedents by the opening's indent and reads with js-yaml's
/// `JSON_SCHEMA`. This reader accepts only the grammar below, which js-yaml reads the same way,
/// and refuses the front matter at the first line outside it, naming the line:
/// - Every line holds only printable characters: no tab or other control character, and none of
///   U+0085, U+2028, U+2029, U+FEFF, U+FFFE and U+FFFF; and no `="` and `"` after a `<` before
///   a letter, digit or `_` and before the next `>`, over lines, since Mermaid's `cleanupText`
///   rewrites the quotes in such a tag first.
/// - A line is blank, a comment (`#` after any spaces), `---` unindented as the body's first
///   line (a document start), or `key:` or `key: value` after spaces, each with at most a comment
///   (` #` onwards) after it.
/// - A key is ASCII letters, digits, `_` and `-`, starting with a letter or `_`, and not a
///   null or boolean word, then `:` and a space or the line end.
/// - A value is one line: a plain scalar (including negative numbers such as `-5`, starting with
///   none of `? : , [ ] { } # & * ! | > ' " % @` and backtick, holding no `: ` and not ending in
///   `:`); or a scalar in single quotes (with `''` escapes) or double quotes (with valid YAML 1.2
///   escapes), closed on the line.
/// - Or a value on an unused setting (outside `config:` itself and `config.gitGraph`) is a
///   strictly validated single-line or multi-line flow collection (`{...}` or `[...]`) or a block
///   sequence (`- ...`) of scalars, single-line flows or flat mappings with unique keys; neither
///   may contain `mainBranchName`, tags, anchors, aliases, merge keys or invalid escapes.
/// - Or a value is a block scalar (`|` or `>`) or a plain scalar over several lines after `key:`
///   with no value, read past as text under the same character rules.
/// - Mappings nest by indent, up to 16 deep; keys of one mapping share one indent and are not
///   repeated.
/// - A top-level `title` must be a single-line, non-blank printable ASCII text value (plain text
///   that YAML types as a string, or quoted without escapes) and is drawn above the diagram.
/// - `config` > `gitGraph` > `mainBranchName` names the Git graph's main branch; it must be a
///   quoted value without escapes or a plain text-typed value in printable ASCII with no `#`.
///   The key anywhere else is refused.
pub(super) fn front_matter<'a, I: Iterator<Item = (usize, &'a str)> + Clone>(
    opened: usize,
    indent: &str,
    lines: &mut std::iter::Peekable<I>,
    setting: &mut impl FnMut(usize, &[&'a str], &'a str) -> Result<()>,
) -> Result<()> {
    let closes = |text: &str| {
        text.strip_prefix(indent)
            .is_some_and(|rest| rest.trim_end() == "---")
    };
    let last = find_closing_line(opened, lines, &closes)?;
    while let Some(&(number, text)) = lines.peek() {
        if !text.trim().is_empty() || number + 2 > last {
            break;
        }
        lines.next();
    }
    let mut state = FrontState::default();
    let mut first = true;
    let body = lines.take_while(|&(_, text)| std::mem::take(&mut first) || !closes(text));
    for (index, (number, text)) in body.enumerate() {
        let line = text.strip_prefix(indent).unwrap_or(text);
        if !line.chars().all(yaml_printable) || rewritten(number, line, &mut state.tag) {
            return Err(format!("Line {number}: {NOT_READ}"));
        }
        state.step_line(index, number, line, setting)?;
    }
    state.finish()
}

fn find_closing_line<'a, I: Iterator<Item = (usize, &'a str)> + Clone>(
    opened: usize,
    lines: &std::iter::Peekable<I>,
    closes: &impl Fn(&str) -> bool,
) -> Result<usize> {
    let mut scan = lines.clone();
    let mut last = None;
    while let Some((number, text)) = scan.next() {
        if closes(text) && scan.peek().is_some() {
            last = Some(number);
        }
    }
    last.filter(|&last| last >= opened + 2)
        .ok_or_else(|| format!("The front matter opened on line {opened} is not closed"))
}

enum SeqItem<'a> {
    Empty,
    Scalar,
    Map(usize, Vec<&'a str>),
}

struct SeqState<'a> {
    indent: usize,
    item: SeqItem<'a>,
}

struct FlowBuf {
    start_line: usize,
    key_depth: usize,
    lines: usize,
    buf: String,
    stack: Vec<u8>,
}

#[derive(Default)]
struct FrontState<'a> {
    keys: Vec<&'a str>,
    levels: Vec<(usize, Vec<&'a str>)>,
    opens: Option<&'a str>,
    block: Option<(usize, Option<usize>, usize)>,
    plain: Option<usize>,
    seq: Option<SeqState<'a>>,
    flow: Option<FlowBuf>,
    tag: Option<Option<usize>>,
}

impl<'a> FrontState<'a> {
    fn finish(self) -> Result<()> {
        if let Some(flow) = self.flow {
            return Err(format!("Line {}: {NOT_READ}", flow.start_line));
        }
        if let Some(Some(number)) = self.tag {
            return Err(format!("Line {number}: {NOT_READ}"));
        }
        Ok(())
    }

    fn step_line(
        &mut self,
        index: usize,
        number: usize,
        line: &'a str,
        setting: &mut impl FnMut(usize, &[&'a str], &'a str) -> Result<()>,
    ) -> Result<()> {
        let content = line.trim_start_matches(' ');
        let depth = line.len() - content.len();
        let content = content.trim_end_matches(' ');
        if self.step_multiline_flow(number, depth, content)?
            || self.step_block_scalar(number, depth, content)?
            || self.step_plain_scalar(number, depth, content)?
            || self.step_sequence(number, depth, content)?
        {
            return Ok(());
        }
        if content.is_empty()
            || content.starts_with('#')
            || (index == 0 && depth == 0 && content == "---")
        {
            return Ok(());
        }
        if let Some(opened_key) = self.opens
            && is_seq_item(content)
            && self.levels.last().is_some_and(|&(at, _)| depth >= at)
            && !is_protected_scope(&self.keys, opened_key)
        {
            self.opens = None;
            let item = parse_seq_item_start(number, depth, content)?;
            self.seq = Some(SeqState {
                indent: depth,
                item,
            });
            return Ok(());
        }
        if self.apply_indent(number, depth, content)? {
            return Ok(());
        }
        self.parse_mapping_entry(number, depth, content, setting)
    }

    fn step_multiline_flow(&mut self, number: usize, depth: usize, content: &str) -> Result<bool> {
        let Some(flow) = &mut self.flow else {
            return Ok(false);
        };
        if is_doc_marker(depth, content)
            || (flow.key_depth > 0 && !content.is_empty() && depth < flow.key_depth)
            || flow.lines >= MAX_FLOW_LINES
            || flow.buf.len() + content.len() + 1 > MAX_FLOW_BYTES
            || !scan_flow_brackets(content, &mut flow.stack)
        {
            return Err(format!("Line {number}: {NOT_READ}"));
        }
        flow.lines += 1;
        flow.buf.push('\n');
        flow.buf.push_str(content);
        if flow.stack.is_empty() {
            let start_line = flow.start_line;
            let buf = std::mem::take(&mut flow.buf);
            self.flow = None;
            validate_flow(&buf).map_err(|()| format!("Line {start_line}: {NOT_READ}"))?;
        }
        Ok(true)
    }

    fn step_block_scalar(&mut self, number: usize, depth: usize, content: &str) -> Result<bool> {
        let Some((at, indented, blank)) = &mut self.block else {
            return Ok(false);
        };
        match *indented {
            _ if content.is_empty() => *blank = (*blank).max(depth),
            Some(indent) if depth >= indent => {}
            None if depth > *at => {
                if *blank > depth {
                    return Err(format!("Line {number}: {NOT_READ}"));
                }
                *indented = Some(depth);
            }
            _ => {
                self.block = None;
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn step_plain_scalar(&mut self, number: usize, depth: usize, content: &str) -> Result<bool> {
        let Some(at) = self.plain else {
            return Ok(false);
        };
        if content.is_empty() {
            return Ok(true);
        }
        if depth > at {
            if !plain_line(content) {
                return Err(format!("Line {number}: {NOT_READ}"));
            }
            return Ok(true);
        }
        self.plain = None;
        Ok(false)
    }

    fn step_sequence(&mut self, number: usize, depth: usize, content: &'a str) -> Result<bool> {
        let Some(seq) = &mut self.seq else {
            return Ok(false);
        };
        if content.is_empty() || content.starts_with('#') {
            return Ok(true);
        }
        if depth == seq.indent && is_seq_item(content) {
            seq.item = parse_seq_item_start(number, depth, content)?;
            return Ok(true);
        }
        if depth > seq.indent {
            match &mut seq.item {
                SeqItem::Scalar => return Err(format!("Line {number}: {NOT_READ}")),
                SeqItem::Empty => {
                    let key = parse_seq_map_entry(number, content)?;
                    seq.item = SeqItem::Map(depth, vec![key]);
                }
                SeqItem::Map(col, seen) => {
                    if depth != *col {
                        return Err(format!("Line {number}: {NOT_READ}"));
                    }
                    let key = parse_seq_map_entry(number, content)?;
                    if seen.contains(&key) {
                        return Err(format!("Line {number}: {REPEAT_KEY}"));
                    }
                    seen.push(key);
                }
            }
            return Ok(true);
        }
        self.seq = None;
        Ok(false)
    }

    fn apply_indent(&mut self, number: usize, depth: usize, content: &str) -> Result<bool> {
        match self.opens.take() {
            Some(key) if self.levels.last().is_some_and(|&(at, _)| depth > at) => {
                if key_value(content).is_none() {
                    if !plain_line(content) {
                        return Err(format!("Line {number}: {NOT_READ}"));
                    }
                    self.plain = self.levels.last().map(|&(at, _)| at);
                    return Ok(true);
                }
                if self.levels.len() == MAX_MAPPING_DEPTH {
                    return Err(format!("Line {number}: {NOT_READ}"));
                }
                self.keys.push(key);
                self.levels.push((depth, Vec::new()));
            }
            _ => {
                if self.levels.is_empty() {
                    self.levels.push((depth, Vec::new()));
                }
                while self.levels.len() > 1 && self.levels.last().is_some_and(|&(at, _)| at > depth)
                {
                    self.levels.pop();
                    self.keys.pop();
                }
                if self.levels.last().is_some_and(|&(at, _)| at != depth) {
                    return Err(format!("Line {number}: {NOT_READ}"));
                }
            }
        }
        Ok(false)
    }

    fn parse_mapping_entry(
        &mut self,
        number: usize,
        depth: usize,
        content: &'a str,
        setting: &mut impl FnMut(usize, &[&'a str], &'a str) -> Result<()>,
    ) -> Result<()> {
        let Some((key, rest)) = key_value(content) else {
            return Err(format!("Line {number}: {NOT_READ}"));
        };
        if self.levels.last_mut().is_some_and(|(_, read)| {
            let repeated = read.contains(&key);
            read.push(key);
            repeated
        }) {
            return Err(format!("Line {number}: {REPEAT_KEY}"));
        }
        let value = scalar(rest);
        if self.keys.is_empty() && key == "title" {
            let Some(Some(text)) = value else {
                return Err(format!("Line {number}: {BAD_TITLE}"));
            };
            if !plain_text_value(rest, text) || text.trim_matches(' ').is_empty() {
                return Err(format!("Line {number}: {BAD_TITLE}"));
            }
            return setting(number, &["title"], text);
        }
        if key == "mainBranchName" {
            if self.keys != ["config", "gitGraph"] {
                return Err(format!("Line {number}: {OWN_LINE}"));
            }
            if !value
                .flatten()
                .is_some_and(|name| !name.contains('#') && plain_text_value(rest, name))
            {
                return Err(format!("Line {number}: {PLAIN_BRANCH}"));
            }
        }
        match value {
            None => self.start_flow_or_block(number, depth, key, rest),
            Some(None) => {
                self.opens = Some(key);
                Ok(())
            }
            Some(Some(text)) => {
                let mut path = self.keys.clone();
                path.push(key);
                setting(number, &path, text)
            }
        }
    }

    fn start_flow_or_block(
        &mut self,
        number: usize,
        depth: usize,
        key: &str,
        rest: &str,
    ) -> Result<()> {
        if rest.starts_with(['{', '[']) && !is_protected_scope(&self.keys, key) {
            if rest.len() > MAX_FLOW_BYTES {
                return Err(format!("Line {number}: {NOT_READ}"));
            }
            let mut stack = Vec::new();
            if !scan_flow_brackets(rest, &mut stack) {
                return Err(format!("Line {number}: {NOT_READ}"));
            }
            if stack.is_empty() {
                return validate_flow(rest).map_err(|()| format!("Line {number}: {NOT_READ}"));
            }
            self.flow = Some(FlowBuf {
                start_line: number,
                key_depth: depth,
                lines: 1,
                buf: rest.to_string(),
                stack,
            });
            return Ok(());
        }
        let indicator = block_scalar(rest).ok_or_else(|| format!("Line {number}: {NOT_READ}"))?;
        self.block = Some((depth, indicator.map(|n| depth + n), 0));
        Ok(())
    }
}

fn plain_text_value(rest: &str, text: &str) -> bool {
    text.bytes().all(|b| (32..=126).contains(&b))
        && !(rest.starts_with('"') && text.contains('\\'))
        && !(rest.starts_with('\'') && text.contains("''"))
        && (rest.starts_with(['"', '\'']) || text_typed(text))
}

fn is_doc_marker(depth: usize, content: &str) -> bool {
    depth == 0
        && (content == "..."
            || content == "---"
            || content.starts_with("... ")
            || content.starts_with("--- "))
}

fn is_seq_item(content: &str) -> bool {
    content == "-" || content.starts_with("- ")
}

fn is_protected_scope(keys: &[&str], key: &str) -> bool {
    (keys.is_empty() && key == "config")
        || keys.starts_with(&["config", "gitGraph"])
        || (keys == ["config"] && key == "gitGraph")
}

fn parse_seq_map_entry(number: usize, content: &str) -> Result<&str> {
    let Some((key, val)) = key_value(content) else {
        return Err(format!("Line {number}: {NOT_READ}"));
    };
    if key == "mainBranchName" {
        return Err(format!("Line {number}: {OWN_LINE}"));
    }
    if matches!(scalar(val), Some(Some(_))) || validate_single_flow(val) {
        return Ok(key);
    }
    Err(format!("Line {number}: {NOT_READ}"))
}

fn parse_seq_item_start<'a>(number: usize, depth: usize, content: &'a str) -> Result<SeqItem<'a>> {
    let rest = content[1..].trim_start_matches(' ');
    if rest.is_empty() || rest.starts_with('#') {
        return Ok(SeqItem::Empty);
    }
    if key_value(rest).is_some() {
        let key = parse_seq_map_entry(number, rest)?;
        let col = depth + (content.len() - rest.len());
        return Ok(SeqItem::Map(col, vec![key]));
    }
    if matches!(scalar(rest), Some(Some(_))) || validate_single_flow(rest) {
        return Ok(SeqItem::Scalar);
    }
    Err(format!("Line {number}: {NOT_READ}"))
}

fn validate_single_flow(rest: &str) -> bool {
    if !rest.starts_with(['{', '[']) || rest.len() > MAX_FLOW_BYTES {
        return false;
    }
    let mut stack = Vec::new();
    scan_flow_brackets(rest, &mut stack) && stack.is_empty() && validate_flow(rest).is_ok()
}

/// Validate a YAML 1.2 double-quoted escape starting at `bytes[at] == b'\\'`, returning the
/// byte count consumed (`2`, `4`, `6` or `10`) or `None` when the escape is invalid.
fn valid_double_escape(bytes: &[u8], at: usize) -> Option<usize> {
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

/// Advance flow-collection bracket stack (`{}` / `[]`) across one line, skipping quoted strings
/// and trailing `#` comments. Returns `false` on unmatched closers, invalid escapes, unclosed
/// quotes or stray tokens after the collection closes.
fn scan_flow_brackets(line: &str, stack: &mut Vec<u8>) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    let mut started = !stack.is_empty();
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(b'"') if b == b'\\' => {
                let Some(step) = valid_double_escape(bytes, i) else {
                    return false;
                };
                i += step;
                continue;
            }
            Some(b'"') if b == b'"' => quote = None,
            Some(b'\'') if b == b'\'' => {
                if bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                quote = None;
            }
            Some(_) => {}
            None => {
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
            }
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

fn validate_flow(src: &str) -> std::result::Result<(), ()> {
    let mut parser = FlowParser {
        src,
        bytes: src.as_bytes(),
        pos: 0,
    };
    parser.skip_ws_and_comments();
    parser.parse_value(0)?;
    parser.skip_ws_and_comments();
    (parser.pos == parser.bytes.len()).then_some(()).ok_or(())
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

    fn parse_value(&mut self, depth: usize) -> std::result::Result<(), ()> {
        if depth > MAX_FLOW_DEPTH {
            return Err(());
        }
        match self.peek().ok_or(())? {
            b'{' => self.parse_map(depth + 1),
            b'[' => self.parse_seq(depth + 1),
            b'"' => self.parse_double_quoted().map(|_| ()),
            b'\'' => self.parse_single_quoted().map(|_| ()),
            _ => self.parse_plain_scalar(),
        }
    }

    fn parse_map(&mut self, depth: usize) -> std::result::Result<(), ()> {
        self.pos += 1;
        self.skip_ws_and_comments();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(());
        }
        let mut seen: Vec<&'a str> = Vec::new();
        loop {
            let (key, quoted) = self.parse_map_key()?;
            if key == "mainBranchName" || seen.contains(&key) {
                return Err(());
            }
            seen.push(key);
            self.skip_ws_and_comments();
            if self.peek() != Some(b':') {
                return Err(());
            }
            self.pos += 1;
            if !quoted && !matches!(self.peek(), Some(b' ' | b'\n' | b'{' | b'[')) {
                return Err(());
            }
            self.skip_ws_and_comments();
            self.parse_value(depth)?;
            self.skip_ws_and_comments();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws_and_comments();
                    if self.peek() == Some(b'}') {
                        return Err(());
                    }
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(());
                }
                _ => return Err(()),
            }
        }
    }

    fn parse_seq(&mut self, depth: usize) -> std::result::Result<(), ()> {
        self.pos += 1;
        self.skip_ws_and_comments();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(());
        }
        loop {
            self.parse_value(depth)?;
            self.skip_ws_and_comments();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws_and_comments();
                    if self.peek() == Some(b']') {
                        return Err(());
                    }
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(());
                }
                _ => return Err(()),
            }
        }
    }

    fn parse_map_key(&mut self) -> std::result::Result<(&'a str, bool), ()> {
        match self.peek().ok_or(())? {
            b'"' => {
                let key = self.parse_double_quoted()?;
                if key.contains('\\') {
                    return Err(());
                }
                Ok((key, true))
            }
            b'\'' => {
                let key = self.parse_single_quoted()?;
                if key.contains("''") {
                    return Err(());
                }
                Ok((key, true))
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
                if key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && text_typed(key)
                {
                    Ok((key, false))
                } else {
                    Err(())
                }
            }
        }
    }

    fn parse_double_quoted(&mut self) -> std::result::Result<&'a str, ()> {
        self.pos += 1;
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b == b'\n' {
                return Err(());
            }
            if b == b'\\' {
                let step = valid_double_escape(self.bytes, self.pos).ok_or(())?;
                self.pos += step;
                continue;
            }
            if b == b'"' {
                let text = &self.src[start..self.pos];
                self.pos += 1;
                return Ok(text);
            }
            self.pos += 1;
        }
        Err(())
    }

    fn parse_single_quoted(&mut self) -> std::result::Result<&'a str, ()> {
        self.pos += 1;
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b == b'\n' {
                return Err(());
            }
            if b == b'\'' {
                if self.bytes.get(self.pos + 1) == Some(&b'\'') {
                    self.pos += 2;
                    continue;
                }
                let text = &self.src[start..self.pos];
                self.pos += 1;
                return Ok(text);
            }
            self.pos += 1;
        }
        Err(())
    }

    fn parse_plain_scalar(&mut self) -> std::result::Result<(), ()> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\n' | b',' | b'[' | b']' | b'{' | b'}') {
                break;
            }
            self.pos += 1;
        }
        let tok = &self.src[start..self.pos];
        let first = tok.as_bytes().first().copied().ok_or(())?;
        let dash_ok = first == b'-' && tok.as_bytes().get(1).is_some_and(u8::is_ascii_digit);
        if (!dash_ok && b"-?:,[]{}#&*!|>'\"%@`".contains(&first)) || tok.ends_with(':') {
            return Err(());
        }
        Ok(())
    }
}

/// Whether Mermaid's cleanupText, which turns each `="text"` between a `<word` and the next
/// `>` into `='text'`, may change line `number`, whether or not a `>` comes. `tag` carries over
/// lines: `Some` inside a tag, holding the line of a `="` whose `"` has not come.
fn rewritten(number: usize, line: &str, tag: &mut Option<Option<usize>>) -> bool {
    let bytes = line.as_bytes();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let next = bytes.get(at + 1).copied().unwrap_or_default();
        match (*tag, byte) {
            (None, b'<') if next.is_ascii_alphanumeric() || next == b'_' => *tag = Some(None),
            (Some(_), b'>') => *tag = None,
            (Some(None), b'=') if next == b'"' => {
                *tag = Some(Some(number));
                at += 1;
            }
            (Some(Some(_)), b'"') => return true,
            _ => {}
        }
        at += 1;
    }
    false
}

/// Whether js-yaml reads a character in front matter as printable text.
fn yaml_printable(c: char) -> bool {
    !c.is_control()
        && !matches!(
            c,
            '\u{85}' | '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}'
        )
}

/// A front matter line's key and the text after its `:` (and the spaces after that), or `None`
/// when the line does not start with a key.
fn key_value(content: &str) -> Option<(&str, &str)> {
    let end = content
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .unwrap_or(content.len());
    let (key, rest) = content.split_at(end);
    let rest = rest.strip_prefix(':')?;
    // A null or boolean word is not a text key, so 2 of them can be one key.
    (key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && text_typed(key)
        && (rest.is_empty() || rest.starts_with(' ')))
    .then_some((key, rest.trim_start_matches(' ')))
}

/// A value: `Some(None)` when there is none (at most a comment), `Some(Some(text))` for a plain
/// scalar or a quoted one without its quotes, or `None` when it is outside the grammar.
fn scalar(rest: &str) -> Option<Option<&str>> {
    let comment = |after: &str| after.is_empty() || after.starts_with(" #");
    match rest.chars().next() {
        None | Some('#') => Some(None),
        Some('"') => {
            let bytes = rest.as_bytes();
            let mut i = 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += valid_double_escape(bytes, i)?;
                    continue;
                }
                if bytes[i] == b'"' {
                    return comment(rest[i + 1..].trim_end_matches(' '))
                        .then_some(Some(&rest[1..i]));
                }
                i += 1;
            }
            None
        }
        Some('\'') => {
            let bytes = rest.as_bytes();
            let mut i = 1;
            while i < bytes.len() {
                if bytes[i] == b'\'' {
                    if bytes.get(i + 1) == Some(&b'\'') {
                        i += 2;
                        continue;
                    }
                    return comment(rest[i + 1..].trim_end_matches(' '))
                        .then_some(Some(&rest[1..i]));
                }
                i += 1;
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

/// Whether a line of a plain scalar over several lines is text js-yaml reads into it: a plain
/// one-line value (so not a comment) with no ` #`, which would end the scalar.
fn plain_line(content: &str) -> bool {
    !content.starts_with(['\'', '"'])
        && !content.contains(" #")
        && matches!(scalar(content), Some(Some(_)))
}

/// A block scalar's header (`|` or `>`, at most one chomping indicator `-` or `+` and one
/// indentation indicator 1 to 9 in either order, and at most a comment): `Some` with the
/// indentation indicator, or `None` when the value is not one.
fn block_scalar(rest: &str) -> Option<Option<usize>> {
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
fn text_typed(plain: &str) -> bool {
    !plain.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c))
        && ![
            "~", "null", "Null", "NULL", "true", "True", "TRUE", "false", "False", "FALSE",
        ]
        .contains(&plain)
}
