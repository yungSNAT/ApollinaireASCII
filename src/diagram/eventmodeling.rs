// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Event Modeling diagrams (`eventmodeling`) drawn left-to-right across time frames with
//! swimlane tags, data blocks and inferred or explicit (`->>`) relations; see [`eventmodeling`].

use std::collections::HashMap;

use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, MAX_NODES, count_entry, count_link, layout_fitted,
};
use super::lane_syntax::find_data_end;
use super::{characters, check_dropped, clean_quoted, decode_entities, strip_inline_comment};
use crate::{Frame, Result};

/// Draw a Mermaid Event Modeling diagram (`eventmodeling`) in printable ASCII.
///
/// ```
/// use apollinaire_ascii::diagram::eventmodeling;
/// let chart = eventmodeling(
///     "eventmodeling\n  tf 01 ui CartUI\n  tf 02 cmd AddItem\n  tf 03 evt ItemAdded",
/// )?;
/// assert!(chart.text().contains("CartUI"));
/// assert!(chart.text().contains("ItemAdded"));
/// # Ok::<(), String>(())
/// ```
pub fn eventmodeling(source: &str) -> Result<Frame> {
    super::with_literal_link_front_title(source, eventmodeling_fitted)
}

pub(super) fn eventmodeling_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut reader = Reader::default();
    super::parse_kind_text(
        source,
        "eventmodeling diagram",
        &["eventmodeling"],
        true,
        |number, _, trimmed| reader.statement(number, trimmed),
    )?;
    if let Some((line, reset, frame)) = reader.pending_frame.take() {
        reader.add_frame(line, reset, &frame)?;
    }
    if reader.in_comment || reader.brace_depth > 0 || reader.pending_data.is_some() {
        return Err(format!(
            "The {} opened on line {} is not closed",
            if reader.in_comment {
                "comment"
            } else {
                "data block"
            },
            reader.opened
        ));
    }
    if reader.frames.is_empty() {
        return Err("An eventmodeling diagram needs at least one time frame".into());
    }
    let graph = reader.into_graph()?;
    layout_fitted(&graph, max_width)
}

struct FrameEntry {
    line: usize,
    id: String,
    kind: &'static str,
    lane: String,
    name: String,
    data_ref: Option<String>,
    inline_data: Option<String>,
    reset: bool,
    refs: Vec<(usize, String)>,
}

#[derive(Default)]
struct Reader {
    frames: Vec<FrameEntry>,
    ids: HashMap<String, usize>,
    data_blocks: HashMap<String, Vec<String>>,
    active_data: Option<String>,
    pending_data: Option<String>,
    /// A frame whose entity is on the next line: its line, whether it resets and its text.
    pending_frame: Option<(usize, bool, String)>,
    in_comment: bool,
    /// Where the comment or data block read last starts.
    opened: usize,
    brace_depth: usize,
    fields: usize,
}

fn entity_kind(token: &str) -> Option<(&'static str, &'static str)> {
    match token {
        "ui" => Some(("UI", "UI/Automation")),
        "pcr" | "processor" => Some(("Processor", "UI/Automation")),
        "cmd" | "command" => Some(("Command", "Command/Read Model")),
        "rmo" | "readmodel" => Some(("ReadModel", "Command/Read Model")),
        "evt" | "event" => Some(("Event", "Events")),
        _ => None,
    }
}

fn peel_token(text: &str) -> (&str, &str) {
    let s = text.trim_start();
    match s.find(char::is_whitespace) {
        Some(pos) => (&s[..pos], s[pos..].trim_start()),
        None => (s, ""),
    }
}

/// `text` without the type of the data after it, such as `` `json` ``.
fn without_type(text: &str) -> &str {
    let typed = text
        .trim_end()
        .strip_suffix('`')
        .and_then(|text| text.rsplit_once('`'));
    typed.map_or(text, |(before, _)| before)
}

fn extract_inline_data(number: usize, tail: &str) -> Result<(String, Option<String>)> {
    // The data is in braces, or is a string to the last quote of its kind.
    let open = tail
        .find(['{', '"', '\''])
        .filter(|&at| !tail[at..].starts_with('{'));
    if let Some(at) = open {
        let quote = &tail[at..=at];
        let end = tail[at + 1..]
            .rfind(quote)
            .ok_or_else(|| format!("Line {number}: unclosed inline data"))?;
        let text = data_text(number, tail[at + 1..][..end].trim())?;
        let outside = format!(
            "{} {}",
            without_type(&tail[..at]).trim(),
            tail[at + end + 2..].trim()
        );
        return Ok((outside, (!text.is_empty()).then_some(text)));
    }
    let Some((before, rest)) = tail.split_once('{') else {
        return Ok((tail.to_string(), None));
    };
    let before = without_type(before);
    let end = find_data_end(rest, &mut 1)
        .ok_or_else(|| format!("Line {number}: unclosed inline data"))?;
    let summary = data_text(number, rest[..end].trim())?;
    let outside = format!("{} {}", before.trim(), rest[end + 1..].trim());
    Ok((outside, (!summary.is_empty()).then_some(summary)))
}

/// A line of data as it is drawn. Mermaid shows HTML in it as it is written.
fn data_text(number: usize, text: &str) -> Result<String> {
    check_dropped(number, text, text)?;
    decode_entities(text).map_err(|error| format!("Line {number}: {error}"))
}

fn extract_data_ref(tail: &str) -> (String, Option<String>) {
    if let Some((before, rest)) = tail.split_once("[[")
        && let Some((name, after)) = rest.split_once("]]")
    {
        let joined = format!("{} {}", before.trim(), after.trim());
        let name = name.trim().to_string();
        return (joined, (!name.is_empty()).then_some(name));
    }
    (tail.to_string(), None)
}

fn extract_relations(number: usize, text: &str) -> Result<Vec<(usize, String)>> {
    let mut refs = Vec::new();
    let mut parts = text.split("->>");
    if !parts.next().unwrap_or_default().trim().is_empty() {
        return Err(format!(
            "Line {number}: unexpected text after the frame entity"
        ));
    }
    for seg in parts {
        if refs.len() == super::graph::MAX_LINKS {
            return Err(format!("Line {number}: too many eventmodeling links"));
        }
        let target = seg.trim();
        if !is_frame_id(target) {
            return Err(format!(
                "Line {number}: `->>` requires a target frame number"
            ));
        }
        refs.push((number, target.to_string()));
    }
    Ok(refs)
}

fn is_frame_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

fn parse_frame_head(
    number: usize,
    rest: &str,
) -> Result<(&str, &'static str, &'static str, &str, &str)> {
    let (id, rest) = peel_token(rest);
    if !is_frame_id(id) {
        return Err(format!("Line {number}: frame requires a numeric id"));
    }
    let (kind_word, rest) = peel_token(rest);
    if kind_word.is_empty() {
        return Err(format!(
            "Line {number}: frame `{id}` requires an entity type"
        ));
    }
    let (kind, base_lane) = entity_kind(kind_word)
        .ok_or_else(|| format!("Line {number}: unknown eventmodeling entity type `{kind_word}`"))?;
    let (entity_raw, tail) = peel_token(rest);
    if entity_raw.is_empty() {
        return Err(format!(
            "Line {number}: frame `{id}` requires an entity name"
        ));
    }
    Ok((id, kind, base_lane, entity_raw, tail))
}

/// `text` without the `%%` comment after it; data in braces may hold `%%`.
fn without_note(text: &str) -> &str {
    let stmt = strip_inline_comment(text);
    let Some(open) = stmt.find('{') else {
        return stmt;
    };
    match find_data_end(&text[open + 1..], &mut 1) {
        Some(end) => {
            let after = &text[open + 1 + end..];
            &text[..text.len() - after.len() + strip_inline_comment(after).len()]
        }
        None => text,
    }
}

impl Reader {
    fn statement(&mut self, number: usize, raw: &str) -> Result<()> {
        if self.brace_depth > 0 {
            return self.consume_data_line(number, raw);
        }
        let stmt = self.without_comments(number, without_note(raw));
        let stmt = stmt.trim();
        if stmt.is_empty() {
            return Ok(());
        }
        if let Some((line, reset, frame)) = self.pending_frame.take() {
            return self.add_frame(line, reset, &format!("{frame} {stmt}"));
        }
        if let Some(name) = self.pending_data.take() {
            if !stmt.starts_with('{') {
                return Err(format!(
                    "Line {number}: expected `{{` for data block `{name}`"
                ));
            }
            return self.open_data_block(number, name, stmt);
        }
        // More of what the frame before it follows.
        if stmt.starts_with("->>")
            && let Some(frame) = self.frames.last_mut()
        {
            frame.refs.extend(extract_relations(number, stmt)?);
            return Ok(());
        }
        let (first, rest) = peel_token(stmt);
        if first == "data" {
            return self.parse_data_header(number, rest);
        }
        // Mermaid reads a note and draws nothing of it.
        if first == "note"
            && let Some((_, data)) = rest.split_once('{')
        {
            self.opened = number;
            self.brace_depth = 1;
            return self.consume_data_line(number, data);
        }
        // An entity's own statement draws nothing: a frame draws the entity it names.
        if first == "entity" && !rest.is_empty() && !rest.contains(char::is_whitespace) {
            return Ok(());
        }
        let reset = match first {
            "tf" | "timeframe" => false,
            "rf" | "resetframe" => true,
            _ => {
                return Err(format!(
                    "Line {number}: `{stmt}` is not an eventmodeling statement this reads"
                ));
            }
        };
        if rest.split_whitespace().nth(2).is_none() {
            self.pending_frame = Some((number, reset, rest.to_owned()));
            return Ok(());
        }
        self.add_frame(number, reset, rest)
    }

    /// `text` before any data, without its `//` and `/* */` comments.
    fn without_comments(&mut self, number: usize, mut text: &str) -> String {
        let mut kept = String::new();
        loop {
            if self.in_comment {
                let Some((_, after)) = text.split_once("*/") else {
                    return kept;
                };
                self.in_comment = false;
                text = after;
            }
            let stop = text.char_indices().find(|&(at, c)| {
                matches!(c, '{' | '"' | '\'') || c == '/' && text[at + 1..].starts_with(['/', '*'])
            });
            let Some((at, '/')) = stop else {
                return kept + text;
            };
            kept = kept + &text[..at] + " ";
            if text[at..].starts_with("//") {
                return kept;
            }
            self.in_comment = true;
            self.opened = number;
            text = &text[at + 2..];
        }
    }

    fn parse_data_header(&mut self, number: usize, rest: &str) -> Result<()> {
        let (name_raw, brace_part) = match rest.find('{') {
            Some(pos) => (&rest[..pos], Some(&rest[pos..])),
            None => (rest, None),
        };
        let name = without_type(name_raw).trim();
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err(format!("Line {number}: data block requires one name"));
        }
        self.opened = number;
        match brace_part {
            Some(part) => self.open_data_block(number, name.to_string(), part),
            None => {
                self.pending_data = Some(name.to_string());
                Ok(())
            }
        }
    }

    fn open_data_block(&mut self, number: usize, name: String, part: &str) -> Result<()> {
        self.brace_depth = 1;
        // As in Mermaid, the first data of a name is the one drawn.
        self.active_data = (!self.data_blocks.contains_key(&name)).then_some(name);
        self.consume_data_line(number, &part[1..])
    }

    fn consume_data_line(&mut self, number: usize, stmt: &str) -> Result<()> {
        let field = match find_data_end(stmt, &mut self.brace_depth) {
            Some(end) if !stmt[end + 1..].trim().is_empty() => {
                return Err(format!("Line {number}: unexpected text after data block"));
            }
            Some(end) => &stmt[..end],
            None => stmt,
        };
        self.add_field(number, data_text(number, field.trim())?)?;
        if self.brace_depth == 0 {
            self.active_data = None;
        }
        Ok(())
    }

    fn add_field(&mut self, number: usize, field: String) -> Result<()> {
        if let Some(name) = &self.active_data
            && !field.is_empty()
        {
            count_entry(
                &mut self.fields,
                number,
                "an eventmodeling diagram",
                "data fields",
            )?;
            if field.len() > crate::MAX_WIDTH {
                return Err(format!(
                    "Line {number}: data field exceeds the canvas width"
                ));
            }
            self.data_blocks
                .entry(name.clone())
                .or_default()
                .push(field);
        }
        Ok(())
    }

    fn add_frame(&mut self, number: usize, reset: bool, rest: &str) -> Result<()> {
        if self.frames.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: an eventmodeling diagram has at most {MAX_NODES} frames"
            ));
        }
        let (id, kind, base_lane, entity_raw, tail) = parse_frame_head(number, rest)?;
        if self.ids.contains_key(id) {
            return Err(format!("Line {number}: duplicate frame id `{id}`"));
        }
        let entity = clean_quoted(number, entity_raw)?;
        let (without_inline, inline_data) = extract_inline_data(number, tail)?;
        let (without_ref, data_ref) = extract_data_ref(&without_inline);
        let refs = extract_relations(number, &without_ref)?;
        let unquoted = entity_raw.trim_matches(['"', '\'']);
        let lane = match characters::syntax(unquoted, &entity).split_once('.') {
            Some((ns, _)) => format!("{}: {base_lane}", characters::name(number, ns)?),
            None => base_lane.to_string(),
        };
        self.ids.insert(id.to_string(), self.frames.len());
        self.frames.push(FrameEntry {
            line: number,
            id: id.to_string(),
            kind,
            lane,
            name: entity,
            data_ref,
            inline_data,
            reset,
            refs,
        });
        Ok(())
    }

    fn into_graph(self) -> Result<Graph> {
        let mut nodes = Vec::with_capacity(self.frames.len());
        let mut links = Vec::new();
        let mut relationships = 0;
        let mut entries = 0;
        // The last frame before `idx` in another lane, which a frame follows if it names none.
        let mut earlier = None;
        for (idx, frame) in self.frames.iter().enumerate() {
            if idx > 0 && self.frames[idx - 1].lane != frame.lane {
                earlier = Some(idx - 1);
            }
            nodes.push(build_box(frame, &self.data_blocks, &mut entries)?);
            if !frame.refs.is_empty() {
                for (line, target_id) in &frame.refs {
                    let &src = self.ids.get(target_id).ok_or_else(|| {
                        format!("Line {line}: relation references unknown frame `{target_id}`")
                    })?;
                    if src == idx {
                        count_link(&mut relationships, *line, "an eventmodeling diagram")?;
                        nodes[idx].add_self_loop("");
                        continue;
                    }
                    push_link(*line, &mut relationships, &mut links, src, idx)?;
                }
            } else if let (false, Some(source)) = (frame.reset, earlier) {
                push_link(frame.line, &mut relationships, &mut links, source, idx)?;
            }
        }
        Ok(Graph {
            kind: "eventmodeling diagram",
            flow: Flow::Right,
            nodes,
            links,
        })
    }
}

fn build_box(
    frame: &FrameEntry,
    blocks: &HashMap<String, Vec<String>>,
    entries: &mut usize,
) -> Result<BoxNode> {
    let mut sections = vec![vec![
        format!("[{}]", frame.lane),
        format!("<<{}>> #{}", frame.kind, frame.id),
        frame.name.clone(),
    ]];
    // As in Mermaid, data found by its name comes before data in the frame.
    let named = frame.data_ref.as_ref();
    if let Some(fields) = named.and_then(|name| blocks.get(name)) {
        for _ in fields {
            count_entry(
                entries,
                frame.line,
                "an eventmodeling diagram",
                "referenced fields",
            )?;
        }
        sections.push(fields.clone());
    } else if let Some(inline) = &frame.inline_data {
        sections.push(vec![inline.clone()]);
    } else if let Some(name) = named {
        let name = characters::name(frame.line, name)?;
        sections.push(vec![format!("data: {name}")]);
    }
    Ok(BoxNode {
        sections,
        self_loop: None,
        body: Vec::new(),
    })
}

fn push_link(
    line: usize,
    count: &mut usize,
    links: &mut Vec<Edge>,
    from: usize,
    to: usize,
) -> Result<()> {
    count_link(count, line, "an eventmodeling diagram")?;
    links.push(Edge {
        from,
        to,
        text: Vec::new(),
        head: Some(EndMark::Arrow),
        tail: None,
        dotted: false,
        length: 1,
        hidden: false,
    });
    Ok(())
}

#[cfg(test)]
mod tests;
