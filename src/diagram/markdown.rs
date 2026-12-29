// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Replace fenced `mermaid` code blocks in a Markdown document with pure ASCII diagrams whilst
//! preserving all surrounding Markdown verbatim; see [`render_markdown`].

use super::graph::check_max_width;
use crate::{MAX_INPUT_BYTES, Result};

struct Fence {
    indent: String,
    marker: char,
    len: usize,
}

/// Detect an opening Markdown code fence (up to 3 leading spaces, 3+ backticks or tildes).
/// Returns the fence metadata and trimmed info string.
fn opening_fence(line: &str) -> Option<(Fence, &str)> {
    let leading = line.bytes().take_while(|&b| b == b' ').count();
    if leading > 3 {
        return None;
    }
    let rest = &line[leading..];
    let marker = match rest.as_bytes().first() {
        Some(b'`') => '`',
        Some(b'~') => '~',
        _ => return None,
    };
    let len = rest.bytes().take_while(|&b| b == marker as u8).count();
    if len < 3 {
        return None;
    }
    let info = rest[len..].trim();
    // Backtick fences cannot contain backticks in their info string (CommonMark).
    if marker == '`' && info.contains('`') {
        return None;
    }
    Some((
        Fence {
            indent: line[..leading].to_owned(),
            marker,
            len,
        },
        info,
    ))
}

fn is_closing_fence(line: &str, open: &Fence) -> bool {
    let leading = line.bytes().take_while(|&b| b == b' ').count();
    if leading > 3 {
        return false;
    }
    let rest = &line[leading..];
    let count = rest.bytes().take_while(|&b| b == open.marker as u8).count();
    count >= open.len && rest[count..].trim_matches([' ', '\t']).is_empty()
}

fn is_mermaid_info(info: &str) -> bool {
    info.split_whitespace()
        .next()
        .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"))
}

fn max_marker_run(text: &str, marker: char) -> usize {
    let mut best = 0;
    let mut current = 0;
    for byte in text.bytes() {
        if byte == marker as u8 {
            current += 1;
            best = best.max(current);
        } else {
            current = 0;
        }
    }
    best
}

fn split_line(raw_line: &str) -> (&str, &'static str) {
    ["\r\n", "\n", "\r"]
        .into_iter()
        .find_map(|eol| Some((raw_line.strip_suffix(eol)?, eol)))
        .unwrap_or((raw_line, ""))
}

/// Each line of `markdown` with its ending: `\n`, `\r\n` or a lone `\r`, as CommonMark reads
/// them.
fn raw_lines(markdown: &str) -> impl Iterator<Item = &str> {
    let mut rest = markdown;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest.find(['\n', '\r']).map_or(rest.len(), |at| {
            at + if rest[at..].starts_with("\r\n") { 2 } else { 1 }
        });
        let (line, after) = rest.split_at(end);
        rest = after;
        Some(line)
    })
}

/// Collect `(is_mermaid, raw_fenced_block)` for each top-level CommonMark fence, with lines
/// split as [`render_markdown`] splits them.
#[doc(hidden)]
pub fn fenced_blocks(markdown: &str) -> Vec<(bool, &str)> {
    let mut blocks = Vec::new();
    let mut active: Option<(Fence, bool, usize)> = None;
    let mut offset = 0usize;
    for raw_line in raw_lines(markdown) {
        let end = offset + raw_line.len();
        let (body, _) = split_line(raw_line);
        if let Some((fence, is_mermaid, start)) = active.take() {
            if is_closing_fence(body, &fence) {
                blocks.push((
                    is_mermaid,
                    markdown[start..end].trim_end_matches(['\r', '\n']),
                ));
            } else {
                active = Some((fence, is_mermaid, start));
            }
        } else if let Some((fence, info)) = opening_fence(body) {
            active = Some((fence, is_mermaid_info(info), offset));
        }
        offset = end;
    }
    if let Some((_, true, start)) = active {
        blocks.push((true, markdown[start..].trim_end_matches(['\r', '\n'])));
    }
    blocks
}

/// Read a Markdown document and replace every fenced `mermaid` code block in-place with an ASCII
/// `text` code block, preserving all surrounding Markdown and line endings verbatim.
///
/// Non-`mermaid` fenced code blocks (including a `markdown` fence that contains literal
/// ```` ```mermaid ```` examples) are passed through unchanged. When `max_width` is given, every
/// rendered diagram fits within that column limit.
///
/// ```
/// use apollinaire_ascii::diagram::render_markdown;
/// let doc = "# Flow\n\n```mermaid\ngraph LR\n  A --> B\n```\n";
/// let out = render_markdown(doc, None)?;
/// assert!(out.starts_with("# Flow\n\n```text\n+---+ +---+\n| A +>| B |\n+---+ +---+\n```\n"));
/// # Ok::<(), String>(())
/// ```
pub fn render_markdown(markdown: &str, max_width: Option<usize>) -> Result<String> {
    if markdown.len() > MAX_INPUT_BYTES {
        return Err("The Markdown input exceeds the 16 MiB limit".into());
    }
    if let Some(limit) = max_width {
        check_max_width(limit)?;
    }
    let mut output = String::with_capacity(markdown.len());
    // A byte order mark is written back, and is no part of the first line.
    let markdown = markdown.strip_prefix('\u{feff}').map_or(markdown, |rest| {
        output.push('\u{feff}');
        rest
    });
    let mut active: Option<(Fence, bool, usize, &'static str, String)> = None;
    for (index, raw_line) in raw_lines(markdown).enumerate() {
        let number = index + 1;
        let (body, eol) = split_line(raw_line);
        if let Some((fence, is_mermaid, open_line, open_eol, mut buffer)) = active.take() {
            if is_closing_fence(body, &fence) {
                if is_mermaid {
                    let frame = super::mermaid_fitted(&buffer, max_width)
                        .map_err(|err| in_file(&err, open_line))?;
                    let text = frame.text();
                    let fence_len = fence.len.max(max_marker_run(&text, fence.marker) + 1);
                    let marks: String = std::iter::repeat_n(fence.marker, fence_len).collect();
                    output.push_str(&fence.indent);
                    output.push_str(&marks);
                    output.push_str("text");
                    output.push_str(open_eol);
                    for drawn_line in text.split('\n') {
                        output.push_str(&fence.indent);
                        output.push_str(drawn_line);
                        output.push_str(open_eol);
                    }
                    output.push_str(&fence.indent);
                    output.push_str(&marks);
                    output.push_str(eol);
                } else {
                    output.push_str(raw_line);
                }
            } else {
                if is_mermaid {
                    buffer.push_str(body);
                    buffer.push('\n');
                } else {
                    output.push_str(raw_line);
                }
                active = Some((fence, is_mermaid, open_line, open_eol, buffer));
            }
            continue;
        }
        if let Some((fence, info)) = opening_fence(body) {
            let is_mermaid = is_mermaid_info(info);
            if !is_mermaid {
                output.push_str(raw_line);
            }
            let open_eol = if eol.is_empty() { "\n" } else { eol };
            active = Some((fence, is_mermaid, number, open_eol, String::new()));
        } else {
            output.push_str(raw_line);
        }
    }
    if let Some((_, true, open_line, _, _)) = active {
        return Err(format!(
            "Line {open_line}: the mermaid code block is not closed"
        ));
    }
    Ok(output)
}

/// A chart's error with the lines it names counted from the start of the file, where the chart's
/// fence is on line `open_line`; an error that starts with no line is the fence's.
fn in_file(error: &str, open_line: usize) -> String {
    const OPENED: &str = " opened on line ";
    let shifted = |text: &str| {
        let end = text.find(|c: char| !c.is_ascii_digit());
        let (number, rest) = text.split_at(end.unwrap_or(text.len()));
        let number: usize = number.parse().ok()?;
        Some(format!("{}{rest}", open_line + number))
    };
    let opened = error
        .split_once(OPENED)
        .and_then(|(what, line)| Some(format!("{what}{OPENED}{}", shifted(line)?)));
    let error = opened.as_deref().unwrap_or(error);
    match error.strip_prefix("Line ").and_then(shifted) {
        Some(rest) => format!("Line {rest}"),
        None => format!("Line {open_line}: {error}"),
    }
}
