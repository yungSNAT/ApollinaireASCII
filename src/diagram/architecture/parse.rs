// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Parser for Mermaid `architecture` (`architecture-beta`) statements, groups, services,
//! junctions and edges.

use super::super::grid::{Cursor, EndMark, MermaidScanner, Side, decode_text, decode_text_span};
use super::super::mermaid_lines;
use super::super::visit_line;
use super::{
    AlignAxis, AlignData, ArchBuilder, ArchDoc, EdgeData, Entry, GroupData, MAX_ALIGN_PAIRS,
    MAX_EDGES, NodeData,
};
use crate::Result;
use std::collections::{HashMap, HashSet};

pub(super) fn parse(source: &str) -> Result<ArchDoc> {
    parse_with_ids(source).map(|(doc, _)| doc)
}

/// The parse, with each group, service and junction by its identifier.
pub(super) fn parse_with_ids(source: &str) -> Result<(ArchDoc, HashMap<String, Entry>)> {
    let mut header_line: Option<usize> = None;
    let mut scanner = MermaidScanner::default();
    let mut builder = ArchBuilder::new();
    let mut lines = Vec::new();

    mermaid_lines(source, |number, raw| {
        let Some(line) = scanner.next_line(number, raw, header_line.is_some())? else {
            return Ok(());
        };
        if header_line.is_none() {
            let rest = line
                .strip_prefix("architecture-beta")
                .or_else(|| line.strip_prefix("architecture"))
                .ok_or_else(|| {
                    format!("Line {number}: expected architecture-beta or architecture")
                })?;
            if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
                return Err(format!(
                    "Line {number}: expected architecture-beta or architecture"
                ));
            }
            header_line = Some(number);
            let rest = rest.trim();
            if !rest.is_empty() {
                let start = rest.as_ptr().addr() - raw.as_ptr().addr();
                lines.push((number, raw.to_owned(), start..start + rest.len()));
            }
            return Ok(());
        }
        let start = line.as_ptr().addr() - raw.as_ptr().addr();
        lines.push((number, raw.to_owned(), start..start + line.len()));
        Ok(())
    })?;
    scanner.finish()?;
    // Mermaid adds the groups, then the services and junctions, then the edges and alignments,
    // whatever their order in the source.
    lines.sort_by_key(|(number, raw, range)| {
        let starts = |word| {
            Cursor {
                src: &raw[range.clone()],
                at: 0,
                number: *number,
            }
            .take_keyword(word)
        };
        if starts("group") {
            0
        } else if starts("service") || starts("junction") {
            1
        } else {
            2
        }
    });
    for (number, raw, range) in &lines {
        visit_line(*number, raw, &mut |n, l| {
            parse_line(n, &l[range.clone()], &mut builder)
        })?;
    }

    let first = header_line.ok_or("An architecture diagram is empty")?;
    if builder.groups.is_empty() && builder.nodes.is_empty() {
        return Err(format!(
            "Line {first}: an architecture diagram needs at least one group, service or junction"
        ));
    }
    let doc = ArchDoc {
        title: builder.title,
        groups: builder.groups,
        nodes: builder.nodes,
        edges: builder.edges,
        aligns: builder.aligns,
    };
    Ok((doc, builder.by_id))
}

fn take_id(cur: &mut Cursor<'_>) -> Result<String> {
    let number = cur.number;
    let start = cur.at;
    while let Some(&b) = cur.rest().as_bytes().first() {
        if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
            cur.at += 1;
        } else {
            break;
        }
    }
    let id = &cur.src[start..cur.at];
    if id.is_empty() || id.starts_with('-') || id.ends_with('-') {
        return Err(format!("Line {number}: expected architecture identifier"));
    }
    if matches!(
        id,
        "align" | "row" | "column" | "group" | "service" | "junction" | "in"
    ) {
        return Err(format!("Line {number}: `{id}` is a reserved keyword"));
    }
    Ok(id.to_owned())
}

fn take_optional_icon_or_string(cur: &mut Cursor<'_>, allow_string: bool) -> Result<()> {
    let number = cur.number;
    if allow_string && cur.rest().starts_with(['"', '\'']) {
        let _ = read_quoted_string(cur)?;
        return Ok(());
    }
    if cur.rest().starts_with('(') {
        cur.at += 1;
        let start = cur.at;
        let end = cur
            .rest()
            .find(')')
            .ok_or_else(|| format!("Line {number}: unclosed icon `(...)`"))?;
        let inner = &cur.src[start..start + end];
        if inner.is_empty()
            || !inner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':'))
        {
            return Err(format!("Line {number}: invalid icon `({inner})`"));
        }
        cur.at = start + end + 1;
    }
    Ok(())
}

fn take_optional_parent(cur: &mut Cursor<'_>) -> Result<Option<String>> {
    cur.skip_ws();
    if cur.take_keyword("in") {
        cur.skip_ws();
        return Ok(Some(take_id(cur)?));
    }
    Ok(None)
}

fn expect_eol(cur: &mut Cursor<'_>) -> Result<()> {
    cur.skip_ws();
    if !cur.eof() {
        return Err(format!("Line {}: unexpected `{}`", cur.number, cur.rest()));
    }
    Ok(())
}

fn read_quoted_string(cur: &mut Cursor<'_>) -> Result<String> {
    let number = cur.number;
    let bytes = cur.src.as_bytes();
    let quote = bytes[cur.at];
    cur.at += 1;
    let start = cur.at;
    let mut out = String::new();
    while cur.at < bytes.len() {
        let b = bytes[cur.at];
        if b == b'\\'
            && let Some(&next) = bytes.get(cur.at + 1)
            && (next == quote || next == b'\\')
        {
            out.push(char::from(next));
            cur.at += 2;
        } else if b == quote {
            let span = &cur.src[start..cur.at];
            cur.at += 1;
            return decode_text_span(number, &out, span);
        } else {
            out.push(char::from(b));
            cur.at += 1;
        }
    }
    Err(format!("Line {number}: unterminated quoted string"))
}

fn read_bracket_title(cur: &mut Cursor<'_>) -> Result<String> {
    let number = cur.number;
    cur.at += 1;
    if cur.rest().starts_with(']') {
        return Err(format!("Line {number}: a `[title]` cannot be empty"));
    }
    let text = if cur.rest().starts_with(['"', '\'']) {
        let s = read_quoted_string(cur)?;
        if !cur.rest().starts_with(']') {
            return Err(format!("Line {number}: expected `]` after quoted title"));
        }
        cur.at += 1;
        s
    } else {
        let start = cur.at;
        let end = cur
            .rest()
            .find(']')
            .ok_or_else(|| format!("Line {number}: unclosed `[title]`"))?;
        let raw = cur.src[start..start + end].trim();
        cur.at = start + end + 1;
        decode_text(number, raw)?
    };
    Ok(text)
}

fn parse_line(number: usize, line: &str, builder: &mut ArchBuilder) -> Result<()> {
    let mut cur = Cursor {
        src: line,
        at: 0,
        number,
    };
    if cur.take_keyword("title") {
        cur.skip_ws();
        let text = decode_text(number, cur.rest().trim())?;
        if !text.is_empty() {
            builder.title = Some(text);
        }
        return Ok(());
    }
    if cur.take_keyword("group") {
        builder.count_item(number)?;
        cur.skip_ws();
        let id = take_id(&mut cur)?;
        builder.ensure_unused(number, &id)?;
        cur.skip_ws();
        take_optional_icon_or_string(&mut cur, false)?;
        cur.skip_ws();
        let title = cur
            .rest()
            .starts_with('[')
            .then(|| read_bracket_title(&mut cur))
            .transpose()?;
        let parent_id = take_optional_parent(&mut cur)?;
        expect_eol(&mut cur)?;
        let parent = builder.resolve_parent(number, &id, parent_id.as_deref())?;
        let idx = builder.groups.len();
        builder.by_id.insert(id, Entry::Group(idx));
        builder.groups.push(GroupData { title, parent });
        return Ok(());
    }
    if cur.take_keyword("service") {
        builder.count_item(number)?;
        cur.skip_ws();
        let id = take_id(&mut cur)?;
        builder.ensure_unused(number, &id)?;
        cur.skip_ws();
        take_optional_icon_or_string(&mut cur, true)?;
        cur.skip_ws();
        let title = if cur.rest().starts_with('[') {
            read_bracket_title(&mut cur)?
        } else {
            id.clone()
        };
        let parent_id = take_optional_parent(&mut cur)?;
        expect_eol(&mut cur)?;
        let parent = builder.resolve_parent(number, &id, parent_id.as_deref())?;
        let idx = builder.nodes.len();
        builder.by_id.insert(id, Entry::Node(idx));
        builder.nodes.push(NodeData {
            title,
            junction: false,
            parent,
        });
        return Ok(());
    }
    if cur.take_keyword("junction") {
        builder.count_item(number)?;
        cur.skip_ws();
        let id = take_id(&mut cur)?;
        builder.ensure_unused(number, &id)?;
        let parent_id = take_optional_parent(&mut cur)?;
        expect_eol(&mut cur)?;
        let parent = builder.resolve_parent(number, &id, parent_id.as_deref())?;
        let idx = builder.nodes.len();
        builder.by_id.insert(id, Entry::Node(idx));
        builder.nodes.push(NodeData {
            title: String::new(),
            junction: true,
            parent,
        });
        return Ok(());
    }
    if cur.take_keyword("align") {
        cur.skip_ws();
        let axis = if cur.take_keyword("row") {
            AlignAxis::Row
        } else if cur.take_keyword("column") {
            AlignAxis::Column
        } else {
            return Err(format!(
                "Line {number}: align direction must be row or column"
            ));
        };
        let mut members = Vec::new();
        let mut seen = HashSet::new();
        loop {
            cur.skip_ws();
            if cur.eof() {
                break;
            }
            let id = take_id(&mut cur)?;
            let Some(&Entry::Node(node_idx)) = builder.by_id.get(&id) else {
                return Err(format!(
                    "Line {number}: align target `{id}` must be a declared service or junction"
                ));
            };
            if !seen.insert(node_idx) {
                return Err(format!("Line {number}: align lists `{id}` more than once"));
            }
            members.push(node_idx);
        }
        if members.len() < 2 {
            return Err(format!("Line {number}: align requires at least 2 members"));
        }
        let pairs = members.len() - 1;
        if builder.align_pairs.saturating_add(pairs) > MAX_ALIGN_PAIRS {
            return Err(format!(
                "Line {number}: an architecture diagram has at most {MAX_ALIGN_PAIRS} alignment pairs"
            ));
        }
        builder.align_pairs += pairs;
        builder.aligns.push(AlignData { axis, members });
        return Ok(());
    }

    parse_edge(&mut cur, builder)
}

fn parse_side(number: usize, byte: Option<u8>) -> Result<Side> {
    match byte {
        Some(b'L') => Ok(Side::Left),
        Some(b'R') => Ok(Side::Right),
        Some(b'T') => Ok(Side::Top),
        Some(b'B') => Ok(Side::Bottom),
        _ => Err(format!(
            "Line {number}: expected direction port L, R, T or B"
        )),
    }
}

fn resolve_endpoint(
    builder: &ArchBuilder,
    number: usize,
    id: &str,
    as_group: bool,
) -> Result<Entry> {
    let idx = match builder.by_id.get(id) {
        Some(&Entry::Node(idx)) => idx,
        Some(Entry::Group(_)) => {
            return Err(format!(
                "Line {number}: `{id}` is a group; link it through a service in it, as in `service{{group}}:R --> L:other`"
            ));
        }
        None => {
            return Err(format!(
                "Line {number}: `{id}` must be a declared service or junction"
            ));
        }
    };
    if as_group {
        let g = builder.nodes[idx].parent.ok_or_else(|| {
            format!("Line {number}: `{id}{{group}}` requires `{id}` to belong to a group")
        })?;
        return Ok(Entry::Group(g));
    }
    Ok(Entry::Node(idx))
}

fn parse_edge(cur: &mut Cursor<'_>, builder: &mut ArchBuilder) -> Result<()> {
    let number = cur.number;
    // As in Mermaid's grammar, spaces may separate any 2 parts of an edge, and `<` or `>` at
    // either end is an arrow into that end.
    let group = |cur: &mut Cursor<'_>| {
        cur.skip_ws();
        let found = cur.rest().starts_with("{group}");
        if found {
            cur.at += "{group}".len();
        }
        cur.skip_ws();
        found
    };
    let arrow = |cur: &mut Cursor<'_>| {
        cur.skip_ws();
        let found = cur.rest().starts_with(['<', '>']);
        if found {
            cur.at += 1;
        }
        cur.skip_ws();
        found.then_some(EndMark::Arrow)
    };
    let lhs_id = take_id(cur)?;
    let lhs_group = group(cur);
    if !cur.rest().starts_with(':') {
        return Err(format!("Line {number}: expected `:` before port direction"));
    }
    cur.at += 1;
    cur.skip_ws();
    let from_side = parse_side(number, cur.rest().as_bytes().first().copied())?;
    cur.at += 1;
    let tail = arrow(cur);

    let label = if cur.rest().starts_with("--") {
        cur.at += 2;
        String::new()
    } else if cur.rest().starts_with('-') {
        cur.at += 1;
        cur.skip_ws();
        if !cur.rest().starts_with('[') {
            return Err(format!("Line {number}: expected `--` or `-[label]-`"));
        }
        let text = read_bracket_title(cur)?;
        cur.skip_ws();
        if !cur.rest().starts_with('-') {
            return Err(format!("Line {number}: expected `-` after edge label"));
        }
        cur.at += 1;
        text
    } else {
        return Err(format!("Line {number}: expected `--` or `-[label]-`"));
    };

    let head = arrow(cur);
    let to_side = parse_side(number, cur.rest().as_bytes().first().copied())?;
    cur.at += 1;
    cur.skip_ws();
    if !cur.rest().starts_with(':') {
        return Err(format!("Line {number}: expected `:` after port direction"));
    }
    cur.at += 1;
    cur.skip_ws();
    let rhs_id = take_id(cur)?;
    let rhs_group = group(cur);
    expect_eol(cur)?;

    let from = resolve_endpoint(builder, number, &lhs_id, lhs_group)?;
    let to = resolve_endpoint(builder, number, &rhs_id, rhs_group)?;
    if lhs_id == rhs_id {
        return Err(format!(
            "Line {number}: cannot connect `{lhs_id}` to itself"
        ));
    }
    if from == to || builder.encloses(from, to) || builder.encloses(to, from) {
        return Err(format!(
            "Line {number}: `{{group}}` requires endpoints in different groups"
        ));
    }
    if builder.edges.len() >= MAX_EDGES {
        return Err(format!(
            "Line {number}: an architecture diagram has at most {MAX_EDGES} edges"
        ));
    }

    builder.edges.push(EdgeData {
        from,
        from_side,
        tail,
        to,
        to_side,
        head,
        label,
    });
    Ok(())
}
