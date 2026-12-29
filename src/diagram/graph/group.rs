// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Titled frames round groups of boxes.
//!
//! Each group is laid out on its own and set in the layout around it as one box, so nothing else
//! can land inside its frame. A link that crosses a frame is drawn in parts, one each side of the
//! border, which meet at a port: a place on the border kept for that link.

use super::rank::{Level, reverse_back_edges, side};
use super::{BoxNode, Edge, Flow, Graph, Groups, LayoutResult, draw_level};
use crate::Frame;
use std::collections::HashMap;

/// Layouts tried for a chart with links across frames. Each after the first orders every frame's
/// ports by where the last one brought their links from, and the one with the fewest crossings
/// is kept.
const ROUNDS: usize = 3;

/// A link's end at a group: on the frame itself, or on a node somewhere inside it.
#[derive(Clone, Copy)]
struct Port {
    link: usize,
    inside: Option<usize>,
    /// The link comes in at the side the ranks start from.
    enters: bool,
    /// The link joins the group to a node in it, so it is drawn whole inside the frame.
    whole: bool,
}

/// What a level needs beyond its boxes and links when it is drawn in a frame.
pub(super) struct Border {
    pub(super) title: Vec<String>,
    /// The link through each port, and whether the port is on the side the ranks start from.
    pub(super) ports: Vec<(usize, bool)>,
    /// The fewest columns and rows the frame may take.
    pub(super) least: (i32, i32),
}

/// The columns a title takes in a border, with a space each side, and its rows.
pub(super) fn title_size(title: &[String]) -> (i32, i32) {
    match title.iter().map(String::len).max() {
        None | Some(0) => (0, 1),
        Some(wide) => (wide as i32 + 2, title.len() as i32),
    }
}

/// The first column where a title `wide` columns across clears each port in `taken`, and a `-`
/// parts it from the one before.
pub(super) fn title_column(wide: i32, taken: &[i32]) -> i32 {
    std::iter::once(2)
        .chain(taken.iter().map(|port| port + 2))
        .filter(|x| taken.iter().all(|port| port + 1 < *x || *port >= x + wide))
        .min()
        .unwrap_or(2)
}

/// A level as drawn: its picture, how far along the border each link in `Border::ports` meets it,
/// where each link into one of its groups comes from, by box and link, and how many link cells
/// cross.
pub(super) struct Drawn {
    pub(super) frame: Frame,
    pub(super) ports: Vec<(usize, i32)>,
    pub(super) origins: Vec<((usize, usize), i32)>,
    pub(super) crossed: usize,
}

struct Nest<'a> {
    graph: &'a Graph,
    groups: &'a Groups,
    /// The group each node is directly inside.
    home: Vec<Option<usize>>,
    /// The links each level draws between 2 of its own nodes, by the group it is inside.
    links: HashMap<Option<usize>, Vec<usize>>,
    /// The links between a group and a node inside it.
    inward: HashMap<usize, Vec<usize>>,
    /// Where the last round brought each link to a group's port from.
    origins: HashMap<(usize, usize), i32>,
    gap: Option<i32>,
    pack: bool,
}

/// `graph` with each group in `groups` drawn as a frame round its members.
pub(super) fn layout_groups(
    graph: &Graph,
    groups: &Groups,
    gap: Option<i32>,
    pack: bool,
) -> LayoutResult<Frame> {
    let mut home = vec![None; graph.nodes.len()];
    for (&group, item) in groups {
        for &member in &item.members {
            home[member] = Some(group);
        }
    }
    let mut nest = Nest {
        graph,
        groups,
        home,
        links: HashMap::new(),
        inward: HashMap::new(),
        origins: HashMap::new(),
        gap,
        pack,
    };
    for (index, link) in graph.links.iter().enumerate() {
        let (from, to) = (nest.path(link.from), nest.path(link.to));
        let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
        let level = shared.checked_sub(1).map(|last| from[last]);
        match level {
            Some(group) if shared == from.len().min(to.len()) => {
                nest.inward.entry(group).or_default().push(index);
            }
            _ => nest.links.entry(level).or_default().push(index),
        }
    }
    let mut best: Option<(usize, Frame)> = None;
    for _ in 0..ROUNDS {
        let mut origins = HashMap::new();
        let (drawn, crossed) = nest.draw(None, graph.flow, &[], (0, 0), &mut origins)?;
        if best.as_ref().is_none_or(|(least, _)| crossed < *least) {
            best = Some((crossed, drawn.frame));
        }
        if crossed == 0 {
            break;
        }
        nest.origins = origins;
    }
    let (_, frame) = best.ok_or("no layout was drawn".to_owned())?;
    Ok(frame)
}

impl Nest<'_> {
    /// The groups round `node`, the outermost first, then `node`.
    fn path(&self, node: usize) -> Vec<usize> {
        let mut path = vec![node];
        while let Some(group) = self.home[path[path.len() - 1]] {
            path.push(group);
        }
        path.reverse();
        path
    }

    /// The node directly inside `level` that is `node` or holds it.
    fn lift(&self, mut node: usize, level: Option<usize>) -> usize {
        while self.home[node] != level {
            node = self.home[node].expect("a node inside the level");
        }
        node
    }

    /// The nodes directly inside `level`, in the order the source first names them.
    fn nodes(&self, level: Option<usize>) -> Vec<usize> {
        let Some(group) = level else {
            return (0..self.home.len())
                .filter(|node| self.home[*node].is_none())
                .collect();
        };
        let mut members = self.groups[&group].members.clone();
        members.sort_unstable();
        members
    }

    /// Draw what is directly inside `level`, with the crossings in it and in its groups.
    fn draw(
        &self,
        level: Option<usize>,
        flow: Flow,
        ports: &[Port],
        least: (i32, i32),
        origins: &mut HashMap<(usize, usize), i32>,
    ) -> LayoutResult<(Drawn, usize)> {
        let nodes = self.nodes(level);
        let place: HashMap<usize, usize> = nodes.iter().copied().zip(0..).collect();
        let mut ids = self.links.get(&level).cloned().unwrap_or_default();
        let mut links: Vec<Edge> = ids
            .iter()
            .map(|&id| {
                let link = &self.graph.links[id];
                let (from, to) = (self.lift(link.from, level), self.lift(link.to, level));
                Edge {
                    from: place[&from],
                    to: place[&to],
                    // Where the link goes on inside a frame, its mark is drawn there.
                    head: link.head.filter(|_| to == link.to),
                    tail: link.tail.filter(|_| from == link.from),
                    ..link.clone()
                }
            })
            .collect();
        let mut reversed = reverse_back_edges(nodes.len(), &links);
        let mut meets = self.meets(level, &ids, &reversed, ports);

        let mut boxes = Vec::with_capacity(nodes.len());
        let mut offsets = HashMap::new();
        let mut crossed = 0;
        for &node in &nodes {
            if !self.groups.contains_key(&node) {
                boxes.push(self.graph.nodes[node].clone());
                continue;
            }
            let met = meets.remove(&node).unwrap_or_default();
            let (drawn, inside) = self.draw_group(node, flow, met, origins)?;
            crossed += inside;
            for (port, offset) in drawn.ports {
                offsets.insert((node, port), offset);
            }
            boxes.push(BoxNode {
                sections: Vec::new(),
                self_loop: self.graph.nodes[node].self_loop.clone(),
                body: drawn.frame.text().lines().map(str::to_owned).collect(),
            });
        }

        for (port, outer) in ports.iter().zip(nodes.len()..) {
            let Some(end) = port.inside else { continue };
            let node = self.lift(end, level);
            let inner = place[&node];
            let link = &self.graph.links[port.link];
            let (at_end, at_frame) = if end == link.to {
                (link.head, link.tail)
            } else {
                (link.tail, link.head)
            };
            let at_end = at_end.filter(|_| node == end);
            let at_frame = at_frame.filter(|_| port.whole);
            ids.push(port.link);
            reversed.push(false);
            let (from, to, tail, head) = if port.enters {
                (outer, inner, at_frame, at_end)
            } else {
                (inner, outer, at_end, at_frame)
            };
            // The text of a link that goes on outside is drawn there.
            let (text, length) = if port.whole {
                (link.text.clone(), link.length)
            } else {
                (Vec::new(), 1)
            };
            links.push(Edge {
                from,
                to,
                text,
                head,
                tail,
                dotted: link.dotted,
                length,
                hidden: link.hidden,
            });
        }
        let mut fixed = HashMap::new();
        for (index, (id, link)) in ids.iter().zip(&links).enumerate() {
            for end in [link.from, link.to] {
                let node = nodes.get(end).copied().unwrap_or(usize::MAX);
                if let Some(&offset) = offsets.get(&(node, *id)) {
                    fixed.insert((end, index), offset);
                }
            }
        }
        let graph = Graph {
            kind: level.map_or(self.graph.kind, |_| "subgraph"),
            flow,
            nodes: boxes,
            links,
        };
        let drawn = draw_level(
            &Level {
                graph: &graph,
                reversed,
                border: level.map(|group| Border {
                    title: self.graph.nodes[group].sections.concat(),
                    ports: ports.iter().map(|port| (port.link, port.enters)).collect(),
                    least,
                }),
                fixed,
                pack: self.pack,
            },
            self.gap,
        )?;
        for &((node, index), origin) in &drawn.origins {
            origins.insert((nodes[node], ids[index]), origin);
        }
        crossed += drawn.crossed;
        Ok((drawn, crossed))
    }

    /// The link ends at each node of `level`: those of its own links, `ids`, each drawn the way
    /// `reversed` says, and those of the links that come in through `ports`.
    fn meets(
        &self,
        level: Option<usize>,
        ids: &[usize],
        reversed: &[bool],
        ports: &[Port],
    ) -> HashMap<usize, Vec<Port>> {
        let mut meets: HashMap<usize, Vec<Port>> = HashMap::new();
        let own = ids.iter().zip(reversed).flat_map(|(&id, &back)| {
            let link = &self.graph.links[id];
            [(id, link.from, back), (id, link.to, !back)]
        });
        let through = ports
            .iter()
            .filter_map(|port| Some((port.link, port.inside?, port.enters)));
        for (link, end, enters) in own.chain(through) {
            let node = self.lift(end, level);
            meets.entry(node).or_default().push(Port {
                link,
                inside: (end != node).then_some(end),
                enters,
                whole: false,
            });
        }
        meets
    }

    /// Draw the frame of `node`, whose links end at `met`, for a layout running along `flow`.
    fn draw_group(
        &self,
        node: usize,
        flow: Flow,
        mut met: Vec<Port>,
        origins: &mut HashMap<(usize, usize), i32>,
    ) -> LayoutResult<(Drawn, usize)> {
        for &id in self.inward.get(&node).into_iter().flatten() {
            let link = &self.graph.links[id];
            let enters = link.from == node;
            met.push(Port {
                link: id,
                inside: Some(if enters { link.to } else { link.from }),
                enters,
                whole: true,
            });
        }
        if met.iter().any(|port| port.inside.is_some()) {
            met.sort_by_key(|port| self.origins.get(&(node, port.link)));
            return self.draw(Some(node), flow, &met, (0, 0), origins);
        }
        // As in Mermaid, a group no link reaches into runs `LR` in a `TB` layout and `TB` in any
        // other unless it names a direction. Its links are spread along its sides, as on any box.
        let entering = met.iter().filter(|port| port.enters).count();
        let ends = entering.max(met.len() - entering);
        let mut least = side(0, ends);
        let on_title = met.iter().any(|port| {
            let link = &self.graph.links[port.link];
            let mark = if link.to == node {
                link.head
            } else {
                link.tail
            };
            mark.is_none() && port.enters != (flow == Flow::Up)
        });
        if on_title && !flow.across() {
            // Room for the title left of the links that meet the border it is in.
            let title = title_size(&self.graph.nodes[node].sections[0]).0;
            least = 2 * (title + ends as i32 + 3);
        }
        let least = if flow.across() {
            (0, least)
        } else {
            (least, 0)
        };
        let own = self.groups[&node].flow.unwrap_or(flow.turned());
        self.draw(Some(node), own, &[], least, origins)
    }
}

#[cfg(test)]
mod tests {
    use super::title_column;

    #[test]
    fn a_title_clears_every_port_with_a_dash_between() {
        for (ports, column) in [
            (&[][..], 2),
            (&[6], 2),
            (&[5], 7),
            (&[1], 3),
            // Past the first port, the title would touch the second.
            (&[3, 4], 6),
            (&[3, 9], 5),
        ] {
            assert_eq!(title_column(4, ports), column, "{ports:?}");
        }
    }
}
