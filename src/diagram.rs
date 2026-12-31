// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Box-and-arrow diagrams drawn with `+ - | > < ^ v`.
//!
//! Strokes join where they meet: a horizontal stroke over a vertical one, or the reverse,
//! becomes `+`, so boxes, elbows and crossings stay connected. Arrowheads count as strokes in
//! their direction. Drawing is clipped to the grid.
//!
//! ```
//! use apollinaire_ascii::Canvas;
//! let mut chart = Canvas::new(21, 3)?;
//! chart.diagram_box((0, 0), (6, 2), "CLI")?;
//! chart.diagram_box((14, 0), (20, 2), "LIB")?;
//! chart.connector((6, 1), (13, 1), true)?;
//! assert_eq!(
//!     chart.finish().text(),
//!     "+-----+       +-----+\n| CLI +------>| LIB |\n+-----+       +-----+"
//! );
//! # Ok::<(), String>(())
//! ```

use crate::{Canvas, Result, canvas::bounds, printable};

mod agentflow;
mod architecture;
mod block;
mod c4;
mod characters;
mod class;
mod cli_api;
mod cynefin;
mod er;
mod eventmodeling;
mod flowchart;
mod front_matter;
mod gantt;
mod git_graph;
mod graph;
mod grid;
mod info;
mod ishikawa;
mod journey;
mod kanban;
mod lane_syntax;
mod latin;
mod markdown;
mod mindmap;
mod packet;
mod pie;
mod quadrant;
mod radar;
mod railroad;
mod requirement;
mod sankey;
mod sequence;
mod state;
mod swimlane;
mod timeline;
mod treemap;
mod treeview;
mod usecase;
mod venn;
mod wardley;
mod xychart;
mod zenuml;
pub use agentflow::agentflow;
pub use architecture::architecture;
pub use block::block;
pub use c4::c4;
pub use class::class_diagram;
pub use cli_api::{capabilities_json, render_diagram_json};
pub use cynefin::cynefin;
pub use er::er_diagram;
pub use eventmodeling::eventmodeling;
pub use flowchart::flowchart;
pub use gantt::gantt;
pub use git_graph::git_graph;
pub use info::info;
pub use ishikawa::ishikawa;
pub use journey::journey;
pub use kanban::kanban;
#[doc(hidden)]
pub use markdown::fenced_blocks;
pub use markdown::render_markdown;
pub use mindmap::mindmap;
pub use packet::packet;
pub use pie::pie;
pub use quadrant::quadrant_chart;
pub use radar::radar;
pub use railroad::railroad;
pub use requirement::requirement_diagram;
pub use sankey::sankey;
pub use sequence::sequence;
pub use state::state_diagram;
pub use swimlane::swimlane;
pub use timeline::timeline;
pub use treemap::treemap;
pub use treeview::tree_view;
pub use usecase::usecase;
pub use venn::venn;
pub use wardley::wardley;
pub use xychart::xy_chart;
pub use zenuml::zenuml;

/// Lay out Mermaid text as a [`flowchart`], [`sequence`], [`state_diagram`], [`class_diagram`],
/// [`er_diagram`], [`gantt`] or [`pie`] chart, [`git_graph`], [`timeline`], user [`journey`],
/// [`mindmap`], [`block`] diagram, [`architecture`] diagram, [`quadrant_chart`], [`xy_chart`],
/// [`kanban`] board, [`treemap`], [`packet`] diagram, [`tree_view`], [`sankey`] diagram,
/// [`info`] box, [`radar`] chart, [`requirement_diagram`], [`ishikawa`] fishbone, [`venn`]
/// diagram, [`cynefin`] framework, [`wardley`] map, [`c4`] architecture diagram, [`usecase`]
/// diagram, [`eventmodeling`] timeline, [`swimlane`] process diagram, [`agentflow`] workflow,
/// [`railroad`] syntax diagram or [`zenuml`] sequence diagram, chosen by its first statement:
/// `flowchart` or `graph`, `sequenceDiagram`, `stateDiagram-v2` (or `stateDiagram`),
/// `classDiagram`, `erDiagram`, `gantt`, `pie`, `gitGraph`, `timeline`, `journey`, `mindmap`,
/// `block` (or `block-beta`), `architecture-beta` (or `architecture`), `quadrantChart`, `xychart-beta` (or `xychart`),
/// `kanban`, `treemap-beta` (or `treemap`), `packet-beta` (or `packet`), `treeView-beta` (or
/// `treeView`), `sankey-beta` (or `sankey`), `info`, `radar-beta` (or `radar`),
/// `requirementDiagram`, `ishikawa-beta` (or `ishikawa`), `venn-beta` (or `venn`),
/// `cynefin-beta` (or `cynefin`), `wardley-beta` (or `wardley`), `C4Context` (`C4Container`,
/// `C4Component`, `C4Dynamic`, `C4Deployment`), `usecase-beta` (or `usecase`), `eventmodeling`,
/// `swimlane-beta` (or `swimlane`), `agentflow` (or `agentflow-beta`), `railroad-beta`
/// (`railroad-ebnf`, `railroad-abnf`, `railroad-peg`, `railroad`) or `zenuml`.
///
/// In every type, text holding characters outside ASCII is written in ASCII: accented Latin
/// letters without their accents, Cyrillic, Greek, Korean and Japanese kana spelt in Latin
/// letters, and quotes, dashes, arrows and other common marks as `"`, `-`,
/// `->` and the like, always as text and never as Mermaid syntax. `\u{2705}` is `[ok]`,
/// `\u{274c}` is `[no]`, `\u{26a0}` is `[!]` and `\u{2753}` is `?`; most other emoji are left
/// out. Text with nothing left to draw, any other character, such as a Chinese one,
/// except on a comment line, and 2 texts that would be drawn alike in a type that tells things
/// apart by their text are refused with their line number.
///
/// ```
/// use apollinaire_ascii::diagram::mermaid;
/// let chart = mermaid("sequenceDiagram\n  A->>B: hi")?;
/// assert_eq!(
///     chart.text(),
///     "+---+  +---+\n| A |  | B |\n+-+-+  +-+-+\n  |  hi  |  \n  |----->|  \n+-+-+  +-+-+\n| A |  | B |\n+---+  +---+"
/// );
/// # Ok::<(), String>(())
/// ```
pub fn mermaid(source: &str) -> Result<crate::Frame> {
    mermaid_fitted(source, None)
}

/// Lay out Mermaid text as in [`mermaid`], wrapping or reflowing the drawing so its width is at
/// most `max_width` columns (1 to 512).
///
/// ```
/// use apollinaire_ascii::diagram::mermaid_with_max_width;
/// let chart = mermaid_with_max_width("graph LR\n  A[Start] --> B[Middle] --> C[Finish]", 20)?;
/// assert!(chart.width() <= 20);
/// # Ok::<(), String>(())
/// ```
pub fn mermaid_with_max_width(source: &str, max_width: usize) -> Result<crate::Frame> {
    mermaid_fitted(source, Some(max_width))
}

/// One structured parse warning produced by [`mermaid_best_effort`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseWarning {
    /// 1-based line number where parsing failed or trailing input was trimmed.
    pub line: usize,
    /// Diagnostic message explaining why the full input could not be rendered.
    pub message: String,
}

/// Result of opt-in streaming prefix rendering via [`mermaid_best_effort`].
#[derive(Debug, Clone)]
pub struct BestEffort {
    /// Rendered ASCII frame for the full diagram or longest valid prefix.
    pub frame: crate::Frame,
    /// Structured warnings when trailing incomplete lines were trimmed.
    pub warnings: Vec<ParseWarning>,
    /// 1-based line number from which trailing input was dropped, if any.
    pub truncated_from_line: Option<usize>,
}

/// Opt-in best-effort streaming prefix renderer: tries strict [`mermaid_fitted`] first,
/// then trims trailing incomplete lines (up to 64 steps) until the longest valid prefix
/// renders, returning structured [`ParseWarning`] diagnostics.
pub fn mermaid_best_effort(source: &str, max_width: Option<usize>) -> Result<BestEffort> {
    match mermaid_fitted(source, max_width) {
        Ok(frame) => Ok(BestEffort {
            frame,
            warnings: Vec::new(),
            truncated_from_line: None,
        }),
        Err(original_err) => {
            const MAX_ATTEMPTS: usize = 64;
            const MAX_WORK_BYTES: usize = 2 * 1024 * 1024;
            let lines: Vec<&str> = source.lines().collect();
            let first_trim = lines.first().map(|l| l.trim()).unwrap_or("");
            let fence = if first_trim.starts_with("```") {
                Some("```")
            } else if first_trim.starts_with("~~~") {
                Some("~~~")
            } else {
                None
            };
            let start_keep = error_line_number(&original_err)
                .map(|n| n.saturating_sub(1).min(lines.len().saturating_sub(1)))
                .unwrap_or_else(|| lines.len().saturating_sub(1));
            let mut work_bytes = 0usize;
            let mut keep = start_keep;
            for _ in 0..MAX_ATTEMPTS {
                if keep == 0 {
                    break;
                }
                let mut candidate = lines[..keep].join("\n");
                if let Some(f) = fence
                    && !lines[..keep].iter().skip(1).any(|l| l.trim() == f)
                {
                    candidate.push('\n');
                    candidate.push_str(f);
                }
                work_bytes = work_bytes.saturating_add(candidate.len());
                if work_bytes > MAX_WORK_BYTES {
                    break;
                }
                match mermaid_fitted(&candidate, max_width) {
                    Ok(frame) => {
                        let cut_line = keep + 1;
                        return Ok(BestEffort {
                            frame,
                            warnings: vec![ParseWarning {
                                line: cut_line,
                                message: original_err,
                            }],
                            truncated_from_line: Some(cut_line),
                        });
                    }
                    // Trim to before the line at fault, such as a subgraph the cut left open.
                    Err(error) => {
                        let fault = error_line_number(&error).unwrap_or(keep);
                        keep = fault.min(keep).saturating_sub(1);
                    }
                }
            }
            Err(original_err)
        }
    }
}

/// Limits on Mermaid text, which [`Budget::check`] applies before any parser reads it, so text
/// too large to lay out is refused without being copied or parsed.
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    /// The most bytes of text.
    pub max_bytes: usize,
    /// The most statements: lines with text that are not `%%` comments.
    pub max_statements: usize,
}

impl Budget {
    /// The 16 MiB every renderer already takes, and 65,536 statements.
    pub const DEFAULT: Self = Self {
        max_bytes: crate::MAX_INPUT_BYTES,
        max_statements: 65_536,
    };

    /// For untrusted or streamed text: 64 KiB and 1,024 statements, the most blocks a block
    /// diagram or groups and services an architecture diagram draws.
    pub const STRICT: Self = Self {
        max_bytes: 64 * 1024,
        max_statements: 1024,
    };

    /// Refuse `source` if it is over this budget: its size first, before any line is read, then
    /// its statements, counting no further than the first one over.
    ///
    /// ```
    /// use apollinaire_ascii::diagram::Budget;
    /// assert!(Budget::STRICT.check("graph LR\n  A --> B").is_ok());
    /// assert_eq!(
    ///     Budget::STRICT.check(&"%%\n".repeat(30_000)).unwrap_err(),
    ///     "The diagram is 90000 bytes, over the budget of 65536 bytes"
    /// );
    /// ```
    pub fn check(&self, source: &str) -> Result<()> {
        let bytes = characters::source_len(source);
        if bytes > self.max_bytes {
            return Err(format!(
                "The diagram is {bytes} bytes, over the budget of {} bytes",
                self.max_bytes
            ));
        }
        let mut statements = 0;
        for (number, line) in numbered_lines(source) {
            let line = line.trim();
            if line.is_empty() || line.starts_with("%%") {
                continue;
            }
            statements += 1;
            if statements > self.max_statements {
                return Err(format!(
                    "Line {number}: statement {statements} is over the budget of {} statements",
                    self.max_statements
                ));
            }
        }
        Ok(())
    }
}

fn error_line_number(err: &str) -> Option<usize> {
    let rest = err.strip_prefix("Line ")?;
    let (digits, _) = rest.split_once(':')?;
    digits.trim().parse().ok()
}

pub(super) fn push_wrapped(lines: &mut Vec<String>, text: &str, width: usize) {
    lines.extend(graph::wrap_lines(text, width.max(1)));
}

pub(super) fn check_min_width(
    max_width: Option<usize>,
    min_width: usize,
    kind: &str,
) -> Result<usize> {
    let cap = max_width.unwrap_or(crate::MAX_WIDTH).min(crate::MAX_WIDTH);
    if cap < min_width {
        return Err(format!(
            "The {kind} needs a --max-width of at least {min_width} columns"
        ));
    }
    Ok(cap)
}

/// What follows the diagram type `kind` on its line, without a comment: Mermaid reads a statement
/// there too.
pub(super) fn after_kind<'a>(line: &'a str, kind: &str) -> Option<&'a str> {
    let rest = line.trim().strip_prefix(kind)?;
    let text = rest.trim_start_matches([' ', '\t', ';']);
    let comment = text.starts_with("%%");
    (rest.is_empty() || comment || text.len() < rest.len()).then_some(if comment {
        ""
    } else {
        text
    })
}

/// Held `text` without the marks Mermaid 13 reads as Markdown: `*` and `_` round emphasis, the
/// backticks round code and the backslash before a mark that is no mark. A [`characters::SEAM`]
/// is left for each, so that what was on either side of it is read as no code or line break.
/// `codes` is whether Mermaid reads entity codes such as `#35;` in the text after this.
fn without_marks(text: &str, codes: bool) -> String {
    // The length of `text` from the last of each mark on.
    let last = ["*", "_", "**", "__"].map(|mark| text.rfind(mark).map_or(0, |at| text[at..].len()));
    let mut plain = String::with_capacity(text.len());
    // Whether italic and bold text is open, by either mark.
    let mut open = [false; 2];
    let mut before = None;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        let previous = before.replace(c);
        match c {
            '\\' if rest.starts_with(|c: char| c.is_ascii_punctuation()) => {
                let (mark, next) = rest.split_at(1);
                plain.push(characters::SEAM);
                // Mermaid writes a code it knows as HTML's first, so `\#35;` is drawn `&#35;` and
                // `\#lt;` `&lt;`. Any other is left whole, to be refused as it is with no `\`.
                let code = entity_length(rest).filter(|_| codes && mark == "#");
                let code = code.map(|length| &rest[1..length - 1]);
                let (written, known) = match code {
                    None => (mark, true),
                    Some(code) if code.bytes().all(|b| b.is_ascii_digit()) => ("&#", true),
                    Some(code) => {
                        let known = ENTITIES.iter().any(|known| known.0 == code);
                        (if known { "&" } else { mark }, known)
                    }
                };
                plain.push_str(written);
                if known {
                    plain.push(characters::SEAM);
                }
                before = mark.chars().next();
                rest = next;
            }
            '`' if let Some((code, next)) = rest.split_once('`')
                && !code.is_empty() =>
            {
                plain.push(characters::SEAM);
                plain.push_str(code);
                plain.push(characters::SEAM);
                rest = next;
            }
            '*' | '_' => {
                let next = rest.strip_prefix(c);
                let double = usize::from(next.is_some());
                let next = next.unwrap_or(rest);
                let after = next.chars().next();
                let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
                let word =
                    |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
                let marks = if open[double] {
                    !space(previous)
                } else {
                    !space(after) && last[2 * double + usize::from(c == '_')] < next.len()
                };
                if marks && !(c == '_' && word(previous) && word(after)) {
                    open[double] ^= true;
                    plain.push(characters::SEAM);
                    rest = next;
                } else {
                    plain.push(c);
                }
            }
            _ => plain.push(c),
        }
    }
    plain
}

/// Each line of `text` [`without_marks`], with a `<br>` between them.
fn unmarked_lines(number: usize, text: &str) -> Result<String> {
    let lines = split_breaks(number, text, true)?;
    let lines: Vec<_> = lines.iter().map(|line| without_marks(line, true)).collect();
    Ok(lines.join("<br>"))
}

/// Refuse `source` when its byte length before holding non-ASCII characters exceeds 16 MiB.
pub(super) fn check_input_size(source: &str, kind: &str) -> Result<()> {
    if characters::source_len(source) > crate::MAX_INPUT_BYTES {
        return Err(format!("The {kind} exceeds the 16 MiB input limit"));
    }
    Ok(())
}

/// Validate a Markdown string given from after its first backtick, returning its trimmed body.
pub(super) fn markdown_strip(number: usize, text: &str) -> Result<&str> {
    let text = text
        .strip_suffix('`')
        .map(str::trim)
        .filter(|text| !text.is_empty() && !text.contains('`'))
        .ok_or_else(|| format!("Line {number}: a Markdown string is text between 2 backticks"))?;
    let link = text
        .split_once('[')
        .is_some_and(|(_, text)| text.contains("]("));
    if link {
        return Err(format!(
            "Line {number}: a Markdown string is read only without ]("
        ));
    }
    Ok(text)
}

/// The lines Mermaid 13 draws for a validated Markdown body, with list marks and emphasis stripped.
pub(super) fn markdown_body(number: usize, text: &str) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    let mut outer = usize::MAX;
    for line in split_breaks(number, text, true)? {
        let row = line.trim();
        if row.is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let item = row.strip_prefix("- ").or_else(|| row.strip_prefix("* "));
        let mark = match item {
            None => "",
            Some(_) if indent > outer => "- ",
            Some(_) => {
                outer = indent;
                "* "
            }
        };
        let row = without_marks(item.unwrap_or(row).trim_start(), true);
        lines.push(format!("{mark}{row}"));
    }
    Ok(lines)
}

/// Markdown on 1 line as Mermaid 13 draws it. It reads the marks before the codes.
fn decode_marked(number: usize, text: &str) -> Result<String> {
    check_dropped_tags(number, text, text, true, false)?;
    let lines = unmarked_lines(number, text)?;
    decode_span(number, &lines, &lines)
}

/// Trim a statement and strip any trailing `%%` comment outside quotes.
pub(super) fn strip_inline_comment(raw: &str) -> &str {
    split_unquoted(raw, "%%")
        .map_or(raw, |(stmt, _)| stmt)
        .trim()
}

/// Find a delimiter outside single or double quotes, skipping escaped quotes.
pub(super) fn split_unquoted<'a>(raw: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    let mut chars = raw.char_indices();
    let mut quote = None;
    while let Some((i, ch)) = chars.next() {
        match (quote, ch) {
            (Some(_), '\\') => {
                chars.next();
            }
            (None, '\'') if characters::ends_in_word(&raw[..i]) => {}
            (None, '"' | '\'') => quote = Some(ch),
            (Some(end), c) if end == c => quote = None,
            (None, _) => {
                if let Some(rest) = raw[i..].strip_prefix(sep) {
                    return Some((&raw[..i], rest));
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn parse_title(number: usize, kind: &str, rest: &str) -> Result<String> {
    let text = clean_quoted(number, rest)?;
    if text.is_empty() {
        return Err(format!("Line {number}: empty {kind} title"));
    }
    Ok(text)
}

pub(super) fn prepend_title(
    frame: crate::Frame,
    title: Option<&str>,
    max_width: Option<usize>,
    kind: &str,
) -> Result<crate::Frame> {
    let Some(title) = title else {
        return Ok(frame);
    };
    let cap = max_width.unwrap_or(crate::MAX_WIDTH).min(crate::MAX_WIDTH);
    let mut lines = Vec::new();
    for line in title.split('\n') {
        push_wrapped(
            &mut lines,
            &characters::ascii(line).unwrap_or_default(),
            cap,
        );
    }
    lines.extend(frame.text().lines().map(str::to_string));
    lines_to_frame(lines, max_width, kind)
}

/// Whether a diagram's front matter title strips `<a>` tags or renders them as text.
#[derive(Clone, Copy)]
enum TitleLinks {
    Strip,
    Keep,
}

fn title_links_for(family: &str) -> TitleLinks {
    if matches!(
        family,
        "flowchart"
            | "state"
            | "class"
            | "er"
            | "gitgraph"
            | "mindmap"
            | "requirement"
            | "usecase"
            | "eventmodeling"
            | "swimlane"
            | "agentflow"
    ) {
        TitleLinks::Keep
    } else {
        TitleLinks::Strip
    }
}

/// The title `text` in front matter as it is drawn, with a new line for each line break.
fn front_title_text(number: usize, text: &str, links: TitleLinks) -> Result<String> {
    let held = characters::hold_all(text).unwrap_or_default();
    let mut link = false;
    let link_state = matches!(links, TitleLinks::Strip).then_some(&mut link);
    let lines = split_breaks_with(number, &held, false, link_state)?;
    let mut out = Vec::with_capacity(lines.len());
    for line in &lines {
        let decoded = hold_codes(line, &['&'])?;
        out.push(characters::plain(&decoded).unwrap_or_default());
    }
    Ok(out.join("\n"))
}

pub(super) fn lines_to_frame(
    lines: Vec<String>,
    max_width: Option<usize>,
    kind: &str,
) -> Result<crate::Frame> {
    let cap = max_width.unwrap_or(crate::MAX_WIDTH).min(crate::MAX_WIDTH);
    let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    if width > cap {
        if width > crate::MAX_WIDTH {
            return Err(format!(
                "The {kind} exceeds the {}-column limit",
                crate::MAX_WIDTH
            ));
        }
        return Err(format!(
            "The {kind} needs a --max-width of at least {width} columns"
        ));
    }
    if lines.len() > crate::MAX_HEIGHT {
        return Err(format!(
            "The {kind} exceeds the {}-row limit",
            crate::MAX_HEIGHT
        ));
    }
    let mut canvas = Canvas::new(width, lines.len())?;
    for (y, line) in lines.iter().enumerate() {
        let row = i32::try_from(y).map_err(|_| format!("{kind} row index overflow"))?;
        canvas.text(0, row, line)?;
    }
    Ok(canvas.finish())
}

fn handle_block_or_acc(
    trimmed: &str,
    number: usize,
    started: bool,
    in_block: &mut bool,
    block_line: &mut usize,
) -> bool {
    if *in_block {
        if trimmed.contains('}') {
            *in_block = false;
        }
        return true;
    }
    if trimmed.is_empty() || trimmed.starts_with("%%") {
        return true;
    }
    if started && let Some(opens_block) = timeline::accessibility(trimmed) {
        if opens_block && !trimmed.contains('}') {
            *in_block = true;
            *block_line = number;
        }
        return true;
    }
    false
}

pub(super) fn parse_kind_lines(
    source: &str,
    kind: &str,
    headers: &[&str],
    expand_tabs: bool,
    mut on_body: impl FnMut(usize, usize, &str) -> Result<()>,
) -> Result<()> {
    parse_kind_text(
        source,
        kind,
        headers,
        expand_tabs,
        |number, indent, line| {
            if line.starts_with("%%") {
                return Ok(());
            }
            on_body(number, indent, line)
        },
    )
}

/// [`parse_kind_lines`] with the comments that take a whole line.
fn parse_kind_text(
    source: &str,
    kind: &str,
    headers: &[&str],
    expand_tabs: bool,
    mut on_body: impl FnMut(usize, usize, &str) -> Result<()>,
) -> Result<()> {
    check_input_size(source, kind)?;
    let mut started = false;
    let mut in_block = false;
    let mut block_line = 0;
    mermaid_lines(source, |number, raw| {
        let owned;
        let line = if expand_tabs {
            owned = raw.replace('\t', "  ");
            owned.as_str()
        } else {
            raw
        };
        let trimmed = line.trim();
        let comment = started && !in_block && trimmed.starts_with("%%");
        if !comment && handle_block_or_acc(trimmed, number, started, &mut in_block, &mut block_line)
        {
            return Ok(());
        }
        if !started {
            let head = trimmed.split("%%").next().unwrap_or("").trim();
            if headers.contains(&head) {
                started = true;
                return Ok(());
            }
            return Err(format!("Line {number}: expected {}", headers.join(" or ")));
        }
        let indent = line.len() - line.trim_start().len();
        if expand_tabs {
            visit_line(number, line, &mut |n, l| on_body(n, indent, l.trim()))
        } else {
            on_body(number, indent, trimmed)
        }
    })?;
    if !started {
        return Err(format!("A {kind} starts with {}", headers.join(" or ")));
    }
    if in_block {
        return Err(format!(
            "The accDescr block opened on line {block_line} is not closed"
        ));
    }
    Ok(())
}

pub(super) struct IndentTree<T> {
    stack: Vec<(usize, T)>,
    pub(super) roots: Vec<T>,
}

impl<T> Default for IndentTree<T> {
    fn default() -> Self {
        Self {
            stack: Vec::new(),
            roots: Vec::new(),
        }
    }
}

impl<T> IndentTree<T> {
    pub(super) fn finish_above(&mut self, indent: usize, mut push_child: impl FnMut(&mut T, T)) {
        while let Some(&(top_indent, _)) = self.stack.last() {
            if top_indent < indent {
                break;
            }
            let (_, node) = self.stack.pop().expect("checked non-empty");
            if let Some((_, parent)) = self.stack.last_mut() {
                push_child(parent, node);
            } else {
                self.roots.push(node);
            }
        }
    }

    pub(super) fn push(
        &mut self,
        indent: usize,
        node: T,
        number: usize,
        kind: &str,
        max_nesting: usize,
        push_child: impl FnMut(&mut T, T),
    ) -> Result<()> {
        self.finish_above(indent, push_child);
        if self.stack.len() >= max_nesting {
            return Err(format!(
                "Line {number}: {kind} nesting exceeds {max_nesting} levels"
            ));
        }
        self.stack.push((indent, node));
        Ok(())
    }
}

type Render = fn(&str, Option<usize>) -> Result<crate::Frame>;
/// A line of Mermaid text and its number.
type Line<'a> = (usize, &'a str);

/// Each Mermaid diagram family [`mermaid`] reads: its name, a stable lowercase identifier that is
/// its Mermaid keyword without a suffix, the first words that select it and its renderer. Text
/// whose first word is none of these is read as a timeline if it is a timeline header, refused if
/// that word is only ASCII letters, digits and hyphens, and otherwise read as a flowchart.
#[rustfmt::skip]
const FAMILIES: &[(&str, &[&str], Render)] = &[
    ("flowchart", &["flowchart", "graph", "flowchart-elk"], flowchart::flowchart_fitted),
    ("sequence", &["sequenceDiagram"], sequence::sequence_fitted),
    ("state", &["stateDiagram-v2", "stateDiagram"], state::state_diagram_fitted),
    (
        "class",
        &["classDiagram", "classDiagram-v2"],
        class::class_diagram_fitted,
    ),
    ("er", &["erDiagram"], er::er_diagram_fitted),
    ("gantt", &["gantt"], gantt::gantt_fitted),
    ("pie", &["pie"], pie::pie_fitted),
    ("gitgraph", &["gitGraph", "gitGraph:"], git_graph::git_graph_fitted),
    ("timeline", &["timeline"], timeline::timeline_fitted),
    ("journey", &["journey"], journey::journey_fitted),
    ("mindmap", &["mindmap"], mindmap::mindmap_fitted),
    ("block", &["block", "block-beta"], block::block_fitted),
    ("architecture", &["architecture-beta", "architecture"], architecture::architecture_fitted),
    ("quadrant", &["quadrantChart"], quadrant::quadrant_fitted),
    ("xychart", &["xychart-beta", "xychart"], xychart::xychart_fitted),
    ("kanban", &["kanban"], kanban::kanban_fitted),
    ("treemap", &["treemap-beta", "treemap"], treemap::treemap_fitted),
    ("packet", &["packet-beta", "packet"], packet::packet_fitted),
    ("treeview", &["treeView-beta", "treeView"], treeview::tree_view_fitted),
    ("sankey", &["sankey-beta", "sankey"], sankey::sankey_fitted),
    ("info", &["info"], info::info_fitted),
    ("radar", &["radar-beta", "radar"], radar::radar_fitted),
    ("requirement", &["requirementDiagram"], requirement::requirement_fitted),
    ("ishikawa", &["ishikawa-beta", "ishikawa"], ishikawa::ishikawa_fitted),
    ("venn", &["venn-beta", "venn"], venn::venn_fitted),
    ("cynefin", &["cynefin-beta", "cynefin"], cynefin::cynefin_fitted),
    ("wardley", &["wardley-beta", "wardley"], wardley::wardley_fitted),
    ("c4", &["C4Context", "C4Container", "C4Component", "C4Dynamic", "C4Deployment"], c4::c4_fitted),
    ("usecase", &["usecase-beta", "usecase"], usecase::usecase_fitted),
    ("eventmodeling", &["eventmodeling"], eventmodeling::eventmodeling_fitted),
    ("swimlane", &["swimlane-beta", "swimlane"], swimlane::swimlane_fitted),
    ("agentflow", &["agentflow", "agentflow-beta"], agentflow::agentflow_fitted),
    ("railroad", &["railroad-beta", "railroad-ebnf-beta", "railroad-abnf-beta", "railroad-peg-beta", "railroad", "railroad-ebnf", "railroad-abnf", "railroad-peg"], railroad::railroad_fitted),
    ("zenuml", &["zenuml"], zenuml::zenuml_fitted),
];

/// The Mermaid diagram families [`mermaid`] reads, each with the first-statement keywords that
/// select it.
///
/// ```
/// use apollinaire_ascii::diagram::mermaid_families;
/// assert!(mermaid_families().any(|(name, words)| name == "pie" && words == ["pie"]));
/// ```
pub fn mermaid_families() -> impl Iterator<Item = (&'static str, &'static [&'static str])> {
    FAMILIES.iter().map(|&(name, words, _)| (name, words))
}

const KINDS: &str = "a Mermaid diagram starts with flowchart, graph, sequenceDiagram, stateDiagram-v2, classDiagram, erDiagram, gantt, pie, gitGraph, timeline, journey, mindmap, block, architecture-beta, quadrantChart, xychart-beta, kanban, treemap-beta, packet-beta, treeView-beta, sankey-beta, info, radar-beta, requirementDiagram, ishikawa-beta, venn-beta, cynefin-beta, wardley-beta, C4Context, usecase-beta, eventmodeling, swimlane-beta, agentflow, railroad-beta or zenuml";

pub(super) fn with_front_title(source: &str, render: Render) -> Result<crate::Frame> {
    with_front_title_links(source, render, TitleLinks::Strip)
}

pub(super) fn with_literal_link_front_title(source: &str, render: Render) -> Result<crate::Frame> {
    with_front_title_links(source, render, TitleLinks::Keep)
}

fn with_front_title_links(source: &str, render: Render, links: TitleLinks) -> Result<crate::Frame> {
    characters::held(source, |source| {
        let frame = render(source, None)?;
        let mut front_title = None;
        let _ = mermaid_lines_with(
            source,
            |number, path, value| {
                if path == ["title"] {
                    front_title = Some(front_title_text(number, value, links));
                }
                Ok(())
            },
            |_, _| Ok(()),
        );
        let front_title = front_title.transpose()?;
        prepend_title(frame, front_title.as_deref(), None, "diagram")
    })
}

pub(crate) fn mermaid_fitted(source: &str, max_width: Option<usize>) -> Result<crate::Frame> {
    if let Some(limit) = max_width {
        graph::check_max_width(limit)?;
    }
    characters::held(source, |source| mermaid_held(source, max_width))
}

fn mermaid_held(source: &str, max_width: Option<usize>) -> Result<crate::Frame> {
    // Unclosed front matter or a code fence that is unclosed, tagged otherwise or
    // followed by text is reported before the diagram type. The type is read from the first
    // statement; one that is a timeline comment defers to the next statement that is not.
    let (mut first, mut after_comment, mut directive_line, mut front_title) =
        (None, None, None::<usize>, None);
    mermaid_lines_with(
        source,
        |number, path, value| {
            if path == ["title"] {
                front_title = Some((number, value));
            }
            Ok(())
        },
        |number, text| {
            let line = past_directives(number, text, &mut directive_line).trim();
            if line.is_empty() || line.starts_with("%%") {
                return Ok(());
            }
            match first {
                None => first = Some((number, line)),
                Some((_, head)) if after_comment.is_none() && timeline::comment(head) => {
                    if !timeline::comment(line) {
                        after_comment = Some(line);
                    }
                }
                Some(_) => {}
            }
            Ok(())
        },
    )?;
    if let Some(open) = directive_line {
        return Err(unclosed_directive(open));
    }
    let Some((number, line)) = first else {
        return Err(format!("The text is empty: {KINDS}"));
    };
    let (frame, title_links) =
        if timeline::comment(line) && after_comment.and_then(timeline::header).is_some() {
            (
                timeline::timeline_fitted(source, max_width)?,
                TitleLinks::Strip,
            )
        } else {
            let word = line.split([' ', '\t', ';']).next().unwrap_or_default();
            if let Some(&(name, _, render)) =
                FAMILIES.iter().find(|(_, words, _)| words.contains(&word))
            {
                (render(source, max_width)?, title_links_for(name))
            } else if timeline::header(line).is_some() {
                (
                    timeline::timeline_fitted(source, max_width)?,
                    TitleLinks::Strip,
                )
            } else if word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return Err(format!("Line {number}: {KINDS}"));
            } else {
                return flowchart::flowchart_fitted(source, max_width);
            }
        };
    let front_title = front_title
        .map(|(number, value)| front_title_text(number, value, title_links))
        .transpose()?;
    prepend_title(frame, front_title.as_deref(), max_width, "diagram")
}

/// Split a Mermaid line at each `;` outside double quotes and `#entity;` codes.
fn split_statements(line: &str) -> Vec<&str> {
    let (mut parts, mut start, mut at, mut in_quotes) = (Vec::new(), 0, 0, false);
    let bytes = line.as_bytes();
    while let Some(&byte) = bytes.get(at) {
        if byte == b'"' {
            in_quotes = !in_quotes;
            at += 1;
            continue;
        }
        if !in_quotes {
            if byte == b'#'
                && let Some(entity) = entity_length(&line[at..])
            {
                at += entity;
                continue;
            }
            if byte == b';' {
                parts.push(&line[start..at]);
                start = at + 1;
            }
        }
        at += 1;
    }
    parts.push(&line[start..]);
    parts
}

/// Whether the word after the first in `line` is a name, not the start of a link or of a label.
fn names_target(line: &str) -> bool {
    line.split_whitespace().nth(1).is_some_and(|word| {
        !word.starts_with([':', '<']) && !word.contains("--") && !word.contains("..")
    })
}

/// A number as it was written, without the noise that adding fractions leaves.
fn number_text(value: f64) -> String {
    let rounded = (value * 1e6).round() / 1e6;
    let value = if rounded == 0.0 || !rounded.is_finite() {
        value
    } else {
        rounded
    };
    // A zero below nothing is still 0.
    (value + 0.0).to_string()
}

/// The parts of `text` between the commas outside double quotes, trimmed.
fn comma_list(text: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    text.split(move |c| {
        quoted ^= c == '"';
        c == ',' && !quoted
    })
    .map(str::trim)
}

/// `text` without its first word when that word is `word` in any letter case.
fn keyword<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let (first, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    first.eq_ignore_ascii_case(word).then(|| rest.trim())
}

/// The HTML character names Mermaid 13.0.0 decodes whose characters have an ASCII form here;
/// the no-break space is drawn as a plain space.
const ENTITIES: &[(&str, char)] = &[
    ("excl", '!'),
    ("quot", '"'),
    ("num", '#'),
    ("dollar", '$'),
    ("percnt", '%'),
    ("amp", '&'),
    ("apos", '\''),
    ("lpar", '('),
    ("rpar", ')'),
    ("ast", '*'),
    ("plus", '+'),
    ("comma", ','),
    ("period", '.'),
    ("sol", '/'),
    ("colon", ':'),
    ("semi", ';'),
    ("lt", '<'),
    ("equals", '='),
    ("gt", '>'),
    ("quest", '?'),
    ("commat", '@'),
    ("lsqb", '['),
    ("bsol", '\\'),
    ("rsqb", ']'),
    ("lowbar", '_'),
    ("grave", '`'),
    ("lcub", '{'),
    ("verbar", '|'),
    ("vert", '|'),
    ("rcub", '}'),
    ("nbsp", ' '),
    ("shy", '\u{ad}'),
    ("sect", '§'),
    ("pound", '£'),
    ("euro", '€'),
    ("ndash", '\u{2013}'),
    ("mdash", '\u{2014}'),
    ("lsquo", '\u{2018}'),
    ("rsquo", '\u{2019}'),
    ("ldquo", '\u{201c}'),
    ("rdquo", '\u{201d}'),
    ("hellip", '\u{2026}'),
    ("laquo", '«'),
    ("raquo", '»'),
    ("bull", '•'),
    ("middot", '·'),
    ("larr", '←'),
    ("uarr", '↑'),
    ("rarr", '→'),
    ("darr", '↓'),
    ("harr", '↔'),
    ("rArr", '⇒'),
    ("hArr", '⇔'),
    ("times", '×'),
    ("divide", '÷'),
    ("plusmn", '±'),
    ("ne", '≠'),
    ("le", '≤'),
    ("ge", '≥'),
    ("deg", '°'),
    ("copy", '©'),
    ("reg", '®'),
    ("trade", '™'),
    ("check", '✓'),
];

/// The length of the entity code such as `#59;` or `#quot;` at the start of `text`, if one is.
fn entity_length(text: &str) -> Option<usize> {
    let name = text[1..]
        .bytes()
        .take_while(u8::is_ascii_alphanumeric)
        .count();
    (name > 0 && text.as_bytes().get(1 + name) == Some(&b';')).then_some(name + 2)
}

/// Text with each of Mermaid's entity codes written as its character: `#59;` (decimal) as `;`,
/// `#quot;` (an HTML name) as `"`. A `#` starting no code is kept as written. Mermaid 12.3.0's
/// `encodeEntities` writes every code as an HTML one, so a hexadecimal code such as `#x3B;`
/// (shown as `&x3B;`, or as `#x3B` where a `style` or `classDef` rewrite first drops the line's
/// last `;`) and a number that is no Unicode character (shown as U+FFFD) are refused,
/// as are a code for a character that cannot be written in ASCII and a name this does not know:
/// the drawing is ASCII, one column a character.
/// Strip optional surrounding single or double quotes, trim, and decode Mermaid entities.
pub(super) fn clean_quoted(number: usize, raw: &str) -> Result<String> {
    decode(number, unquoted(raw))
}

/// The name `raw`, quoted or not.
fn clean_name(number: usize, raw: &str) -> Result<Name> {
    let text = unquoted(raw);
    Name::read(number, text, text)
}

/// `raw` without the white space and then the quotes round it.
pub(super) fn unquoted(raw: &str) -> &str {
    let raw = raw.trim();
    let within = |quote| raw.strip_prefix(quote)?.strip_suffix(quote);
    within('"').or_else(|| within('\'')).unwrap_or(raw)
}

fn decode(number: usize, text: &str) -> Result<String> {
    decode_span(number, text, text)
}

/// `text` as 1 line of a drawing: its codes as their characters, and a space for each line break.
pub(super) fn decode_span(number: usize, text: &str, source: &str) -> Result<String> {
    check_dropped_tags(number, text, source, false, false)?;
    let lines = split_breaks(number, text, false)?;
    if let [line] = &lines[..] {
        return decode_unchecked(number, line);
    }
    let mut row = String::new();
    for line in lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
    {
        if !row.is_empty() {
            row.push(' ');
        }
        row.push_str(&decode_unchecked(number, line)?);
    }
    Ok(row)
}

/// A name that is told from the others as Mermaid does it: `<b>a</b>` is not `a`, though both are
/// drawn alike.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Name {
    /// As it is drawn.
    text: String,
    /// With its tags and line breaks as they are written.
    written: String,
}

impl Name {
    /// The name `text`, from `source`.
    fn read(number: usize, text: &str, source: &str) -> Result<Self> {
        let drawn_text = decode_span(number, text, source)?;
        let held = hold_codes_outside_tags(text, &['#', '&'], false, false)
            .map_err(|error| format!("Line {number}: {error}"))?;
        let written =
            characters::drawn(&held).map_err(|error| format!("Line {number}: {error}"))?;
        Ok(Self {
            text: drawn_text,
            written,
        })
    }
}

impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// `text` with its codes as their characters, and each line break as it is written.
fn decode_name(number: usize, text: &str) -> Result<String> {
    check_dropped(number, text, text)?;
    decode_unchecked(number, text)
}

/// Refuse text from `source` that has lost a `;` to a `style` or `classDef` rewrite.
fn check_dropped(number: usize, text: &str, source: &str) -> Result<()> {
    check_dropped_with(number, text, source, None)
}

/// Like [`check_dropped`], skipping any `;` inside an HTML tag that [`without_tags`] drops.
/// `link` is whether an `<a>` is already open before `source`.
pub(super) fn check_dropped_tags(
    number: usize,
    text: &str,
    source: &str,
    marks: bool,
    link: bool,
) -> Result<()> {
    check_dropped_with(number, text, source, Some((marks, link)))
}

fn check_dropped_with(
    number: usize,
    text: &str,
    source: &str,
    skip_tags: Option<(bool, bool)>,
) -> Result<()> {
    let dropped = CURRENT_LINE.with_borrow(|current| {
        current.as_ref().is_some_and(|ctx| {
            ctx.number == number
                && source
                    .as_ptr()
                    .addr()
                    .checked_sub(ctx.start)
                    .is_some_and(|base| {
                        ctx.raw.len().checked_sub(base).is_some_and(|rem| {
                            source.len() <= rem
                                && ctx.dropped().iter().any(|&at| {
                                    (base..base + source.len()).contains(&at)
                                        && !skip_tags.is_some_and(|(marks, link)| {
                                            in_dropped_tag(source, at - base, marks, link)
                                        })
                                })
                        })
                    })
        })
    });
    if !dropped {
        return Ok(());
    }
    Err(match first_hex_entity(text) {
        Some(code) => format!(
            "Line {number}: write {code} in decimal; Mermaid draws no hexadecimal code as its character"
        ),
        None => format!(
            "Line {number}: Mermaid's style or classDef rewrite drops the ; in this text; end the line with ;"
        ),
    })
}

/// `text` with Mermaid's codes such as `#59;` and HTML's names such as `&lt;` as their characters.
/// Mermaid keeps an `&` that starts no name it knows.
pub(super) fn decode_unchecked(number: usize, text: &str) -> Result<String> {
    decode_codes(text, &['#', '&']).map_err(|error| format!("Line {number}: {error}"))
}

fn is_hex_entity_name(name: &str) -> bool {
    name.len() > 1
        && name.starts_with(['x', 'X'])
        && name[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn first_hex_entity(text: &str) -> Option<&str> {
    let mut rest = text;
    while let Some(at) = rest.find('#') {
        rest = &rest[at..];
        let length = entity_length(rest).unwrap_or(1);
        let code = &rest[..length];
        let name = code.get(1..length - 1).unwrap_or("");
        if is_hex_entity_name(name) {
            return Some(code);
        }
        rest = &rest[length..];
    }
    None
}

/// The offsets of the `;`s Mermaid 12.3.0's `/style.*:\S*#.*;/g` and `/classDef.*:\S*#.*;/g`
/// drop from `line`, in turn: each that matches drops the last `;` left.
pub(super) fn dropped_semicolons(line: &str) -> Vec<usize> {
    let mut gone = Vec::new();
    for word in ["style", "classDef"] {
        let mut left = line.rmatch_indices(';').map(|(at, _)| at);
        let Some(last) = left.find(|at| !gone.contains(at)) else {
            break;
        };
        let matched = line.find(word).is_some_and(|at| {
            let from = (at + word.len()).min(last);
            // `:\S*#` in one pass: a `#` after a `:` with no white space between.
            let mut colon = false;
            line[from..last].chars().any(|c| {
                #[cfg(test)]
                flowchart::count_scan_step();
                match c {
                    ':' => colon = true,
                    '#' => return colon,
                    c if c.is_whitespace() => colon = false,
                    _ => {}
                }
                false
            })
        });
        if matched {
            gone.push(last);
        }
    }
    gone
}

struct LineDrop {
    number: usize,
    start: usize,
    raw: String,
    dropped: std::cell::OnceCell<Vec<usize>>,
}

impl LineDrop {
    fn dropped(&self) -> &[usize] {
        self.dropped.get_or_init(|| dropped_semicolons(&self.raw))
    }
}

std::thread_local! {
    static CURRENT_LINE: std::cell::RefCell<Option<LineDrop>> = const { std::cell::RefCell::new(None) };
}

struct LineGuard(Option<LineDrop>);

impl Drop for LineGuard {
    fn drop(&mut self) {
        CURRENT_LINE.with(|cell| *cell.borrow_mut() = self.0.take());
    }
}

pub(super) fn visit_line<'a>(
    number: usize,
    text: &'a str,
    statement: &mut impl FnMut(usize, &'a str) -> Result<()>,
) -> Result<()> {
    let drop_ctx = text.contains(';').then(|| LineDrop {
        number,
        start: text.as_ptr().addr(),
        raw: text.to_owned(),
        dropped: std::cell::OnceCell::new(),
    });
    let prev = CURRENT_LINE.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), drop_ctx));
    let _guard = LineGuard(prev);
    statement(number, text)
}

fn decode_entities(text: &str) -> Result<String> {
    decode_codes(text, &['#'])
}

/// `text` with each code that starts with 1 of `marks` as its character.
fn decode_codes(text: &str, marks: &[char]) -> Result<String> {
    characters::drawn(&hold_codes(text, marks)?)
}

/// Held `text` with each code that starts with 1 of `marks` as its character, held too.
fn hold_codes(text: &str, marks: &[char]) -> Result<String> {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(marks) {
        decoded.push_str(&rest[..at]);
        rest = &rest[at..];
        let mut length = entity_length(rest).unwrap_or(1);
        let known = ENTITIES
            .iter()
            .find(|known| rest.get(1..length - 1) == Some(known.0));
        if rest.starts_with('&') && known.is_none() {
            length = 1;
        }
        let code = &rest[..length];
        let name = code.get(1..length - 1).unwrap_or("");
        let hexadecimal = is_hex_entity_name(name);
        let character = if name.is_empty() {
            None
        } else if hexadecimal {
            return Err(format!(
                "write {code} in decimal; Mermaid draws no hexadecimal code as its character"
            ));
        } else if name.bytes().all(|b| b.is_ascii_digit()) {
            let character = name.parse::<u32>().ok().and_then(char::from_u32);
            Some(character.ok_or_else(|| {
                format!("remove {code}, which names no character (Mermaid draws U+FFFD)")
            })?)
        } else {
            Some(known.map_or(char::REPLACEMENT_CHARACTER, |e| e.1))
        };
        match character {
            None => decoded.push_str(code),
            Some(character) if character != '\t' && characters::hold(&mut decoded, character) => {}
            Some(_) => {
                return Err(format!(
                    "{code} is not an entity for a printable ASCII character"
                ));
            }
        }
        rest = &rest[length..];
    }
    decoded.push_str(rest);
    Ok(decoded)
}

/// The lines of Mermaid text, each decoded.
fn text_lines(number: usize, text: &str) -> Result<Vec<String>> {
    linked_text_lines(number, text, &mut false)
}

/// The [`text_lines`] of a line of text that goes on over several. `link` is whether an `<a>` is
/// open.
fn linked_text_lines(number: usize, text: &str, link: &mut bool) -> Result<Vec<String>> {
    check_dropped_tags(number, text, text, false, *link)?;
    split_linked_breaks(number, text, false, link)?
        .iter()
        .map(|line| decode_unchecked(number, line.trim()))
        .collect()
}

/// The HTML tags but `<a>` that Mermaid 13 draws nothing for. A `<br>` is one when it is no line
/// break: `</br>` or `<br class=x>`.
const TAGS: [&str; 12] = [
    "b", "br", "del", "em", "i", "ins", "s", "strike", "strong", "sub", "sup", "u",
];

/// What follows the HTML tag at the start of `text` if Mermaid 13 draws nothing for it. `link` is
/// whether `<a>` tags are stripped (and whether one is open before it): when `None`, `<a>` stays text.
fn after_tag<'a>(text: &'a str, link: Option<&mut bool>) -> Option<&'a str> {
    let tag = text.strip_prefix('<')?;
    let name = tag.strip_prefix('/').unwrap_or(tag);
    let closes = name.len() < tag.len();
    let (name, rest) = name.split_at(name.find(|c: char| !c.is_ascii_alphabetic())?);
    let end = if !name.eq_ignore_ascii_case("a") {
        let end = rest.find(['<', '>'])?;
        let known = TAGS.iter().any(|tag| name.eq_ignore_ascii_case(tag));
        let inner = &rest[..end];
        let whole = matches!(inner, "" | "/") || inner.starts_with(char::is_whitespace);
        (known && whole).then_some(end)?
    } else {
        let open = *link.as_deref()?;
        if closes != open {
            return None;
        }
        if closes {
            rest.len() - rest.trim_start().len()
        } else {
            let end = unquoted_angle(rest)?;
            (end == 0 || rest.starts_with(char::is_whitespace)).then_some(end)?
        }
    };
    let after = rest[end..].strip_prefix('>')?;
    if let Some(open) = link {
        *open ^= name.eq_ignore_ascii_case("a");
    }
    Some(after)
}

/// Where the first `<` or `>` outside quotes is.
fn unquoted_angle(text: &str) -> Option<usize> {
    let mut quote = None;
    text.char_indices().find_map(|(at, c)| {
        match quote {
            None if matches!(c, '<' | '>') => return Some(at),
            None => quote = Some(c).filter(|c| matches!(c, '"' | '\'')),
            Some(mark) => quote = Some(mark).filter(|mark| *mark != c),
        }
        None
    })
}

enum TagPart<'a> {
    Text(&'a str),
    Tag(usize, &'a str),
}

/// Walk `rest` left-to-right, passing each HTML tag dropped by [`without_tags`] and every
/// intervening text slice to `visit`.
fn visit_tags<'a, E>(
    mut rest: &'a str,
    marks: bool,
    mut link: Option<&mut bool>,
    mut visit: impl FnMut(TagPart<'a>) -> std::result::Result<(), E>,
) -> std::result::Result<(), E> {
    let total = rest.len();
    while let Some(rel) = rest.find(|c| c == '<' || marks && matches!(c, '`' | '\\')) {
        let (before, after) = rest.split_at(rel);
        visit(TagPart::Text(before))?;
        if let Some(next) = after_tag(after, link.as_deref_mut()) {
            let start = total - after.len();
            visit(TagPart::Tag(start, &after[..after.len() - next.len()]))?;
            rest = next;
            continue;
        }
        let (kept, next) = match after.split_at(1) {
            ("`", code) => match code.find('`').filter(|end| *end > 0) {
                Some(end) => after.split_at(end + 2),
                None => after.split_at(1),
            },
            ("\\", mark) if mark.starts_with(['<', '`', '\\']) => after.split_at(2),
            pair => pair,
        };
        visit(TagPart::Text(kept))?;
        rest = next;
    }
    visit(TagPart::Text(rest))
}

/// Like [`hold_codes`], leaving HTML tags that [`without_tags`] drops untouched.
pub(super) fn hold_codes_outside_tags(
    text: &str,
    marks: &[char],
    md: bool,
    mut link: bool,
) -> Result<String> {
    let mut out = String::with_capacity(text.len());
    visit_tags::<String>(text, md, Some(&mut link), |part| {
        match part {
            TagPart::Text(chunk) => out.push_str(&hold_codes(chunk, marks)?),
            TagPart::Tag(_, tag) => out.push_str(tag),
        }
        Ok(())
    })?;
    Ok(out)
}

/// Whether byte `offset` in `text` lies inside an HTML tag that [`without_tags`] drops.
pub(super) fn in_dropped_tag(text: &str, offset: usize, marks: bool, mut link: bool) -> bool {
    visit_tags(text, marks, Some(&mut link), |part| match part {
        TagPart::Tag(start, tag) if (start..start + tag.len()).contains(&offset) => Err(()),
        _ => Ok(()),
    })
    .is_err()
}

/// Advance the open-`<a>` state `link` across `text`.
pub(super) fn advance_link(text: &str, marks: bool, link: &mut bool) {
    let _ = visit_tags::<std::convert::Infallible>(text, marks, Some(link), |_| Ok(()));
}

/// A line of Mermaid text with a [`characters::TAG`] for each HTML tag it draws nothing for. The
/// `<` of any other is kept from starting one later. `marks` is whether the text is Markdown, where
/// a tag in code or after a `\` is text. `link` is whether `<a>` tags are stripped (and whether
/// one is open).
fn without_tags(line: &str, marks: bool, link: Option<&mut bool>) -> String {
    let mut plain = String::with_capacity(line.len());
    let _ = visit_tags::<std::convert::Infallible>(line, marks, link, |part| {
        match part {
            TagPart::Text(chunk) => plain.push_str(&chunk.replace('<', "<\u{7f}")),
            TagPart::Tag(_, _) => plain.push(characters::TAG),
        }
        Ok(())
    });
    plain
}

/// The lines of Mermaid text between its HTML line-break tags (`<br\s*\/?>`, case-insensitive)
/// and at each written `\n` outside `$$` maths, each [`without_tags`], refusing more than
/// [`crate::MAX_HEIGHT`] breaks. `marks` is whether the text is Markdown.
pub(super) fn split_breaks(number: usize, text: &str, marks: bool) -> Result<Vec<String>> {
    split_breaks_with(number, text, marks, Some(&mut false))
}

/// [`split_breaks`] for a line of text that goes on over several. `link` is whether an `<a>` is
/// open.
fn split_linked_breaks(
    number: usize,
    text: &str,
    marks: bool,
    link: &mut bool,
) -> Result<Vec<String>> {
    split_breaks_with(number, text, marks, Some(link))
}

fn split_breaks_with(
    number: usize,
    text: &str,
    marks: bool,
    mut link: Option<&mut bool>,
) -> Result<Vec<String>> {
    let lower = text.to_ascii_lowercase();
    let mut lines = Vec::new();
    let mut at = 0;
    let tag = |tail: &str| {
        let tail = tail.strip_prefix("br")?.trim_start_matches([' ', '\t']);
        let tail = tail.strip_prefix('/').unwrap_or(tail).strip_prefix('>')?;
        Some(tail.len())
    };
    let maths: Vec<_> = text.match_indices("$$").map(|mark| mark.0).collect();
    let in_maths = |at| {
        let before = maths.binary_search(&at).unwrap_or_else(|next| next);
        before % 2 == 1 && before < maths.len()
    };
    for (start, mark) in lower.match_indices(['<', '\\']) {
        let after = if mark == "<" {
            tag(&lower[start + 1..])
        } else {
            let rest = text[start + 1..].strip_prefix('n');
            rest.filter(|_| !in_maths(start)).map(str::len)
        };
        if let Some(after) = after {
            if lines.len() == crate::MAX_HEIGHT {
                return Err(format!(
                    "Line {number}: the text needs more than {} rows",
                    crate::MAX_HEIGHT
                ));
            }
            lines.push(&text[at..start]);
            at = lower.len() - after;
        }
    }
    lines.push(&text[at..]);
    let lines = lines.into_iter();
    let mut lines = lines
        .map(|line| without_tags(line, marks, link.as_deref_mut()))
        .collect();
    keep_shown(&mut lines);
    Ok(lines)
}

/// Leave out each line that is only a picture, unless there is no other text.
fn keep_shown(lines: &mut Vec<String>) {
    let shown = |line: &str| {
        // A code that is refused is so when its line is read.
        let held = hold_codes(line, &['#', '&']).unwrap_or_else(|_| line.to_owned());
        characters::plain(held.trim())
    };
    let mut texts = lines.iter().filter_map(|line| shown(line));
    if texts.any(|text| !text.trim().is_empty()) {
        lines.retain(|line| shown(line).is_some());
    }
}

/// Whether a trimmed line is a Markdown code fence that may hold Mermaid text: ```` ``` ```` or
/// `~~~`, untagged or tagged `mermaid`.
fn fence(line: &str) -> bool {
    ["```", "~~~"].into_iter().any(|mark| {
        line.starts_with(mark)
            && matches!(line.trim_start_matches(&mark[..1]).trim(), "" | "mermaid")
    })
}

/// Whether a case-sensitive Mermaid grammar reads an accessibility label or a description block.
fn case_sensitive_accessibility(text: &str) -> Option<bool> {
    let (rest, describes) = match text.strip_prefix("accTitle") {
        Some(rest) => (rest, false),
        None => (text.strip_prefix("accDescr")?, true),
    };
    match rest.trim_start().bytes().next() {
        Some(b':') => Some(false),
        Some(b'{') if describes => Some(true),
        _ => None,
    }
}

/// Passes over `accTitle:` and `accDescr:` lines and `accDescr { .. }` blocks, which describe a
/// diagram to a screen reader and draw nothing.
#[derive(Default)]
struct Accessibility {
    /// The line of a block still open.
    block: Option<usize>,
    /// Whether an `accTitle:` or `accDescr:` ended its line. As in Mermaid, its text is then the
    /// next line with any.
    pending: bool,
}

impl Accessibility {
    /// What is left of `text`, a line from the start of a statement, after any block; `None`
    /// when the rest of the line is a title or description. `kind` is
    /// [`case_sensitive_accessibility`], or [`timeline::accessibility`] for a grammar that reads
    /// keywords in any case.
    fn strip<'a>(
        &mut self,
        number: usize,
        mut text: &'a str,
        kind: fn(&str) -> Option<bool>,
    ) -> Option<&'a str> {
        loop {
            text = text.trim_start();
            if self.block.is_none() {
                if std::mem::take(&mut self.pending) {
                    return None;
                }
                match kind(text) {
                    None => return Some(text),
                    Some(false) => {
                        self.pending = text.split_once(':').is_some_and(|t| t.1.trim().is_empty());
                        return None;
                    }
                    Some(true) => self.block = Some(number),
                }
            }
            let Some((_, rest)) = text.split_once('}') else {
                return Some("");
            };
            self.block = None;
            text = rest;
        }
    }

    fn finish(&self) -> Result<()> {
        self.block.map_or(Ok(()), |line| {
            Err(format!(
                "The accDescr block opened on line {line} is not closed"
            ))
        })
    }
}

/// Each line of Mermaid text with its number, inside one optional outer Markdown code fence
/// (```` ``` ```` or `~~~`, untagged or `mermaid`) that opens on the first line with text.
/// The diagram may open with YAML front matter, as [`front_matter::front_matter`] reads it; blank
/// lines before it are read past, as Mermaid's page loader trims them. Unused settings are read
/// past, as `%%{init}%%` directives are, whilst a valid top-level `title` is passed to the caller
/// and drawn above the diagram.
/// Lines are read one at a time, so no copy of a long input is made.
fn mermaid_lines<'a>(
    source: &'a str,
    mut statement: impl FnMut(usize, &'a str) -> Result<()>,
) -> Result<()> {
    for line in statement_lines(source)? {
        let (number, text) = line?;
        visit_line(number, text, &mut statement)?;
    }
    Ok(())
}

/// [`mermaid_lines`] with its directives left in, also giving `setting` each `key: value` line of front matter with its line
/// number, the keys it sits under and its own key, and the value unquoted.
fn mermaid_lines_with<'a>(
    source: &'a str,
    mut setting: impl FnMut(usize, &[&'a str], &'a str) -> Result<()>,
    mut statement: impl FnMut(usize, &'a str) -> Result<()>,
) -> Result<()> {
    for line in raw_lines(source, &mut setting)? {
        let (number, text) = line?;
        visit_line(number, text, &mut statement)?;
    }
    Ok(())
}

/// The lines [`mermaid_lines`] reads.
fn statement_lines(source: &str) -> Result<impl Iterator<Item = Result<Line<'_>>>> {
    let mut lines = raw_lines(source, &mut |_, _, _| Ok(()))?;
    let mut open = None;
    Ok(std::iter::from_fn(move || match lines.next() {
        Some(Ok((number, text))) => Some(Ok((number, past_directives(number, text, &mut open)))),
        None => open.take().map(|line| Err(unclosed_directive(line))),
        error => error,
    }))
}

/// What follows any `%%{ .. }%%` directives at the start of `line`. `open` holds the line of 1
/// that runs over several lines.
fn past_directives<'a>(number: usize, mut line: &'a str, open: &mut Option<usize>) -> &'a str {
    while open.is_some() || line.trim_start().starts_with("%%{") {
        let Some((_, rest)) = line.split_once("}%%") else {
            open.get_or_insert(number);
            return "";
        };
        *open = None;
        line = rest;
    }
    line
}

fn unclosed_directive(line: usize) -> String {
    format!("Line {line}: unclosed directive `%%{{`")
}

/// The lines [`mermaid_lines_with`] reads, ending in an error if their code block does not close
/// or has text after it.
fn raw_lines<'a, S: FnMut(usize, &[&'a str], &'a str) -> Result<()>>(
    source: &'a str,
    setting: &mut S,
) -> Result<impl Iterator<Item = Result<Line<'a>>> + use<'a, S>> {
    let (mut lines, mut block) = front_lines(source, setting)?;
    Ok(std::iter::from_fn(move || {
        let Some((opened, mark)) = block else {
            return lines.next().map(Ok);
        };
        let Some((number, text)) = lines.next() else {
            block = None;
            return Some(Err(format!(
                "The code block opened on line {opened} is not closed"
            )));
        };
        let trimmed = text.trim();
        if !trimmed.starts_with(mark) || trimmed.bytes().any(|b| b != mark.as_bytes()[0]) {
            return Some(Ok((number, text)));
        }
        block = None;
        let after = lines.find(|(_, text)| !text.trim().is_empty());
        after.map(|(number, _)| Err(format!("Line {number}: text after the code block")))
    }))
}

/// The lines after any front matter, and the line and mark of the code fence they are in, if any.
fn front_lines<'a, S: FnMut(usize, &[&'a str], &'a str) -> Result<()>>(
    source: &'a str,
    setting: &mut S,
) -> Result<(
    std::iter::Peekable<impl Iterator<Item = Line<'a>> + use<'a, S>>,
    Option<Line<'static>>,
)> {
    let mut lines = numbered_lines(source).peekable();
    // The first line with text may open one outer Markdown code fence, and the first line with
    // text after it (or the first line with text when there is none) may open front matter.
    skip_blank(&mut lines);
    let mut opened = None;
    if let Some(&(number, text)) = lines.peek() {
        let trimmed = text.trim();
        if let Some(mark) = ["```", "~~~"].into_iter().find(|f| trimmed.starts_with(f)) {
            if !fence(trimmed) {
                return Err(format!("Line {number}: only a mermaid code block is read"));
            }
            opened = Some((number, mark));
            lines.next();
            skip_blank(&mut lines);
        }
    }
    if let Some((number, indent)) = lines
        .peek()
        .and_then(|&(number, text)| Some((number, front_matter::front_matter_indent(text)?)))
    {
        lines.next();
        front_matter::front_matter(number, indent, &mut lines, setting)?;
    }
    Ok((lines, opened))
}

/// Each line with its number. Lines end in `\n`, `\r\n` or a lone `\r`, as Mermaid's
/// `cleanupText` makes each `\n`.
fn numbered_lines(source: &str) -> impl Iterator<Item = (usize, &str)> + Clone {
    source
        .split('\n')
        .flat_map(|line| line.strip_suffix('\r').unwrap_or(line).split('\r'))
        .enumerate()
        .map(|(index, line)| (index + 1, line))
}

/// Read past blank lines.
fn skip_blank<'a>(lines: &mut std::iter::Peekable<impl Iterator<Item = (usize, &'a str)>>) {
    while lines.next_if(|line| line.1.trim().is_empty()).is_some() {}
}

fn join(existing: u8, stroke: u8) -> u8 {
    match (existing, stroke) {
        (b'|' | b'+' | b'^' | b'v', b'-') | (b'-' | b'+' | b'<' | b'>', b'|') => b'+',
        _ => stroke,
    }
}
fn coordinates(points: [(i32, i32); 2]) -> Result<()> {
    if points
        .iter()
        .flat_map(|(x, y)| [x, y])
        .any(|v| !(-4096..=4096).contains(v))
    {
        return Err("Diagram coordinates must be within -4096..=4096".into());
    }
    Ok(())
}

impl Canvas {
    fn stroke(&mut self, x: i32, y: i32, value: u8) -> Result<()> {
        match self.get(x, y) {
            Some(existing) => self.set(x, y, join(existing, value)),
            None => Ok(()),
        }
    }
    /// Draw a straight horizontal or vertical run of `-` or `|`, joining crossings.
    fn run(&mut self, a: (i32, i32), b: (i32, i32)) -> Result<()> {
        if a.1 == b.1 {
            for x in a.0.min(b.0)..=a.0.max(b.0) {
                self.stroke(x, a.1, b'-')?;
            }
        } else {
            for y in a.1.min(b.1)..=a.1.max(b.1) {
                self.stroke(a.0, y, b'|')?;
            }
        }
        Ok(())
    }
    /// Draw a box with `+` corners between two opposite corner cells, with `label` centred
    /// on its middle interior row. A label wider than the interior is clipped.
    pub fn diagram_box(&mut self, a: (i32, i32), b: (i32, i32), label: &str) -> Result<()> {
        coordinates([a, b])?;
        printable(label.as_bytes())?;
        let (x, y, width, height) = bounds(a, b);
        let (right, bottom) = (x + width as i32 - 1, y + height as i32 - 1);
        for (from, to) in [
            ((x, y), (right, y)),
            ((x, bottom), (right, bottom)),
            ((x, y), (x, bottom)),
            ((right, y), (right, bottom)),
        ] {
            self.run(from, to)?;
        }
        for (cx, cy) in [(x, y), (right, y), (x, bottom), (right, bottom)] {
            self.set(cx, cy, b'+')?;
        }
        if width > 2 && height > 2 {
            let label = &label[..label.len().min(width - 2)];
            let column = x + 1 + ((width - 2 - label.len()) / 2) as i32;
            self.text(column, y + (height as i32 - 1) / 2, label)?;
        }
        Ok(())
    }
    /// Draw an orthogonal connector from `start` to `end`: along the longer axis first, then
    /// one `+` elbow. A single cell is `+`. With `arrow`, the end cell becomes `>`, `<`, `^` or
    /// `v` in the final direction of travel; an end on an existing `-`, `|` or `+` keeps that
    /// cell and the arrowhead stops just before it.
    pub fn connector(&mut self, start: (i32, i32), end: (i32, i32), arrow: bool) -> Result<()> {
        coordinates([start, end])?;
        let landing = self.get(end.0, end.1);
        let elbow = if start.0.abs_diff(end.0) >= start.1.abs_diff(end.1) {
            (end.0, start.1)
        } else {
            (start.0, end.1)
        };
        if start == end {
            return self.stroke(start.0, start.1, b'+');
        }
        self.run(start, elbow)?;
        if elbow != end {
            self.run(elbow, end)?;
        }
        if arrow {
            let from = if elbow == end { start } else { elbow };
            let step = ((end.0 - from.0).signum(), (end.1 - from.1).signum());
            let head = match step {
                (1, _) => b'>',
                (-1, _) => b'<',
                (_, 1) => b'v',
                _ => b'^',
            };
            let mut tip = end;
            if let Some(cell @ (b'-' | b'|' | b'+')) = landing {
                self.set(end.0, end.1, cell)?;
                // Back off past any junctions; with no plain cell left, draw no arrowhead.
                let plain = if step.0 == 0 { b'|' } else { b'-' };
                tip = (end.0 - step.0, end.1 - step.1);
                while self.get(tip.0, tip.1) != Some(plain) {
                    if tip == from {
                        return Ok(());
                    }
                    tip = (tip.0 - step.0, tip.1 - step.1);
                }
            }
            self.set(tip.0, tip.1, head)?;
        }
        Ok(())
    }
}

/// Where [`table`] draws rules inside its border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "cli", derive(clap::ValueEnum))]
pub enum TableRules {
    /// A rule under the first row, when there is more than one row.
    #[cfg_attr(feature = "cli", value(help = None::<&str>))]
    Header,
    /// A rule between every pair of rows.
    #[cfg_attr(feature = "cli", value(help = None::<&str>))]
    Every,
    /// No rules between rows.
    #[cfg_attr(feature = "cli", value(help = None::<&str>))]
    None,
}

/// The lines of `text` that hold more than spaces, with CRLF read as LF, and their line numbers.
fn content_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_inclusive('\n')
        .map(|line| {
            line.strip_suffix('\n')
                .map_or(line, |line| line.strip_suffix('\r').unwrap_or(line))
        })
        .enumerate()
        .filter(|(_, line)| !line.trim_matches(' ').is_empty())
        .map(|(index, line)| (index + 1, line))
}

/// Lay out `text` as a table: each line that holds more than spaces is a row, split into
/// cells at `separator` (a tab or a printable ASCII character; quotes are not interpreted).
/// Cells lose their outer spaces, short rows get empty cells, and each column is as wide as
/// its widest cell, with a space either side.
///
/// ```
/// use apollinaire_ascii::diagram::{TableRules, table};
/// let drops = table("Item,Qty\nLobster,28", b',', TableRules::Header)?;
/// assert_eq!(
///     drops.text(),
///     "+---------+-----+\n| Item    | Qty |\n+---------+-----+\n| Lobster | 28  |\n+---------+-----+"
/// );
/// # Ok::<(), String>(())
/// ```
pub fn table(text: &str, separator: u8, rules: TableRules) -> Result<crate::Frame> {
    if separator != b'\t' {
        printable(&[separator]).map_err(|_| "The separator must be a tab or printable ASCII")?;
    }
    let mut rows: Vec<Vec<&str>> = Vec::new();
    for (number, line) in content_lines(text) {
        if let Some((index, byte)) = line
            .bytes()
            .enumerate()
            .find(|(_, b)| *b != separator && !(32..=126).contains(b))
        {
            return Err(format!(
                "Line {number}: byte {} is 0x{byte:02x}, not printable ASCII",
                index + 1
            ));
        }
        rows.push(
            line.split(char::from(separator))
                .map(|cell| cell.trim_matches(' '))
                .collect(),
        );
    }
    if rows.is_empty() {
        return Err("A table needs at least one row of text".into());
    }
    let mut widths = vec![0; rows.iter().map(Vec::len).max().unwrap_or(0)];
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.len());
        }
    }
    // Each column takes its cell, a space either side and a bar, after the first bar.
    if widths.iter().map(|width| width + 3).sum::<usize>() + 1 > crate::MAX_WIDTH {
        return Err(format!(
            "The table is wider than {} columns",
            crate::MAX_WIDTH
        ));
    }
    let height = match rules {
        TableRules::Every => 2 * rows.len() + 1,
        TableRules::Header => rows.len() + 3,
        TableRules::None => rows.len() + 2,
    };
    if height > crate::MAX_HEIGHT {
        return Err(format!(
            "The table is taller than {} rows",
            crate::MAX_HEIGHT
        ));
    }
    let mut rule = String::from("+");
    for width in &widths {
        rule.push_str(&"-".repeat(width + 2));
        rule.push('+');
    }
    let mut lines = vec![rule.clone()];
    for (index, row) in rows.iter().enumerate() {
        let mut line = String::from("|");
        for (column, width) in widths.iter().enumerate() {
            let cell = row.get(column).copied().unwrap_or_default();
            line.push_str(&format!(" {cell:width$} |"));
        }
        lines.push(line);
        let last = index + 1 == rows.len();
        if !last && (rules == TableRules::Every || (rules == TableRules::Header && index == 0)) {
            lines.push(rule.clone());
        }
    }
    lines.push(rule);
    crate::Frame::from_text(&lines.join("\n"))
}

/// Draw an outline as a tree, branching as `tree --charset=ascii` does. Each line that holds
/// more than spaces is a node, and its leading spaces give its depth: a line indented further
/// than the one before is its child, and a line indented less returns to the earlier line
/// with the same indentation. Lines at the outermost indentation are roots.
///
/// ```
/// use apollinaire_ascii::diagram::tree;
/// let map = tree("Misthalin\n  Varrock\n  Lumbridge")?;
/// assert_eq!(map.text(), "Misthalin    \n|-- Varrock  \n`-- Lumbridge");
/// # Ok::<(), String>(())
/// ```
pub fn tree(outline: &str) -> Result<crate::Frame> {
    // The indentation of each open level, outermost first.
    let mut levels: Vec<usize> = Vec::new();
    let mut nodes: Vec<(usize, &str)> = Vec::new();
    for (number, line) in content_lines(outline) {
        let label = line.trim_start_matches(' ');
        if label.starts_with('\t') {
            return Err(format!("Line {number}: indent with spaces, not tabs"));
        }
        if nodes.len() == crate::MAX_HEIGHT {
            return Err(format!("A tree has at most {} lines", crate::MAX_HEIGHT));
        }
        let indent = line.len() - label.len();
        let mut returned = false;
        while levels.last().is_some_and(|open| *open > indent) {
            levels.pop();
            returned = true;
        }
        match levels.last() {
            Some(open) if *open == indent => {
                levels.pop();
            }
            _ if returned => {
                return Err(format!(
                    "Line {number}: its indentation matches no outer line"
                ));
            }
            _ => {}
        }
        nodes.push((levels.len(), label));
        levels.push(indent);
    }
    if nodes.is_empty() {
        return Err("A tree needs at least one line of text".into());
    }
    let depths: Vec<usize> = nodes.iter().map(|node| node.0).collect();
    let rows: Vec<String> = branches(&depths)
        .into_iter()
        .zip(&nodes)
        .map(|((branch, _), &(_, label))| branch + label)
        .collect();
    crate::Frame::from_text_padded(&rows.join("\n"))
}

/// For nodes listed parent first, each at most one level deeper than the node before, the
/// branch drawn before each node's text as `tree --charset=ascii` draws it, and the prefix for
/// a further line of the same text.
fn branches(depths: &[usize]) -> Vec<(String, String)> {
    // From the last node back, `later[d]` says whether a node at depth d follows before any
    // shallower node, so the branch at that depth carries on below.
    let mut later: Vec<bool> = Vec::new();
    let mut prefixes = Vec::with_capacity(depths.len());
    for &depth in depths.iter().rev() {
        later.resize(depth + 1, false);
        let (mut branch, mut further) = (String::new(), String::new());
        for (level, &continues) in later.iter().enumerate().skip(1) {
            branch.push_str(match (level == depth, continues) {
                (false, true) => "|   ",
                (false, false) => "    ",
                (true, true) => "|-- ",
                (true, false) => "`-- ",
            });
            further.push_str(if continues { "|   " } else { "    " });
        }
        prefixes.push((branch, further));
        later[depth] = true;
    }
    prefixes.reverse();
    prefixes
}

#[cfg(test)]
fn assert_grammar_fixture(fixture: &str, count: usize, structure: impl Fn(&str) -> String) {
    let mut checked = 0;
    for block in fixture.split("@@@@ source\n").skip(1) {
        let (source, expected) = block.split_once("@@@@ expected\n").unwrap();
        let source = source.replace("\\r\n", "\r\n");
        // Mermaid's parser leaves HTML names to its renderer.
        let expected: Vec<_> = expected
            .split('\n')
            .map(|line| decode_name(1, line))
            .collect();
        let expected = expected.into_iter().collect::<Result<Vec<_>>>().unwrap();
        assert_eq!(structure(&source), expected.join("\n"), "{source}");
        checked += 1;
    }
    assert_eq!(checked, count);
}

#[cfg(test)]
mod streaming_and_chart_tests {
    use super::*;

    #[test]
    fn a_statement_after_a_diagram_type_stands_apart_from_it() {
        for (line, after) in [
            ("pied", None),
            ("pie", Some("")),
            ("pie; title A", Some("title A")),
            ("pie%% title A", Some("")),
        ] {
            assert_eq!(after_kind(line, "pie"), after, "{line}");
        }
    }

    #[test]
    fn mermaid_dispatches_quadrant_and_xychart() {
        let q = mermaid("quadrantChart\n  title Demo\n  Item A: [0.2, 0.8]").unwrap();
        assert!(q.text().contains("Demo"));
        assert!(q.text().contains("Item A"));

        let xy = mermaid("xychart-beta\n  x-axis [A, B]\n  bar [10, 20]").unwrap();
        assert!(xy.text().contains("A |"));
        assert!(xy.text().contains('#'));
    }

    #[test]
    fn mermaid_best_effort_renders_streaming_prefix_with_structured_warning() {
        let valid = mermaid_best_effort("graph LR\n  A --> B", None).unwrap();
        assert!(valid.warnings.is_empty());
        assert_eq!(valid.truncated_from_line, None);
        assert!(valid.frame.text().contains("A"));

        let partial = "graph LR\n  A[Start] --> B[Next]\n  B --> C[unterminated";
        let res = mermaid_best_effort(partial, None).unwrap();
        assert_eq!(res.truncated_from_line, Some(3));
        assert_eq!(res.warnings.len(), 1);
        assert_eq!(res.warnings[0].line, 3);
        assert!(res.frame.text().contains("Start"));
        assert!(res.frame.text().contains("Next"));

        // Fenced streaming inputs (both backtick and tilde fences) auto-close when trimmed.
        let fenced_bt = "```mermaid\ngraph LR\n  A --> B\n  C --> D[unterminated";
        assert!(mermaid_best_effort(fenced_bt, None).is_ok());
        let fenced_tilde = "~~~mermaid\ngraph LR\n  A --> B\n  C --> D[unterminated";
        assert!(mermaid_best_effort(fenced_tilde, None).is_ok());
        // Unrecoverable input hits keep == 0 and returns Err.
        // A cut inside a long subgraph goes back to before it.
        let links = "  A --> B\n".repeat(70);
        let long =
            format!("graph TD\nX --> Y\nsubgraph one\nsubgraph two\n{links}  B[bad\nend\nend");
        let res = mermaid_best_effort(&long, None).unwrap();
        assert_eq!(res.truncated_from_line, Some(3));
        assert_eq!(
            res.warnings[0].message,
            "Line 75: the shape at column 4 is not closed"
        );
        assert_eq!(res.frame, mermaid("graph TD\nX --> Y").unwrap());

        assert!(mermaid_best_effort("not-a-diagram\n", None).is_err());
        assert!(mermaid_best_effort("graph LR\n  bad --> [\n  also --> [", None).is_err());

        // A first trimmed candidate exceeding the 2 MiB cumulative byte budget is not reparsed.
        let mut huge = String::from("graph LR\n  A --> B\n");
        let pad = format!("  %% {}\n", "x".repeat(1000));
        while huge.len() <= 2 * 1024 * 1024 + 4096 {
            huge.push_str(&pad);
        }
        huge.push_str("  C --> D[unterminated");
        assert!(mermaid_best_effort(&huge, None).is_err());
    }

    #[test]
    fn line_guard_restores_context_and_decode_span_checks_bounds() {
        let buf = String::from("  style x:#59;extra");
        let line = &buf[2..14];
        visit_line(2, line, &mut |number, text| {
            // Subslice of `line` triggers dropped-semicolon refusal.
            assert!(decode_span(number, text, text).is_err());
            // Slice starting before `line` (ptr < ctx.start) is outside `line`.
            assert_eq!(
                decode_span(number, &buf[..14], &buf[..14]).unwrap(),
                "  style x:;"
            );
            // Slice extending past `line` (source.len() > ctx.raw.len() - base) is outside `line`.
            assert_eq!(
                decode_span(number, &buf[2..], &buf[2..]).unwrap(),
                "style x:;extra"
            );
            // Slice starting past `line` (base > ctx.raw.len()) is outside `line`.
            assert_eq!(decode_span(number, &buf[15..], &buf[15..]).unwrap(), "xtra");
            Ok(())
        })
        .unwrap();
        // After `visit_line` drops `LineGuard`, `CURRENT_LINE` is cleared.
        assert_eq!(decode_span(2, line, line).unwrap(), "style x:;");
    }

    #[test]
    fn source_len_resets_after_held_and_in_dropped_tag_handles_boundaries() {
        assert_eq!(characters::source_len("abc"), 3);
        let inside = characters::held("Caf\u{e9}", |encoded| {
            assert!(encoded.len() > 5);
            Ok(characters::source_len(encoded))
        })
        .unwrap();
        assert_eq!(inside, 5);
        assert_eq!(characters::source_len("abc"), 3);

        let _ = characters::held("Caf\u{e9}", |_| Err::<(), String>("boom".into()));
        assert_eq!(characters::source_len("ab"), 2);

        // `held` encodes up to and including `MAX_INPUT_BYTES` and skips encoding only above it.
        let mut at_limit = "a".repeat(crate::MAX_INPUT_BYTES - 2);
        at_limit.push('\u{e9}');
        assert_eq!(at_limit.len(), crate::MAX_INPUT_BYTES);
        let encoded_len = characters::held(&at_limit, |s| Ok(s.len())).unwrap();
        assert!(encoded_len > crate::MAX_INPUT_BYTES);
        at_limit.push('a');
        let skipped_len = characters::held(&at_limit, |s| Ok(s.len())).unwrap();
        assert_eq!(skipped_len, crate::MAX_INPUT_BYTES + 1);

        let tagged = "xx<b style='color:#fff;'>;</b>";
        // `;` inside the tag (`offset = 22`) and closing `>` (`offset = 24`) are skipped;
        // `;` right after `>` (`offset = 25`) and leading `xx` (`0..=1`) are not.
        assert!(!in_dropped_tag(tagged, 0, false, false));
        assert!(!in_dropped_tag(tagged, 1, false, false));
        assert!(in_dropped_tag(tagged, 2, false, false));
        assert!(in_dropped_tag(tagged, 22, false, false));
        assert!(in_dropped_tag(tagged, 24, false, false));
        assert!(!in_dropped_tag(tagged, 25, false, false));
        assert!(in_dropped_tag("<a style='color:#fff;'>", 20, false, false));
        assert!(!in_dropped_tag("<a style='color:#fff;'>", 20, false, true));
    }
}
