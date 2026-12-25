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
mod class;
mod cli_api;
mod cynefin;
mod er;
mod eventmodeling;
mod flowchart;
mod gantt;
mod git_graph;
mod graph;
mod grid;
mod info;
mod ishikawa;
mod journey;
mod kanban;
mod lane_syntax;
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
/// `block` (or `block-beta`), `architecture-beta`, `quadrantChart`, `xychart-beta` (or `xychart`),
/// `kanban`, `treemap-beta` (or `treemap`), `packet-beta` (or `packet`), `treeView-beta` (or
/// `treeView`), `sankey-beta` (or `sankey`), `info`, `radar-beta` (or `radar`),
/// `requirementDiagram`, `ishikawa-beta` (or `ishikawa`), `venn-beta` (or `venn`),
/// `cynefin-beta` (or `cynefin`), `wardley-beta` (or `wardley`), `C4Context` (`C4Container`,
/// `C4Component`, `C4Dynamic`, `C4Deployment`), `usecase-beta` (or `usecase`), `eventmodeling`,
/// `swimlane-beta` (or `swimlane`), `agentflow` (or `agentflow-beta`), `railroad-beta`
/// (`railroad-ebnf-beta`, `railroad-abnf-beta`, `railroad-peg-beta`, `railroad`) or `zenuml`.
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
/// then trims trailing incomplete lines (up to 256 steps) until the longest valid prefix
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
            for attempt in 0..MAX_ATTEMPTS {
                let keep = start_keep.saturating_sub(attempt);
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
                if let Ok(frame) = mermaid_fitted(&candidate, max_width) {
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
        if source.len() > self.max_bytes {
            return Err(format!(
                "The diagram is {} bytes, over the budget of {} bytes",
                source.len(),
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
            (None, '\'') if raw[..i].ends_with(char::is_alphanumeric) => {}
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
    push_wrapped(&mut lines, title, cap);
    lines.extend(frame.text().lines().map(str::to_string));
    lines_to_frame(lines, max_width, kind)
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
    if source.len() > crate::MAX_INPUT_BYTES {
        return Err(format!("The {kind} exceeds the 16 MiB input limit"));
    }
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
        if handle_block_or_acc(trimmed, number, started, &mut in_block, &mut block_line) {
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
        on_body(number, indent, trimmed)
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

/// Each Mermaid diagram family [`mermaid`] reads: its name, a stable lowercase identifier that is
/// its Mermaid keyword without a suffix, the first words that select it and its renderer. Text
/// whose first word is none of these is read as a timeline if it is a timeline header, refused if
/// that word is only ASCII letters, digits and hyphens, and otherwise read as a flowchart.
#[rustfmt::skip]
const FAMILIES: &[(&str, &[&str], Render)] = &[
    ("flowchart", &["flowchart", "graph"], flowchart::flowchart_fitted),
    ("sequence", &["sequenceDiagram"], sequence::sequence_fitted),
    ("state", &["stateDiagram-v2", "stateDiagram"], state::state_diagram_fitted),
    ("class", &["classDiagram"], class::class_diagram_fitted),
    ("er", &["erDiagram"], er::er_diagram_fitted),
    ("gantt", &["gantt"], gantt::gantt_fitted),
    ("pie", &["pie"], pie::pie_fitted),
    ("gitgraph", &["gitGraph", "gitGraph:"], git_graph::git_graph_fitted),
    ("timeline", &["timeline"], timeline::timeline_fitted),
    ("journey", &["journey"], journey::journey_fitted),
    ("mindmap", &["mindmap"], mindmap::mindmap_fitted),
    ("block", &["block", "block-beta"], block::block_fitted),
    ("architecture", &["architecture-beta"], architecture::architecture_fitted),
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
    ("railroad", &["railroad-beta", "railroad-ebnf-beta", "railroad-abnf-beta", "railroad-peg-beta", "railroad"], railroad::railroad_fitted),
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

pub(crate) fn mermaid_fitted(source: &str, max_width: Option<usize>) -> Result<crate::Frame> {
    if let Some(limit) = max_width {
        graph::check_max_width(limit)?;
    }
    // A bad byte, unclosed front matter or a code fence that is unclosed, tagged otherwise or
    // followed by text is reported before the diagram type. The type is read from the first
    // statement; one that is a timeline comment defers to the next statement that is not.
    let (mut first, mut after_comment, mut directive_line) = (None, None, None::<usize>);
    mermaid_lines(source, |number, text| {
        let mut line = text.trim();
        loop {
            if directive_line.is_some() {
                if let Some(end) = line.find("}%%") {
                    line = line[end + 3..].trim();
                    directive_line = None;
                    continue;
                }
                return Ok(());
            }
            if line.starts_with("%%{") {
                if let Some(end) = line[3..].find("}%%") {
                    line = line[end + 6..].trim();
                    continue;
                }
                directive_line = Some(number);
                return Ok(());
            }
            break;
        }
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
    })?;
    if let Some(open) = directive_line {
        return Err(format!("Line {open}: unclosed directive `%%{{`"));
    }
    let Some((number, line)) = first else {
        return Err(format!("The text is empty: {KINDS}"));
    };
    if timeline::comment(line) && after_comment.is_some_and(timeline::header) {
        return timeline::timeline_fitted(source, max_width);
    }
    let word = line.split([' ', '\t', ';']).next().unwrap_or_default();
    if let Some((_, _, render)) = FAMILIES.iter().find(|(_, words, _)| words.contains(&word)) {
        return render(source, max_width);
    }
    if timeline::header(line) {
        return timeline::timeline_fitted(source, max_width);
    }
    // Another diagram type is named as such; anything else gets the flowchart's own error.
    if word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err(format!("Line {number}: {KINDS}"));
    }
    flowchart::flowchart_fitted(source, max_width)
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

/// The HTML character names for printable ASCII characters, which Mermaid text may write as
/// `#name;`; the no-break space is drawn as a plain space.
const ENTITIES: &[(&str, char)] = &[
    ("excl", '!'),
    ("quot", '"'),
    ("QUOT", '"'),
    ("num", '#'),
    ("dollar", '$'),
    ("percnt", '%'),
    ("amp", '&'),
    ("AMP", '&'),
    ("apos", '\''),
    ("lpar", '('),
    ("rpar", ')'),
    ("ast", '*'),
    ("midast", '*'),
    ("plus", '+'),
    ("comma", ','),
    ("period", '.'),
    ("sol", '/'),
    ("colon", ':'),
    ("semi", ';'),
    ("lt", '<'),
    ("LT", '<'),
    ("equals", '='),
    ("gt", '>'),
    ("GT", '>'),
    ("quest", '?'),
    ("commat", '@'),
    ("lsqb", '['),
    ("lbrack", '['),
    ("bsol", '\\'),
    ("rsqb", ']'),
    ("rbrack", ']'),
    ("Hat", '^'),
    ("lowbar", '_'),
    ("UnderBar", '_'),
    ("grave", '`'),
    ("DiacriticalGrave", '`'),
    ("lcub", '{'),
    ("lbrace", '{'),
    ("verbar", '|'),
    ("vert", '|'),
    ("VerticalLine", '|'),
    ("rcub", '}'),
    ("rbrace", '}'),
    ("nbsp", ' '),
    ("NonBreakingSpace", ' '),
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
/// as are a code for a character outside printable ASCII and a name this does not know: the
/// drawing is ASCII, one column a character.
/// Strip optional surrounding single or double quotes, trim, and decode Mermaid entities.
pub(super) fn clean_quoted(number: usize, raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| {
            trimmed
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
        })
        .unwrap_or(trimmed);
    decode(number, unquoted)
}

fn decode(number: usize, text: &str) -> Result<String> {
    decode_entities(text).map_err(|error| format!("Line {number}: {error}"))
}

fn decode_entities(text: &str) -> Result<String> {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('#') {
        decoded.push_str(&rest[..at]);
        rest = &rest[at..];
        let length = entity_length(rest).unwrap_or(1);
        let code = &rest[..length];
        let name = code.get(1..length - 1).unwrap_or("");
        let hexadecimal = name.len() > 1
            && name.starts_with(['x', 'X'])
            && name[1..].bytes().all(|b| b.is_ascii_hexdigit());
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
            let known = ENTITIES.iter().find(|e| e.0 == name);
            Some(known.map_or(char::REPLACEMENT_CHARACTER, |e| e.1))
        };
        match character {
            None => decoded.push_str(code),
            Some(character @ ' '..='~') => decoded.push(character),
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

/// Split Mermaid text at HTML line-break tags (`<\/?br\s*\/?>`, case-insensitive), matching
/// Mermaid's `lineBreakRegex`, refusing more than [`crate::MAX_HEIGHT`] breaks.
pub(super) fn split_breaks(number: usize, text: &str) -> Result<Vec<&str>> {
    let lower = text.to_ascii_lowercase();
    let mut lines = Vec::new();
    let mut at = 0;
    for (start, _) in lower.match_indices('<') {
        let tail = &lower[start + 1..];
        let Some(tail) = tail.strip_prefix('/').unwrap_or(tail).strip_prefix("br") else {
            continue;
        };
        let tail = tail.trim_start_matches([' ', '\t']);
        let tail = tail.strip_prefix('/').unwrap_or(tail);
        if let Some(rest) = tail.strip_prefix('>') {
            if lines.len() == crate::MAX_HEIGHT {
                return Err(format!(
                    "Line {number}: the node's text needs more than {} rows",
                    crate::MAX_HEIGHT
                ));
            }
            lines.push(&text[at..start]);
            at = lower.len() - rest.len();
        }
    }
    lines.push(&text[at..]);
    Ok(lines)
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

/// Each line of Mermaid text with its number, inside one optional outer Markdown code fence
/// (```` ``` ```` or `~~~`, untagged or `mermaid`) that opens on the first line with text.
/// The diagram may open with YAML front matter, as [`front_matter`] reads it; blank lines before
/// it are read past, as Mermaid's page loader trims them. Nothing in it is drawn, so its settings
/// are read past, as `%%{init}%%` directives are, and a `title` there is refused.
/// A byte outside printable ASCII, other than a tab, is refused with its line and column, except
/// in front matter. Lines are read one at a time, so no copy of a long input is made.
fn mermaid_lines<'a>(
    source: &'a str,
    statement: impl FnMut(usize, &'a str) -> Result<()>,
) -> Result<()> {
    mermaid_lines_with(source, |_, _, _| Ok(()), statement)
}

/// [`mermaid_lines`], also giving `setting` each `key: value` line of front matter with its line
/// number, the keys it sits under and its own key, and the value unquoted.
fn mermaid_lines_with<'a>(
    source: &'a str,
    mut setting: impl FnMut(usize, &[&'a str], &'a str) -> Result<()>,
    mut statement: impl FnMut(usize, &'a str) -> Result<()>,
) -> Result<()> {
    let mut raw = numbered_lines(source).peekable();
    // The first line with text may open one outer Markdown code fence, and the first line with
    // text after it (or the first line with text when there is none) may open front matter.
    skip_blank(&mut raw)?;
    let mut opened = None;
    if let Some(&(number, text)) = raw.peek() {
        let trimmed = text.trim();
        if let Some(mark) = ["```", "~~~"].into_iter().find(|f| trimmed.starts_with(f)) {
            ascii_line(number, text)?;
            if !fence(trimmed) {
                return Err(format!("Line {number}: only a mermaid code block is read"));
            }
            opened = Some((mark, number));
            raw.next();
            skip_blank(&mut raw)?;
        }
    }
    if let Some((number, indent)) = raw
        .peek()
        .and_then(|&(number, text)| Some((number, front_matter_indent(text)?)))
    {
        raw.next();
        front_matter(number, indent, &mut raw, &mut setting)?;
    }
    let mut lines = raw.map(|(number, text)| ascii_line(number, text));
    let Some((mark, opened)) = opened else {
        for line in lines {
            let (number, text) = line?;
            statement(number, text)?;
        }
        return Ok(());
    };
    for line in lines.by_ref() {
        let (number, text) = line?;
        let trimmed = text.trim();
        if trimmed.starts_with(mark) && trimmed.bytes().all(|b| b == mark.as_bytes()[0]) {
            for line in lines {
                let (number, text) = line?;
                if !text.trim().is_empty() {
                    return Err(format!("Line {number}: text after the code block"));
                }
            }
            return Ok(());
        }
        statement(number, text)?;
    }
    Err(format!(
        "The code block opened on line {opened} is not closed"
    ))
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

/// A line, refused with its line and column when it holds a byte outside printable ASCII other
/// than a tab.
fn ascii_line(number: usize, line: &str) -> Result<(usize, &str)> {
    match line
        .bytes()
        .enumerate()
        .find(|(_, b)| *b != b'\t' && !(32..=126).contains(b))
    {
        Some((column, byte)) => Err(format!(
            "Line {number}: byte {} is 0x{byte:02x}, not printable ASCII",
            column + 1
        )),
        None => Ok((number, line)),
    }
}

/// Read past blank lines, each still checked for bytes outside printable ASCII.
fn skip_blank<'a>(
    lines: &mut std::iter::Peekable<impl Iterator<Item = (usize, &'a str)>>,
) -> Result<()> {
    while let Some(&(number, text)) = lines.peek() {
        if !text.trim().is_empty() {
            break;
        }
        ascii_line(number, text)?;
        lines.next();
    }
    Ok(())
}

/// The indent of a line that opens front matter (`---` after spaces or tabs, then only
/// whitespace), or `None`.
fn front_matter_indent(line: &str) -> Option<&str> {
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
///   null or boolean word (below), then `:` and a space or the line end.
/// - A value is one line: a plain scalar, which starts with none of `- ? : , [ ] { } # & * ! |
///   > ' " % @` and backtick, and holds no `: ` and does not end in `:`; or a scalar in single or
///   double quotes, closed on the line, with no quote of its kind or `\` inside.
/// - Or a value is a block scalar, read past as text: `|` or `>`, then at most one chomping
///   indicator (`-` or `+`) and one indentation indicator (1 to 9) in either order, and at most
///   a comment. Its text is the blank lines after it and the lines at least as deep as its first
///   line deeper than the key, or as the key's indent plus the indentation indicator; the first
///   other line ends it. A blank line before the text with more spaces than the text's indent
///   is refused, since js-yaml takes those spaces as the indent.
/// - Or, after `key:` with no value, a plain scalar over several lines, read past as text: the
///   next line that is not blank or a comment is deeper than the key and is not `key:` or
///   `key: value`, and it and each later line deeper than the key is a plain one-line value with
///   no ` #`; blank lines inside are text, and the first other line ends it.
/// - Mappings nest by indent, at most 3 deep: the line after `key:` opens its mapping when it
///   is deeper, and the keys of one mapping share one indent and are not repeated.
/// - A top-level `title` is refused, since it is not drawn. `config` > `gitGraph` >
///   `mainBranchName` names the Git graph's main branch; it must be a quoted value or a plain
///   one YAML types as text (not starting with a digit, `+` or `.`, and none of `~`, `null`,
///   `Null`, `NULL`, `true`, `True`, `TRUE`, `false`, `False`, `FALSE`), in printable ASCII
///   with no `#`, which could start an entity code. The key anywhere else is refused.
///
/// The rules on characters apply inside block and multi-line scalars too, and `mainBranchName`
/// and a top-level `title` are refused as either. So quoted values over several lines, plain
/// ones continuing a value on its key's line, flow values, tags, anchors, aliases, sequences,
/// explicit, quoted and merge keys, tabs, repeated keys and document markers outside a block
/// scalar's text (but for `...` in a plain one's) are refused, whatever they hold.
/// Lines end in `\n`, `\r\n` or a lone `\r`, as [`mermaid_lines_with`] splits them.
fn front_matter<'a, I: Iterator<Item = (usize, &'a str)> + Clone>(
    opened: usize,
    indent: &str,
    lines: &mut std::iter::Peekable<I>,
    setting: &mut impl FnMut(usize, &[&'a str], &'a str) -> Result<()>,
) -> Result<()> {
    let closes = |text: &str| {
        text.strip_prefix(indent)
            .is_some_and(|rest| rest.trim_end() == "---")
    };
    let not_closed = || format!("The front matter opened on line {opened} is not closed");
    let mut scan = lines.clone();
    let mut last = None;
    while let Some((number, text)) = scan.next() {
        if closes(text) && scan.peek().is_some() {
            last = Some(number);
        }
    }
    let last = last
        .filter(|&last| last >= opened + 2)
        .ok_or_else(not_closed)?;
    while let Some(&(number, text)) = lines.peek() {
        if !text.trim().is_empty() || number + 2 > last {
            break;
        }
        lines.next();
    }
    // The keys above the current line, and each open mapping's indent and the keys read in it.
    let mut keys: Vec<&str> = Vec::new();
    let mut levels: Vec<(usize, Vec<&str>)> = Vec::new();
    // A key just read with no value, which opens a mapping when the next line is deeper.
    let mut opens = None;
    // An open block scalar: its key's indent, its text's indent once known, and the most spaces
    // on a blank line before its first line of text.
    let mut block: Option<(usize, Option<usize>, usize)> = None;
    // The indent of the key of an open plain scalar over several lines.
    let mut plain = None;
    // Inside a tag `cleanupText` may rewrite: the line of a `="` waiting for its `"`, if any.
    let mut tag = None;
    // The body runs to the first closing line past its first line, which `last` guarantees.
    let mut first = true;
    let body = lines.take_while(|&(_, text)| std::mem::take(&mut first) || !closes(text));
    for (index, (number, text)) in body.enumerate() {
        let not_read =
            || format!("Line {number}: front matter is read only as block key: value lines");
        // Mermaid dedents each line that starts with the opening's indent.
        let line = text.strip_prefix(indent).unwrap_or(text);
        // Mermaid's cleanupText rewrites `="..."` after a `<word` (to a `>`, across lines)
        // before the YAML is read, so no such text is read.
        if !line.chars().all(yaml_printable) || rewritten(number, line, &mut tag) {
            return Err(not_read());
        }
        let content = line.trim_start_matches(' ');
        let depth = line.len() - content.len();
        let content = content.trim_end_matches(' ');
        // A block scalar's text runs over blank lines and the lines at its text's indent (the
        // first line deeper than its key, unless an indicator gives it); js-yaml takes a blank
        // line before the text deeper than the text's indent as the indent instead.
        if let Some((at, indented, blank)) = &mut block {
            match *indented {
                _ if content.is_empty() => *blank = (*blank).max(depth),
                Some(indent) if depth >= indent => {}
                None if depth > *at => {
                    if *blank > depth {
                        return Err(not_read());
                    }
                    *indented = Some(depth);
                }
                _ => block = None,
            }
            if block.is_some() {
                continue;
            }
        }
        // A plain scalar over several lines runs over blank lines and the lines deeper than its
        // key, each plain text.
        if let Some(at) = plain {
            if content.is_empty() {
                continue;
            }
            if depth > at {
                if !plain_line(content) {
                    return Err(not_read());
                }
                continue;
            }
            plain = None;
        }
        if content.is_empty()
            || content.starts_with('#')
            || index == 0 && depth == 0 && content == "---"
        {
            continue;
        }
        match opens.take() {
            Some(key) if levels.last().is_some_and(|&(at, _)| depth > at) => {
                // A deeper line that is not a key starts a plain scalar over several lines.
                if key_value(content).is_none() {
                    if !plain_line(content) {
                        return Err(not_read());
                    }
                    plain = levels.last().map(|&(at, _)| at);
                    continue;
                }
                if levels.len() == 3 {
                    return Err(not_read());
                }
                keys.push(key);
                levels.push((depth, Vec::new()));
            }
            _ => {
                if levels.is_empty() {
                    levels.push((depth, Vec::new()));
                }
                while levels.len() > 1 && levels.last().is_some_and(|&(at, _)| at > depth) {
                    levels.pop();
                    keys.pop();
                }
                if levels.last().is_some_and(|&(at, _)| at != depth) {
                    return Err(not_read());
                }
            }
        }
        let Some((key, rest)) = key_value(content) else {
            return Err(not_read());
        };
        if keys.is_empty() && key == "title" {
            return Err(format!(
                "Line {number}: a title in front matter is not drawn"
            ));
        }
        // `levels` always holds the current mapping here.
        if levels.last_mut().is_some_and(|(_, read)| {
            let repeated = read.contains(&key);
            read.push(key);
            repeated
        }) {
            return Err(format!(
                "Line {number}: a key repeated in front matter is not YAML"
            ));
        }
        let value = scalar(rest);
        if key == "mainBranchName" {
            if keys != ["config", "gitGraph"] {
                return Err(format!(
                    "Line {number}: mainBranchName is read only on its own line under config: and gitGraph:"
                ));
            }
            if !value.flatten().is_some_and(|name| {
                // `#` may start an entity code, which Mermaid does not decode here, and a
                // name is drawn in printable ASCII.
                !name.contains('#')
                    && name.bytes().all(|b| (32..=126).contains(&b))
                    && (rest.starts_with(['"', '\'']) || text_typed(name))
            }) {
                return Err(format!(
                    "Line {number}: mainBranchName is read only as a plain or quoted name on its line"
                ));
            }
        }
        match value {
            None => {
                let indicator = block_scalar(rest).ok_or_else(not_read)?;
                block = Some((depth, indicator.map(|n| depth + n), 0));
            }
            Some(None) => opens = Some(key),
            Some(Some(text)) => {
                let mut path = keys.clone();
                path.push(key);
                setting(number, &path, text)?;
            }
        }
    }
    // A `"` after the front matter would close the `="`.
    match tag {
        Some(Some(number)) => Err(format!(
            "Line {number}: front matter is read only as block key: value lines"
        )),
        _ => Ok(()),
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
        Some(quote @ ('"' | '\'')) => {
            let end = rest[1..].find(quote)? + 1;
            let text = &rest[1..end];
            (!text.contains('\\') && comment(rest[end + 1..].trim_end_matches(' ')))
                .then_some(Some(text))
        }
        Some(first) => {
            let text = rest
                .find(" #")
                .map_or(rest, |at| rest[..at].trim_end_matches(' '));
            (!"-?:,[]{}#&*!|>'\"%@`".contains(first)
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
        assert_eq!(structure(&source), expected, "{source}");
        checked += 1;
    }
    assert_eq!(checked, count);
}

#[cfg(test)]
mod streaming_and_chart_tests {
    use super::*;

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
}
