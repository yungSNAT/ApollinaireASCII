// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! YAML front matter reader matching Mermaid 12.3.0's `matchFrontMatter` and js-yaml's
//! `JSON_SCHEMA` for the subset of YAML it admits.

mod flow;
mod scan;

use super::characters::ascii;
use crate::Result;
use flow::{
    MAX_FLOW_BYTES, MAX_FLOW_LINES, scan_flow_brackets, validate_flow, validate_single_flow,
};
use scan::{
    block_scalar, key_value, plain_line, plain_more, rewritten, scalar, text_typed, yaml_printable,
};
use std::borrow::Cow;
use std::collections::HashSet;

const MAX_MAPPING_DEPTH: usize = 16;

pub(super) const NOT_READ: &str = "front matter is read only as block key: value lines";
const OWN_LINE: &str = "mainBranchName is read only on its own line under config: and gitGraph:";
const PLAIN_BRANCH: &str = "mainBranchName is read only as a plain or quoted name on its line";
const BAD_TITLE: &str = "title in front matter must be 1 line of text with an ASCII form";
const REPEAT_KEY: &str = "a key repeated in front matter is not YAML";

/// The key and text of a YAML entry with both on 1 line, or `None` when it holds anything but plain
/// or quoted text, or a `\` escape. Quotes inside the outer ones are text, as in a tag.
pub(super) fn entry(line: &str) -> Option<(&str, Cow<'_, str>)> {
    let (key, rest) = key_value(line)?;
    let text = match scalar(rest) {
        Some(text) => text.unwrap_or_default(),
        None => rest.strip_prefix('"')?.strip_suffix('"')?,
    };
    Some(match rest.chars().next() {
        Some('\'') => (key, text.replace("''", "'").into()),
        Some('"') if text.contains('\\') => return None,
        _ => (key, text.into()),
    })
}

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
/// - A key is a plain scalar on the terms below that YAML types as text, or a scalar in quotes
///   with no escape, then `:` and a space or the line end.
/// - A value is one line: a plain scalar (including negative numbers such as `-5`, starting with
///   none of `? : , [ ] { } # & * ! | > ' " % @` and backtick, holding no `: ` and not ending in
///   `:`); or a scalar in single quotes (with `''` escapes) or double quotes (with valid YAML 1.2
///   escapes), closed on the line.
/// - Or a value on an unused setting (outside `config:` itself and `config.gitGraph`) is a
///   strictly validated single-line or multi-line flow collection (`{...}` or `[...]`, up to
///   4 KiB, 64 lines and 16 levels deep) or a block sequence (`- ...`) of scalars, single-line
///   flows or flat mappings with unique keys; neither may contain `mainBranchName`, tags,
///   anchors, aliases, merge keys or invalid escapes.
/// - Or a value is a block scalar (`|` or `>`) or a plain scalar over several lines after `key:`
///   with no value, read past as text under the same character rules.
/// - Mappings nest by indent, up to 16 deep; keys of one mapping share one indent and are not
///   repeated.
/// - A top-level `title` must be a single-line, non-blank text value ASCII can write (plain text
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
    Map(usize, HashSet<&'a str>),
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
    levels: Vec<(usize, HashSet<&'a str>)>,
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
            || (!content.is_empty() && depth < flow.key_depth)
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
            if !validate_flow(&buf) {
                return Err(format!("Line {start_line}: {NOT_READ}"));
            }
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
            if !plain_more(content) {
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
                    seq.item = SeqItem::Map(depth, HashSet::from([key]));
                }
                SeqItem::Map(col, seen) => {
                    if depth != *col {
                        return Err(format!("Line {number}: {NOT_READ}"));
                    }
                    let key = parse_seq_map_entry(number, content)?;
                    if !seen.insert(key) {
                        return Err(format!("Line {number}: {REPEAT_KEY}"));
                    }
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
                self.levels.push((depth, HashSet::new()));
            }
            _ => {
                if self.levels.is_empty() {
                    self.levels.push((depth, HashSet::new()));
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
        if self
            .levels
            .last_mut()
            .is_some_and(|(_, read)| !read.insert(key))
        {
            return Err(format!("Line {number}: {REPEAT_KEY}"));
        }
        let value = scalar(rest);
        if self.keys.is_empty() && key == "title" {
            let Some(Some(text)) = value else {
                return Err(format!("Line {number}: {BAD_TITLE}"));
            };
            if !plain_text_value(rest, text) || ascii(text).is_none_or(|t| t.trim().is_empty()) {
                return Err(format!("Line {number}: {BAD_TITLE}"));
            }
            return setting(number, &["title"], text);
        }
        if key == "mainBranchName" {
            if self.keys != ["config", "gitGraph"] {
                return Err(format!("Line {number}: {OWN_LINE}"));
            }
            if !value.flatten().is_some_and(|name| {
                name.is_ascii() && !name.contains('#') && plain_text_value(rest, name)
            }) {
                return Err(format!("Line {number}: {PLAIN_BRANCH}"));
            }
        }
        let mut path = self.keys.clone();
        path.push(key);
        match value {
            None => {
                setting(number, &path, rest)?;
                self.start_flow_or_block(number, depth, key, rest)
            }
            Some(None) => {
                setting(number, &path, rest)?;
                self.opens = Some(key);
                Ok(())
            }
            Some(Some(text)) => setting(number, &path, text),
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
                return validate_flow(rest)
                    .then_some(())
                    .ok_or_else(|| format!("Line {number}: {NOT_READ}"));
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
    !(rest.starts_with('"') && text.contains('\\'))
        && !(rest.starts_with('\'') && text.contains("''"))
        && (rest.starts_with(['"', '\'']) || text_typed(text))
}

fn is_doc_marker(depth: usize, content: &str) -> bool {
    depth == 0 && (content == "..." || content.starts_with("... "))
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
        return Ok(SeqItem::Map(col, HashSet::from([key])));
    }
    if matches!(scalar(rest), Some(Some(_))) || validate_single_flow(rest) {
        return Ok(SeqItem::Scalar);
    }
    Err(format!("Line {number}: {NOT_READ}"))
}

#[cfg(test)]
mod tests {
    use crate::diagram::mermaid;

    #[test]
    fn sequence_items_multiline_flows_and_depth_limits_are_checked() {
        let exact_single = format!("[{}]", "a".repeat(super::flow::MAX_FLOW_BYTES - 2));
        let exact_multi = format!(
            "---\nmeta: [\n  {}\n]\n---\npie\n  \"a\" : 1",
            "a".repeat(super::flow::MAX_FLOW_BYTES - 4)
        );
        let max_lines = format!(
            "---\nmeta: [\n{}\n]\n---\npie\n  \"a\" : 1",
            "  1,\n".repeat(super::flow::MAX_FLOW_LINES - 3) + "  1"
        );
        for ok in [
            "---\nitems:\n  # comment\n  -\n    a: 1\n    b: { x: 2 }\n\n  - { y: [1, 2] }\n  - c: \"hi\"\n    d: 'ok'\n---\npie\n  \"a\" : 1",
            "---\nouter:\n  items:\n    - a: 1\n      b: 2\n---\npie\n  \"a\" : 1",
            "---\n\n---\npie\n  \"a\" : 1",
            "---\n\n\n---\npie\n  \"a\" : 1",
            "```mermaid\n---\n\n---\n---\npie\n  \"a\" : 1\n```",
            "---\nnote: |\n  \n  ok\n---\npie\n  \"a\" : 1",
            "---\nmeta: [\n  ...,\n...x\n]\n---\npie\n  \"a\" : 1",
            "---\nouter:\n  meta: [\n  1\n  ]\n---\npie\n  \"a\" : 1",
            &format!("---\nmeta: {exact_single}\n---\npie\n  \"a\" : 1"),
            &exact_multi,
            &max_lines,
        ] {
            assert!(mermaid(ok).is_ok(), "{ok}");
        }

        let mut deep_map = String::from("---\n");
        for i in 0..17 {
            deep_map.push_str(&"  ".repeat(i));
            deep_map.push_str(&format!("k{i}:\n"));
        }
        deep_map.push_str(&"  ".repeat(17));
        deep_map.push_str("v: 1\n---\npie\n  \"a\" : 1");
        assert!(mermaid(&deep_map).is_err());

        let over_single = format!(
            "---\nmeta: [{}]\n---\npie\n  \"a\" : 1",
            "a".repeat(super::flow::MAX_FLOW_BYTES - 1)
        );
        let over_multi = format!(
            "---\nmeta: [\n  {}\n]\n---\npie\n  \"a\" : 1",
            "a".repeat(super::flow::MAX_FLOW_BYTES - 3)
        );
        let many_lines = format!(
            "---\nmeta: [\n{}\n]\n---\npie\n  \"a\" : 1",
            "  1,\n".repeat(super::flow::MAX_FLOW_LINES - 2) + "  1"
        );
        for bad in [
            "unknown-kind\n  A-->B",
            "---\nmeta: {\n  a: 1,\n  a: 2\n}\n---\npie\n  \"a\" : 1",
            "---\nmeta: [\n...\n]\n---\npie\n  \"a\" : 1",
            "---\nmeta: [\n... tail\n]\n---\npie\n  \"a\" : 1",
            "---\nouter:\n  meta: [\n 1\n  ]\n---\npie\n  \"a\" : 1",
            "---\nnote: |\n   \n  bad\n---\npie\n  \"a\" : 1",
            "---\nitems:\n  -\n    bad line\n---\npie\n  \"a\" : 1",
            "---\nitems:\n  - a: 1\n      b: 2\n---\npie\n  \"a\" : 1",
            "---\nitems:\n  - !!str x\n---\npie\n  \"a\" : 1",
            "---\nitems:\n  - a: |\n---\npie\n  \"a\" : 1",
            &over_single,
            &over_multi,
            &many_lines,
        ] {
            assert!(mermaid(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn duplicate_keys_are_rejected_per_mapping_and_sequence_item_at_scale() {
        let ok_scoped = "---\na:\n  x: 1\nb:\n  x: 2\nitems:\n  - k: 1\n    m: 2\n  - k: 3\n    m: 4\n---\npie\n  \"a\" : 1";
        assert!(mermaid(ok_scoped).is_ok());

        let dup_map = "---\na: 1\na: 2\n---\npie\n  \"a\" : 1";
        assert!(mermaid(dup_map).unwrap_err().contains(super::REPEAT_KEY));

        let dup_seq = "---\nitems:\n  - k: 1\n    k: 2\n---\npie\n  \"a\" : 1";
        assert!(mermaid(dup_seq).unwrap_err().contains(super::REPEAT_KEY));

        let mut many_keys = String::from("---\n");
        for i in 0..2_000 {
            many_keys.push_str(&format!("k{i}: {i}\n"));
        }
        many_keys.push_str("---\npie\n  \"a\" : 1");
        assert!(mermaid(&many_keys).is_ok());
    }
}
