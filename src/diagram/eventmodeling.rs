// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Event Modeling diagrams (`eventmodeling`) drawn left-to-right across time frames with
//! swimlane tags, data blocks and inferred or explicit (`->>`) relations; see [`eventmodeling`].

use std::collections::HashMap;

use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, MAX_NODES, count_entry, count_link, layout_fitted,
};
use super::lane_syntax::find_data_end;
use super::{characters, clean_quoted, strip_inline_comment};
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
    super::with_front_title(source, eventmodeling_fitted)
}

pub(super) fn eventmodeling_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut reader = Reader::default();
    super::parse_kind_lines(
        source,
        "eventmodeling diagram",
        &["eventmodeling"],
        true,
        |number, _, trimmed| reader.statement(number, trimmed),
    )?;
    if reader.brace_depth > 0 || reader.pending_data.is_some() {
        return Err("Unclosed data block in eventmodeling diagram".into());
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

fn extract_inline_data(number: usize, tail: &str) -> Result<(String, Option<String>)> {
    let Some((before, rest)) = tail.split_once('{') else {
        return Ok((tail.to_string(), None));
    };
    let end = find_data_end(rest, &mut 1)
        .ok_or_else(|| format!("Line {number}: unclosed inline data"))?;
    let summary = clean_quoted(number, rest[..end].trim())?;
    let outside = format!("{} {}", before.trim(), rest[end + 1..].trim());
    Ok((outside, (!summary.is_empty()).then_some(summary)))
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

impl Reader {
    fn statement(&mut self, number: usize, raw: &str) -> Result<()> {
        let stmt = strip_inline_comment(raw);
        if self.brace_depth > 0 {
            return self.consume_data_line(number, stmt);
        }
        if let Some(name) = self.pending_data.take() {
            if !stmt.starts_with('{') {
                return Err(format!(
                    "Line {number}: expected `{{` for data block `{name}`"
                ));
            }
            return self.open_data_block(number, name, stmt);
        }
        let (first, rest) = peel_token(stmt);
        if first == "data" {
            return self.parse_data_header(number, rest);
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
        self.add_frame(number, reset, rest)
    }

    fn parse_data_header(&mut self, number: usize, rest: &str) -> Result<()> {
        let (name_raw, brace_part) = match rest.find('{') {
            Some(pos) => (rest[..pos].trim(), Some(&rest[pos..])),
            None => (rest, None),
        };
        let name = name_raw.trim();
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err(format!("Line {number}: data block requires one name"));
        }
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
        self.active_data = Some(name);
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
        let trimmed = clean_quoted(number, field.trim().trim_end_matches(',').trim_end())?;
        self.add_field(number, trimmed)?;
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
        if inline_data.is_some() && data_ref.is_some() {
            return Err(format!(
                "Line {number}: choose inline data or a data reference"
            ));
        }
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
        for (idx, frame) in self.frames.iter().enumerate() {
            nodes.push(build_box(frame, &self.data_blocks, &mut entries)?);
            if !frame.refs.is_empty() {
                for (line, target_id) in &frame.refs {
                    let &src = self.ids.get(target_id).ok_or_else(|| {
                        format!("Line {line}: relation references unknown frame `{target_id}`")
                    })?;
                    push_link(*line, &mut relationships, &mut links, src, idx)?;
                }
            } else if !frame.reset && idx > 0 {
                push_link(frame.line, &mut relationships, &mut links, idx - 1, idx)?;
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
    if let Some(inline) = &frame.inline_data {
        sections.push(vec![inline.clone()]);
    } else if let Some(ref_name) = &frame.data_ref {
        if let Some(fields) = blocks.get(ref_name) {
            for _ in fields {
                count_entry(
                    entries,
                    frame.line,
                    "an eventmodeling diagram",
                    "referenced fields",
                )?;
            }
            sections.push(fields.clone());
        } else {
            let name = characters::name(frame.line, ref_name)?;
            sections.push(vec![format!("data: {name}")]);
        }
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
    if from == to {
        return Ok(());
    }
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
