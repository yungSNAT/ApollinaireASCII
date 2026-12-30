// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Layered box-and-arrow layout shared by flowcharts, state, class and ER diagrams.
//!
//! Back links are turned round, nodes are ranked by the longest path, links spanning ranks get
//! placeholders (with edge text in the first), ranks are ordered by barycentre sweeps, boxes
//! are placed over their neighbours and channels are routed with orthogonal jogs. [`group`] draws
//! frames round groups of boxes, each laid out this way on its own.

use super::linked_text_lines;
use crate::{Frame, MAX_HEIGHT, MAX_WIDTH, Result};
use std::collections::{BTreeMap, HashMap};

mod group;
mod rank;
mod render;

use group::{Drawn, title_column, title_size};
use rank::{Built, Level, assign_ranks, build_slots, order_ranks, place_slots, reverse_back_edges};
use render::{RenderInput, render_canvas, route};

pub(super) const MAX_NODES: usize = 1024;
pub(super) const MAX_LINKS: usize = 4096;
/// The deepest group Mermaid lays out on its own, with its own `direction`.
pub(super) const MAX_DEPTH: usize = 11;
/// Aggregate limit on box compartment entries (attributes, members, stereotypes, descriptions)
/// across one diagram so small inputs cannot allocate unbounded strings before layout runs.
pub(super) const MAX_COMPARTMENT_ENTRIES: usize = 4096;

/// Boundary labels are copied into each child before layout checks the canvas size.
pub(super) fn check_boundary(number: usize, label: &str) -> Result<()> {
    if label.len() > crate::MAX_WIDTH {
        return Err(format!(
            "Line {number}: boundary label exceeds the canvas width"
        ));
    }
    Ok(())
}

/// Count relationships before self-links are folded into a box.
pub(super) fn count_link(count: &mut usize, number: usize, kind: &str) -> Result<()> {
    if *count == MAX_LINKS {
        return Err(format!(
            "Line {number}: {kind} has at most {MAX_LINKS} links"
        ));
    }
    *count += 1;
    Ok(())
}

/// Split a block line or brace tail into its optional trimmed body and whether it ends with `}`.
pub(super) fn block_part(text: &str) -> (Option<&str>, bool) {
    let (body, closed) = match text.strip_suffix('}') {
        Some(before) => (before.trim(), true),
        None => (text.trim(), false),
    };
    ((!body.is_empty()).then_some(body), closed)
}

/// Increment an aggregate compartment counter or fail once [`MAX_COMPARTMENT_ENTRIES`] is reached.
pub(super) fn count_entry(
    count: &mut usize,
    number: usize,
    kind: &str,
    entries: &str,
) -> Result<()> {
    if *count == MAX_COMPARTMENT_ENTRIES {
        return Err(format!(
            "Line {number}: {kind} has at most {MAX_COMPARTMENT_ENTRIES} {entries}"
        ));
    }
    *count += 1;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Flow {
    Down,
    Up,
    Right,
    Left,
}

impl Flow {
    /// Ranks run left to right, so the rank axis is horizontal.
    pub(super) fn across(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }

    /// Vertical equivalent used when fitting a horizontal chart inside `--max-width`.
    fn vertical(self) -> Self {
        if matches!(self, Self::Left | Self::Up) {
            Self::Up
        } else {
            Self::Down
        }
    }

    /// The direction Mermaid gives a group that names none, inside a chart running this way.
    fn turned(self) -> Self {
        if self == Self::Down {
            Self::Right
        } else {
            Self::Down
        }
    }
}

/// Parse a `direction` keyword value (`TD`, `TB`, `BT`, `LR`, `RL`).
pub(super) fn parse_direction(number: usize, word: &str) -> Result<Flow> {
    match word {
        "TD" | "TB" => Ok(Flow::Down),
        "BT" => Ok(Flow::Up),
        "LR" => Ok(Flow::Right),
        "RL" => Ok(Flow::Left),
        _ => Err(format!(
            "Line {number}: the direction {word} is not one of TD, TB, BT, LR or RL"
        )),
    }
}

/// Parse a `direction <dir>` statement.
pub(super) fn direction_statement(number: usize, stmt: &str) -> Result<Flow> {
    let mut parts = stmt.split_whitespace();
    let _ = parts.next();
    let dir = parts
        .next()
        .ok_or_else(|| format!("Line {number}: direction needs one of TD, TB, BT, LR or RL"))?;
    if parts.next().is_some() {
        return Err(format!(
            "Line {number}: unexpected text after direction {dir}"
        ));
    }
    parse_direction(number, dir)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EndMark {
    Arrow,
    Circle,
    Cross,
    Composition,
    Aggregation,
}

#[derive(Clone)]
pub(super) struct BoxNode {
    /// Text compartments separated by horizontal rules; each compartment is non-empty. A box
    /// with none is its `body` alone, its border included.
    pub(super) sections: Vec<Vec<String>>,
    /// Self-loop text drawn on the box's non-port side.
    pub(super) self_loop: Option<String>,
    /// Rows drawn as they are in place of the box: a group's frame and what it holds.
    pub(super) body: Vec<String>,
}

impl BoxNode {
    pub(super) fn new(label: Vec<String>) -> Self {
        Self {
            sections: vec![label],
            self_loop: None,
            body: Vec::new(),
        }
    }

    pub(super) fn add_self_loop(&mut self, label: &str) {
        match &mut self.self_loop {
            None => self.self_loop = Some(label.to_owned()),
            Some(existing) if !label.is_empty() => {
                if !existing.is_empty() {
                    existing.push_str(", ");
                }
                existing.push_str(label);
            }
            Some(_) => {}
        }
    }

    pub(super) fn inner_width(&self) -> usize {
        self.sections
            .iter()
            .flatten()
            .chain(&self.body)
            .map(String::len)
            .max()
            .unwrap_or(0)
    }

    /// Whether the box is a group's frame, drawn already.
    fn is_drawn(&self) -> bool {
        self.sections.is_empty()
    }

    pub(super) fn box_width(&self) -> i32 {
        self.inner_width() as i32 + if self.is_drawn() { 0 } else { 4 }
    }

    pub(super) fn box_height(&self) -> i32 {
        if self.is_drawn() {
            return self.body.len() as i32;
        }
        1 + self
            .sections
            .iter()
            .map(|s| s.len() as i32 + 1)
            .sum::<i32>()
    }

    /// Extra columns (vertical flow) or rows (horizontal flow) needed by a self-loop.
    pub(super) fn loop_extra_minor(&self, across: bool) -> i32 {
        let Some(text) = &self.self_loop else {
            return 0;
        };
        if across {
            2
        } else {
            3 + if text.is_empty() {
                0
            } else {
                1 + text.lines().map(str::len).max().unwrap_or(0) as i32
            }
        }
    }

    /// The least size along the flow axis; a self-loop needs room there for its label.
    pub(super) fn box_depth(&self, across: bool) -> i32 {
        if !across {
            let lines = self.self_loop.iter().flat_map(|text| text.lines()).count();
            return self.box_height().max(lines as i32 + 1);
        }
        let min_loop = match &self.self_loop {
            None => 0,
            Some(text) if text.is_empty() => 4,
            Some(text) => 5 + text.len() as i32,
        };
        self.box_width().max(min_loop)
    }

    pub(super) fn box_minor(&self, across: bool) -> i32 {
        if across {
            self.box_height()
        } else {
            self.box_width()
        }
    }

    fn wrapped(&self, width: usize) -> Self {
        Self {
            sections: self
                .sections
                .iter()
                .map(|section| {
                    section
                        .iter()
                        .flat_map(|line| wrap_lines(line, width))
                        .collect()
                })
                .collect(),
            self_loop: self
                .self_loop
                .as_ref()
                .map(|text| wrap_lines(text, width).join("\n")),
            body: self.body.clone(),
        }
    }
}

#[derive(Clone)]
pub(super) struct Edge {
    pub(super) from: usize,
    pub(super) to: usize,
    /// Lines of text placed on the link; empty when the link has no label.
    pub(super) text: Vec<String>,
    pub(super) head: Option<EndMark>,
    pub(super) tail: Option<EndMark>,
    pub(super) dotted: bool,
    /// Ranks the link spans at least, from its length in the source.
    pub(super) length: usize,
    /// Whether the link only places its boxes and is not drawn.
    pub(super) hidden: bool,
}

impl Edge {
    /// The dotted line that joins a note and its box, whichever comes first.
    pub(super) fn note(from: usize, to: usize) -> Self {
        Self {
            from,
            to,
            text: Vec::new(),
            head: None,
            tail: None,
            dotted: true,
            length: 1,
            hidden: false,
        }
    }

    fn wrapped(&self, width: usize) -> Self {
        Self {
            text: self
                .text
                .iter()
                .flat_map(|line| wrap_lines(line, width))
                .collect(),
            ..self.clone()
        }
    }
}

#[derive(Clone)]
pub(super) struct Graph {
    pub(super) kind: &'static str,
    pub(super) flow: Flow,
    pub(super) nodes: Vec<BoxNode>,
    pub(super) links: Vec<Edge>,
}

/// A note being read, from the line that opens it.
pub(super) struct Note {
    pub(super) line: usize,
    text: Vec<String>,
    /// Whether an `<a>` is open.
    link: bool,
}

impl Note {
    pub(super) fn new(line: usize) -> Self {
        Self {
            line,
            text: Vec::new(),
            link: false,
        }
    }

    pub(super) fn add(&mut self, number: usize, text: &str) -> Result<()> {
        let lines = linked_text_lines(number, text, &mut self.link)?;
        self.text
            .extend(lines.into_iter().filter(|line| !line.is_empty()));
        Ok(())
    }

    pub(super) fn unclosed(&self) -> String {
        format!("The note opened on line {} is not closed", self.line)
    }

    /// The lines of the note's box, the first saying what it is.
    pub(super) fn finish(mut self) -> Result<Vec<String>> {
        let Some(first) = self.text.first_mut() else {
            return Err(format!("Line {}: the note has no text", self.line));
        };
        first.insert_str(0, "Note: ");
        Ok(self.text)
    }
}

/// A frame round some of the boxes, titled with the text of the node it stands for, which links
/// to the group meet.
#[derive(Clone)]
pub(super) struct Group {
    /// The direction the group asks for, followed when no link reaches into it.
    pub(super) flow: Option<Flow>,
    /// The nodes directly inside, other groups' nodes included; at least one.
    pub(super) members: Vec<usize>,
}

/// Groups by the node each stands for. No node is in 2 of them, and none is inside itself.
pub(super) type Groups = BTreeMap<usize, Group>;

/// The groups of a diagram being read, by the node each stands for.
#[derive(Default)]
pub(super) struct Nesting {
    groups: BTreeMap<usize, (Group, Vec<String>)>,
    /// The group each node is directly inside.
    homes: HashMap<usize, usize>,
}

impl Nesting {
    /// Close a group whose lines name the nodes `named`. As in Mermaid, a node belongs to the first
    /// group to end that names it, and a group closed before adds its nodes to that one.
    pub(super) fn close(
        &mut self,
        group: usize,
        title: Vec<String>,
        flow: Option<Flow>,
        mut named: Vec<usize>,
    ) {
        named.retain(|node| {
            let free = *node != group && !self.homes.contains_key(node);
            if free {
                self.homes.insert(*node, group);
            }
            free
        });
        self.groups
            .entry(group)
            .or_insert_with(|| {
                let members = Vec::new();
                (Group { flow, members }, title)
            })
            .0
            .members
            .extend(named);
    }

    /// The groups to draw frames for, once every line is read. `label` gives each group's node its
    /// title. An empty one stays a box.
    pub(super) fn finish(self, mut label: impl FnMut(usize, Vec<String>)) -> Result<Groups> {
        for &node in self.groups.keys() {
            // Naming a group inside another nests it, wherever it is written.
            let mut nest = vec![node];
            while let Some(outer) = self.homes.get(&nest[nest.len() - 1]) {
                if nest.contains(outer) {
                    let title = self.groups[outer].1.join(" ");
                    return Err(format!("The subgraph {title} is inside itself"));
                }
                if nest.len() == MAX_DEPTH {
                    return Err(format!("Subgraphs nest at most {MAX_DEPTH} deep"));
                }
                nest.push(*outer);
            }
        }
        let mut groups = Groups::new();
        for (node, (group, title)) in self.groups {
            label(node, title);
            if !group.members.is_empty() {
                groups.insert(node, group);
            }
        }
        Ok(groups)
    }
}

pub(super) enum Kind {
    Node(usize),
    Text(usize),
    Pass,
    /// Where a link crosses the frame round this layout.
    Port,
}

pub(super) struct Slot {
    pub(super) kind: Kind,
    pub(super) rank: usize,
    pub(super) minor: i32,
    pub(super) size: i32,
    pub(super) port_size: i32,
    pub(super) depth: i32,
    /// Places it takes in its rank's order: one, or as many as a group has ports on a side.
    pub(super) seats: usize,
    pub(super) ins: Vec<usize>,
    pub(super) outs: Vec<usize>,
}

pub(super) struct Hop {
    pub(super) upper: usize,
    pub(super) lower: usize,
    pub(super) exit: i32,
    pub(super) entry: i32,
    /// Its place among the ports of the group it leaves or enters.
    pub(super) exit_seat: usize,
    pub(super) entry_seat: usize,
}

impl Hop {
    /// The places of its ends in the orders of their ranks.
    fn seats(&self, place: &[usize]) -> (usize, usize) {
        (
            place[self.upper] + self.exit_seat,
            place[self.lower] + self.entry_seat,
        )
    }

    pub(super) fn columns(&self, slots: &[Slot]) -> (i32, i32) {
        (
            slots[self.upper].minor + self.exit,
            slots[self.lower].minor + self.entry,
        )
    }
}

pub(super) fn too_tall(kind: &str) -> String {
    format!("The {kind} needs more than {MAX_HEIGHT} rows; a drawing has at most {MAX_HEIGHT}")
}

/// Rejects `text` when even tight wrapping to `width` would need more rows than a drawing has.
pub(super) fn check_text_height(text: &str, width: usize, kind: &str) -> Result<()> {
    let filled = text.bytes().filter(|&b| b != b' ').count();
    if filled.div_ceil(width) > MAX_HEIGHT {
        return Err(too_tall(kind));
    }
    Ok(())
}

/// `text` wrapped to `width`; refused, before any row is made, when it needs more rows than a
/// drawing has.
pub(super) fn wrap_lines_checked(text: &str, width: usize, kind: &str) -> Result<Vec<String>> {
    check_text_height(text, width, kind)?;
    Ok(wrap_lines(text, width))
}

/// Word-wrap `text` to lines of at most `width` printable ASCII bytes, breaking long words cleanly.
pub(super) fn wrap_lines(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    if text.is_empty() || text.len() <= width {
        return vec![text.to_owned()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split(' ') {
        if current.is_empty() {
            push_word(&mut lines, &mut current, word, width);
        } else if current.len() + 1 + word.len() <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            push_word(&mut lines, &mut current, word, width);
        }
    }
    // A text of only spaces wider than `width` keeps one empty line, so that its row is drawn.
    if !current.is_empty() || lines.is_empty() {
        lines.push(current);
    }
    lines
}

fn push_word(lines: &mut Vec<String>, current: &mut String, mut word: &str, width: usize) {
    while word.len() > width {
        lines.push(word[..width].to_owned());
        word = &word[width..];
    }
    current.push_str(word);
}

/// Validate `--max-width` bounds once for all Mermaid renderers.
pub(super) fn check_max_width(max_width: usize) -> Result<()> {
    if !(1..=MAX_WIDTH).contains(&max_width) {
        return Err(format!("--max-width must be between 1 and {MAX_WIDTH}"));
    }
    Ok(())
}

/// Typed layout failure distinguishing height overflow from width overflow or other errors.
pub(super) struct LayoutError {
    pub(super) message: String,
    /// `true` when the layout exceeded `MAX_HEIGHT` without exceeding `MAX_WIDTH`.
    pub(super) too_tall: bool,
}

pub(super) type LayoutResult<T> = std::result::Result<T, LayoutError>;

impl LayoutError {
    pub(super) fn bounds(kind: &str, width: usize, height: usize) -> Self {
        Self {
            message: format!(
                "The {kind} needs {width} columns by {height} rows; the limit is {MAX_WIDTH} by {MAX_HEIGHT}"
            ),
            too_tall: width <= MAX_WIDTH,
        }
    }
}

impl From<String> for LayoutError {
    fn from(message: String) -> Self {
        Self {
            message,
            too_tall: false,
        }
    }
}

/// Lay out `graph`, optionally fitting its width within `max_width` columns.
pub(super) fn layout_fitted(graph: &Graph, max_width: Option<usize>) -> Result<Frame> {
    layout_grouped(graph, &Groups::new(), max_width)
}

/// [`layout_fitted`] with a frame round each of `groups`.
pub(super) fn layout_grouped(
    graph: &Graph,
    groups: &Groups,
    max_width: Option<usize>,
) -> Result<Frame> {
    let Some(limit) = max_width else {
        // Turned or with its text wrapped, a drawing too wide to hold may fit.
        return layout(graph, groups, None, MAX_WIDTH)
            .map_err(|err| err.message)
            .or_else(|error| layout_grouped(graph, groups, Some(MAX_WIDTH)).map_err(|_| error));
    };
    check_max_width(limit)?;
    if let Ok(frame) = layout(graph, groups, None, limit)
        && frame.width() <= limit
    {
        return Ok(frame);
    }
    let mut base = graph.clone();
    let mut groups = groups.clone();
    if graph.flow.across() || !groups.is_empty() {
        base.flow = graph.flow.vertical();
        for group in groups.values_mut() {
            group.flow = Some(group.flow.unwrap_or(base.flow).vertical());
        }
        if let Ok(frame) = layout(&base, &groups, None, limit)
            && frame.width() <= limit
        {
            return Ok(frame);
        }
    }
    let max_text = base
        .nodes
        .iter()
        .map(BoxNode::inner_width)
        .chain(
            base.nodes
                .iter()
                .filter_map(|n| n.self_loop.as_ref().map(String::len)),
        )
        .chain(
            base.links
                .iter()
                .flat_map(|e| e.text.iter().map(String::len)),
        )
        .max()
        .unwrap_or(1)
        .max(1);
    let mut lo = 1usize;
    let mut hi = max_text.min(limit.saturating_sub(4).max(1));
    let mut best: Option<Frame> = None;
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        let wrapped = Graph {
            kind: base.kind,
            flow: base.flow,
            nodes: base.nodes.iter().map(|n| n.wrapped(mid)).collect(),
            links: base.links.iter().map(|e| e.wrapped(mid)).collect(),
        };
        match layout(&wrapped, &groups, Some(1), limit) {
            Ok(frame) if frame.width() <= limit => {
                best = Some(frame);
                lo = mid + 1;
            }
            Err(err) if err.too_tall => lo = mid.saturating_add(1),
            _ => {
                if mid == 1 {
                    break;
                }
                hi = mid - 1;
            }
        }
    }
    best.ok_or_else(|| format!("The {} cannot fit within {limit} columns", graph.kind))
}

fn layout(graph: &Graph, groups: &Groups, gap: Option<i32>, limit: usize) -> LayoutResult<Frame> {
    // Lanes spent on keeping links apart can take a drawing past a limit; packed, it may fit.
    match layout_lanes(graph, groups, gap, false) {
        Ok(frame) if frame.width() <= limit => Ok(frame),
        _ => layout_lanes(graph, groups, gap, true),
    }
}

fn layout_lanes(
    graph: &Graph,
    groups: &Groups,
    gap: Option<i32>,
    pack: bool,
) -> LayoutResult<Frame> {
    if !groups.is_empty() {
        return group::layout_groups(graph, groups, gap, pack);
    }
    let level = Level {
        graph,
        reversed: reverse_back_edges(graph.nodes.len(), &graph.links),
        border: None,
        fixed: HashMap::new(),
        pack,
    };
    Ok(draw_level(&level, gap)?.frame)
}

fn draw_level(level: &Level<'_>, gap_override: Option<i32>) -> LayoutResult<Drawn> {
    let graph = level.graph;
    let across = graph.flow.across();
    let gap = gap_override.unwrap_or(if across { 1 } else { 2 });
    let (rank_limit, line_limit) = if across {
        (MAX_WIDTH as i32, MAX_HEIGHT as i32)
    } else {
        (MAX_HEIGHT as i32, MAX_WIDTH as i32)
    };
    let ranked = assign_ranks(level, rank_limit, line_limit, gap)?;
    let Built {
        mut slots,
        mut hops,
        chains,
        hop_link,
    } = build_slots(level, &ranked.rank);
    let (order, channels, place) = order_ranks(&slots, &hops, ranked.ranks);
    place_slots(level, &mut slots, &mut hops, &hop_link, &order, &place, gap);

    let mut lanes_in = vec![0i32; ranked.ranks];
    let mut routes: Vec<Vec<(i32, i32)>> = vec![Vec::new(); hops.len()];
    let mut detours: Vec<i32> = Vec::new();
    for (r, channel) in channels.iter().enumerate() {
        let shown = |h: &usize| !graph.links[hop_link[*h]].hidden;
        let drawn: Vec<usize> = channel.iter().copied().filter(shown).collect();
        let (lanes, plans) = route(&drawn, &hops, &slots, &mut detours, level.pack);
        let tight = drawn.iter().any(|&h| {
            let (a, b) = hops[h].columns(&slots);
            let link = &graph.links[hop_link[h]];
            a == b && chains[hop_link[h]].len() == 1 && link.head.is_some() && link.tail.is_some()
        });
        lanes_in[r] = if channel.is_empty() {
            // Nothing leaves this rank: the border of a frame, or the last rank of a chart.
            i32::from(across)
        } else if lanes > 0 {
            lanes + 2
        } else if tight {
            2
        } else {
            1
        };
        for (h, plan) in plans {
            routes[h] = plan;
        }
    }

    let mut depth = vec![1i32; ranked.ranks];
    for slot in &slots {
        depth[slot.rank] = depth[slot.rank].max(slot.depth);
    }
    let last = ranked.ranks - 1;
    let title_rank = if graph.flow == Flow::Up { last } else { 0 };
    let border = level.border.as_ref();
    let (wide, tall) = border.map_or((0, 0), |border| title_size(&border.title));
    if !across {
        depth[title_rank] = depth[title_rank].max(tall);
    }
    let mut start = vec![0i32; ranked.ranks];
    for r in 1..ranked.ranks {
        start[r] = start[r - 1] + depth[r - 1] + lanes_in[r - 1];
    }
    let mut length = start[last] + depth[last];
    let mut lowest = slots
        .iter()
        .map(|s| s.minor)
        .chain(detours.iter().copied())
        .min()
        .unwrap_or(0);
    let mut highest = slots
        .iter()
        .map(|s| s.minor + s.size)
        .chain(detours.iter().map(|m| m + 1))
        .max()
        .unwrap_or(1);
    let mut title_at = 2;
    if let Some(border) = border {
        // Columns: a side and a space. Rows: the title above and a side below.
        let (near, far) = if across { (tall, 1) } else { (2, 2) };
        (lowest, highest) = (lowest - near, highest + far);
        let (columns, rows) = (border.least.0.max(wide + 4), border.least.1);
        let (breadth, long) = if across {
            (rows, columns)
        } else {
            (columns, rows)
        };
        let short = (breadth - (highest - lowest)).max(0);
        (lowest, highest) = (lowest - short / 2, highest + short - short / 2);
        // Longer links from the first border and to the last take up spare length.
        let spare = (long - length).max(0);
        start[1..].iter_mut().for_each(|s| *s += spare / 2);
        start[last] += spare - spare / 2;
        length += spare;
        if !across {
            let on_title: Vec<i32> = slots
                .iter()
                .filter(|slot| matches!(slot.kind, Kind::Port) && slot.rank == title_rank)
                .map(|slot| slot.minor - lowest)
                .collect();
            title_at = title_column(wide, &on_title);
            highest = highest.max(lowest + title_at + wide + 2);
        }
    }
    let breadth = highest - lowest;
    let (width, height) = if across {
        (length, breadth)
    } else {
        (breadth, length)
    };
    if width > MAX_WIDTH as i32 || height > MAX_HEIGHT as i32 {
        return Err(LayoutError::bounds(
            graph.kind,
            width as usize,
            height as usize,
        ));
    }

    let (frame, crossed) = render_canvas(&RenderInput {
        level,
        title_at,
        slots: &slots,
        hops: &hops,
        chains: &chains,
        routes: &routes,
        start: &start,
        depth: &depth,
        length,
        lowest,
        width,
        height,
    })?;
    let origins = hops.iter().zip(&hop_link).flat_map(|(hop, &link)| {
        let (a, b) = hop.columns(&slots);
        [((hop.lower, link), a), ((hop.upper, link), b)]
    });
    Ok(Drawn {
        frame,
        ports: border
            .into_iter()
            .flat_map(|border| &border.ports)
            .zip(&slots[graph.nodes.len()..])
            .map(|(&(link, _), slot)| (link, slot.minor - lowest))
            .collect(),
        origins: origins
            .filter(|(key, _)| level.fixed.contains_key(key))
            .collect(),
        crossed,
    })
}

#[cfg(test)]
mod tests {
    use super::{LayoutError, check_text_height, wrap_lines};
    use crate::MAX_HEIGHT;

    #[test]
    fn layout_error_classifies_height_and_width_bounds() {
        let err = LayoutError::from("invalid text".to_owned());
        assert_eq!(err.message, "invalid text");
        assert!(!err.too_tall);

        let tall = LayoutError::bounds("flowchart", crate::MAX_WIDTH, MAX_HEIGHT + 1);
        assert!(tall.too_tall);
        assert!(tall.message.contains("512 columns by 257 rows"));

        let wide = LayoutError::bounds("flowchart", crate::MAX_WIDTH + 1, MAX_HEIGHT + 1);
        assert!(!wide.too_tall);
    }

    #[test]
    fn check_text_height_accepts_exact_limit_and_rejects_one_over() {
        assert!(check_text_height(&"a".repeat(MAX_HEIGHT), 1, "diagram").is_ok());
        assert!(check_text_height(&"a".repeat(MAX_HEIGHT + 1), 1, "diagram").is_err());
    }

    #[test]
    fn wrap_lines_keeps_one_line_for_text_of_only_spaces() {
        // Every family draws a row per wrapped line, so a blank text must keep its row.
        assert_eq!(wrap_lines("          ", 4), [""]);
        assert_eq!(wrap_lines(&" ".repeat(600), 512), [""]);
        assert_eq!(wrap_lines("   ", 3), ["   "]);
        assert_eq!(wrap_lines("", 3), [""]);
        // Text with words is wrapped as before.
        assert_eq!(wrap_lines("ab cd", 3), ["ab", "cd"]);
        assert_eq!(wrap_lines("abcdefg", 3), ["abc", "def", "g"]);
        assert_eq!(wrap_lines("ab", 0), ["a", "b"]);
    }
}
