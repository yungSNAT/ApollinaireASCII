// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Cycle breaking, longest-path ranking, crossing minimisation and coordinate placement.

use super::group::Border;
use super::{BoxNode, Edge, EndMark, Graph, Hop, Kind, LayoutError, LayoutResult, Slot};
use crate::{MAX_HEIGHT, MAX_WIDTH};
use std::collections::{HashMap, VecDeque};

/// Barycentre sweeps, alternately down and up the ranks.
const SWEEPS: usize = 8;

/// Port offsets for `count` links on a side `size` cells long: 2 apart, centred.
fn port(size: i32, count: usize, index: usize) -> i32 {
    (size - 1 - 2 * (count as i32 - 1).max(0)) / 2 + 2 * index as i32
}

/// The smallest side, from `least`, that holds `count` ports inside its corners, with a `-`
/// between a corner and the nearest port when there are several.
pub(super) fn side(least: i32, count: usize) -> i32 {
    let margin = if count > 1 { 2 } else { 1 };
    let mut size = least;
    while count > 0
        && (port(size, count, 0) < margin || port(size, count, count - 1) > size - 1 - margin)
    {
        size += 1;
    }
    size
}

/// One layout: a whole chart, or what is directly inside one group.
pub(super) struct Level<'a> {
    /// Links past the last box end at the ports of `border`, numbered on from the boxes.
    pub(super) graph: &'a Graph,
    pub(super) reversed: Vec<bool>,
    pub(super) border: Option<Border>,
    /// Where links meet a group's box, by box and link; other links are spread along a side.
    pub(super) fixed: HashMap<(usize, usize), i32>,
    /// Whether links take the first lane with room, not the one that keeps them apart.
    pub(super) pack: bool,
}

/// The side of `item` that `ports` links meet. A group is drawn with room for its own.
fn port_side(item: &BoxNode, across: bool, ports: usize) -> i32 {
    side(
        item.box_minor(across),
        if item.is_drawn() { 0 } else { ports },
    )
}

fn too_big(kind: &str, needed: i32, columns: bool) -> LayoutError {
    let (unit, limit) = if columns {
        ("columns", MAX_WIDTH)
    } else {
        ("rows", MAX_HEIGHT)
    };
    LayoutError {
        message: format!("The {kind} needs at least {needed} {unit}; the limit is {limit}"),
        too_tall: !columns,
    }
}

/// The room a link's text takes across the flow and along it.
fn text_size(link: &Edge, across: bool) -> (i32, i32) {
    let wide = link.text.iter().map(String::len).max().unwrap_or(0) as i32;
    let tall = link.text.len() as i32;
    if !across {
        return (wide, tall);
    }
    // A mark that is a letter would read as part of the text beside it.
    let letter = |mark| {
        matches!(
            mark,
            Some(EndMark::Aggregation | EndMark::Circle | EndMark::Cross)
        )
    };
    let spaces = 2 * i32::from(letter(link.head) || letter(link.tail));
    (tall, wide + spaces)
}

pub(super) fn reverse_back_edges(nodes: usize, links: &[Edge]) -> Vec<bool> {
    let mut outs = vec![Vec::new(); nodes];
    for (index, link) in links.iter().enumerate() {
        outs[link.from].push(index);
    }
    let mut reversed = vec![false; links.len()];
    let mut state = vec![0u8; nodes];
    for root in 0..nodes {
        if state[root] != 0 {
            continue;
        }
        state[root] = 1;
        let mut stack = vec![(root, 0)];
        while let Some((node, next)) = stack.last_mut() {
            if let Some(&index) = outs[*node].get(*next) {
                *next += 1;
                let to = links[index].to;
                match state[to] {
                    0 => {
                        state[to] = 1;
                        stack.push((to, 0));
                    }
                    1 => reversed[index] = true,
                    _ => {}
                }
            } else {
                state[*node] = 2;
                stack.pop();
            }
        }
    }
    reversed
}

pub(super) struct Ranked {
    pub(super) rank: Vec<usize>,
    pub(super) ranks: usize,
}

struct BoundsCheck<'a> {
    graph: &'a Graph,
    rank: &'a [usize],
    ranks: usize,
    arriving: &'a [usize],
    leaving: &'a [usize],
    reversed: &'a [bool],
    framed: bool,
    gap: i32,
    rank_limit: i32,
    line_limit: i32,
}

pub(super) fn assign_ranks(
    level: &Level<'_>,
    rank_limit: i32,
    line_limit: i32,
    gap: i32,
) -> LayoutResult<Ranked> {
    let (graph, reversed) = (level.graph, &level.reversed[..]);
    let across = graph.flow.across();
    let nodes = graph.nodes.len();
    // The links to ports, which come last, do not move a box.
    let inner = graph
        .links
        .partition_point(|link| link.from.max(link.to) < nodes);
    let links = &graph.links[..inner];
    let ends = |index: usize| {
        let link = &links[index];
        if reversed[index] {
            (link.to, link.from)
        } else {
            (link.from, link.to)
        }
    };
    let span = |index: usize| {
        let link = &graph.links[index];
        link.length + usize::from(!link.text.is_empty())
    };
    if let Some(needed) = (0..graph.links.len())
        .map(|index| 2 * span(index) as i32 + 1)
        .max()
        .filter(|needed| *needed > rank_limit)
    {
        return Err(too_big(graph.kind, needed, across));
    }
    let mut downs = vec![Vec::new(); nodes];
    let mut waiting = vec![0usize; nodes];
    for index in 0..links.len() {
        let (upper, lower) = ends(index);
        downs[upper].push(index);
        waiting[lower] += 1;
    }
    let arriving = waiting.clone();
    let leaving: Vec<usize> = downs.iter().map(Vec::len).collect();
    let sources: Vec<bool> = waiting.iter().map(|w| *w == 0).collect();
    let mut rank = vec![0usize; nodes];
    let mut ready: VecDeque<usize> = (0..nodes).filter(|n| waiting[*n] == 0).collect();
    while let Some(node) = ready.pop_front() {
        for &index in &downs[node] {
            let lower = ends(index).1;
            rank[lower] = rank[lower].max(rank[node] + span(index));
            waiting[lower] -= 1;
            if waiting[lower] == 0 {
                ready.push_back(lower);
            }
        }
    }
    for node in (0..nodes).filter(|n| sources[*n] && !downs[*n].is_empty()) {
        rank[node] = downs[node]
            .iter()
            .map(|&index| rank[ends(index).1] - span(index))
            .min()
            .unwrap_or_default();
    }
    let mut ranks = rank.iter().max().copied().unwrap_or_default() + 1;
    if let Some(border) = &level.border {
        // The border takes the first rank and the last, far enough out for the links to its ports.
        let first = (inner..graph.links.len())
            .filter(|&index| graph.links[index].from >= nodes)
            .map(|index| span(index).saturating_sub(rank[graph.links[index].to]))
            .fold(1, usize::max);
        rank.iter_mut().for_each(|r| *r += first);
        let last = (inner..graph.links.len())
            .filter(|&index| graph.links[index].to >= nodes)
            .map(|index| rank[graph.links[index].from] + span(index))
            .fold(ranks + first, usize::max);
        let port = |&(_, enters): &(usize, bool)| if enters { 0 } else { last };
        rank.extend(border.ports.iter().map(port));
        ranks = last + 1;
    }
    let needed = 2 * ranks as i32 - 1;
    if needed > rank_limit {
        return Err(too_big(graph.kind, needed, across));
    }
    preflight_bounds(&BoundsCheck {
        graph,
        rank: &rank,
        ranks,
        arriving: &arriving,
        leaving: &leaving,
        reversed,
        framed: level.border.is_some(),
        gap,
        rank_limit,
        line_limit,
    })?;
    Ok(Ranked { rank, ranks })
}

fn preflight_bounds(check: &BoundsCheck<'_>) -> LayoutResult<()> {
    let across = check.graph.flow.across();
    let mut depth = vec![1i32; check.ranks];
    let mut line = vec![0i32; check.ranks];
    let mut count = vec![0i32; check.ranks];
    for (node, item) in check.graph.nodes.iter().enumerate() {
        let ports = check.arriving[node].max(check.leaving[node]);
        let size = port_side(item, across, ports) + item.loop_extra_minor(across);
        depth[check.rank[node]] = depth[check.rank[node]].max(item.box_depth(across));
        line[check.rank[node]] += size;
        count[check.rank[node]] += 1;
    }
    for (index, link) in check.graph.links.iter().enumerate() {
        let (upper, lower) = if check.reversed[index] {
            (link.to, link.from)
        } else {
            (link.from, link.to)
        };
        let (first, last) = (check.rank[upper] + 1, check.rank[lower]);
        line[first..last].iter_mut().for_each(|l| *l += 1);
        count[first..last].iter_mut().for_each(|c| *c += 1);
        let (size, along) = text_size(link, across);
        line[first] += (size - 1).max(0);
        depth[first] = depth[first].max(along);
    }
    let gaps = check.ranks as i32 - if check.framed { 3 } else { 1 };
    let along: i32 = depth.iter().sum::<i32>() + gaps;
    if along > check.rank_limit {
        return Err(too_big(check.graph.kind, along, across));
    }
    if let Some(widest) = (0..check.ranks)
        .map(|r| line[r] + check.gap * (count[r] - 1))
        .max()
        .filter(|w| *w > check.line_limit)
    {
        return Err(too_big(check.graph.kind, widest, !across));
    }
    Ok(())
}

pub(super) struct Built {
    pub(super) slots: Vec<Slot>,
    pub(super) hops: Vec<Hop>,
    pub(super) chains: Vec<Vec<usize>>,
    pub(super) hop_link: Vec<usize>,
}

pub(super) fn build_slots(level: &Level<'_>, rank: &[usize]) -> Built {
    let (graph, reversed) = (level.graph, &level.reversed);
    let across = graph.flow.across();
    let mut slots: Vec<Slot> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(node, item)| Slot {
            kind: Kind::Node(node),
            rank: rank[node],
            minor: 0,
            size: 0,
            port_size: 0,
            depth: item.box_depth(across),
            seats: 1,
            ins: Vec::new(),
            outs: Vec::new(),
        })
        .collect();
    slots.extend((graph.nodes.len()..rank.len()).map(|port| Slot {
        kind: Kind::Port,
        rank: rank[port],
        minor: 0,
        size: 1,
        port_size: 1,
        depth: 1,
        seats: 1,
        ins: Vec::new(),
        outs: Vec::new(),
    }));
    let mut hops = Vec::new();
    let mut chains = Vec::with_capacity(graph.links.len());
    let mut hop_link = Vec::new();
    for (index, link) in graph.links.iter().enumerate() {
        let (upper, lower) = if reversed[index] {
            (link.to, link.from)
        } else {
            (link.from, link.to)
        };
        let mut chain = Vec::new();
        let mut previous = upper;
        for r in rank[upper] + 1..=rank[lower] {
            let slot = if r == rank[lower] {
                lower
            } else {
                let (kind, (size, depth)) = if !link.text.is_empty() && r == rank[upper] + 1 {
                    (Kind::Text(index), text_size(link, across))
                } else {
                    (Kind::Pass, (1, 1))
                };
                slots.push(Slot {
                    kind,
                    rank: r,
                    minor: 0,
                    size,
                    port_size: size,
                    depth,
                    seats: 1,
                    ins: Vec::new(),
                    outs: Vec::new(),
                });
                slots.len() - 1
            };
            slots[previous].outs.push(hops.len());
            slots[slot].ins.push(hops.len());
            chain.push(hops.len());
            hop_link.push(index);
            hops.push(Hop {
                upper: previous,
                lower: slot,
                exit: 0,
                entry: 0,
                exit_seat: 0,
                entry_seat: 0,
            });
            previous = slot;
        }
        chains.push(chain);
    }
    seat_ports(level, &mut slots, &mut hops, &hop_link);
    Built {
        slots,
        hops,
        chains,
        hop_link,
    }
}

/// Number the ports on each group's sides, so that links are ordered by the port they meet.
fn seat_ports(level: &Level<'_>, slots: &mut [Slot], hops: &mut [Hop], hop_link: &[usize]) {
    for (node, slot) in slots.iter_mut().enumerate().take(level.graph.nodes.len()) {
        let offset = |h: &usize| level.fixed.get(&(node, hop_link[*h]));
        slot.ins.sort_by_key(offset);
        slot.outs.sort_by_key(offset);
        if slot
            .ins
            .iter()
            .chain(&slot.outs)
            .any(|h| offset(h).is_some())
        {
            slot.seats = slot.ins.len().max(slot.outs.len());
            for (seat, &h) in slot.ins.iter().enumerate() {
                hops[h].entry_seat = seat;
            }
            for (seat, &h) in slot.outs.iter().enumerate() {
                hops[h].exit_seat = seat;
            }
        }
    }
}

fn number_order(order: &[Vec<usize>], slots: &[Slot], place: &mut [usize]) {
    for rank in order {
        let mut position = 0;
        for &slot in rank {
            place[slot] = position;
            position += slots[slot].seats;
        }
    }
}

fn fenwick_add(bit: &mut [usize], mut index: usize) {
    while index < bit.len() {
        bit[index] += 1;
        let parent = index + index.isolate_lowest_one();
        debug_assert!(parent > index);
        index = parent;
    }
}

fn fenwick_sum(bit: &[usize], mut index: usize) -> usize {
    let mut sum = 0;
    while index != 0 {
        sum += bit[index];
        let prefix = index - index.isolate_lowest_one();
        debug_assert!(prefix < index);
        index = prefix;
    }
    sum
}

fn channel_crossings(ends: &mut [(usize, usize)], bit: &mut Vec<usize>) -> usize {
    ends.sort_unstable_by_key(|&(upper, _)| upper);
    let mut max_lower = 0;
    for &(_, lower) in &*ends {
        max_lower = max_lower.max(lower);
    }
    bit.clear();
    bit.resize(max_lower + 2, 0);
    let mut crossed = 0usize;
    let mut inserted = 0usize;
    for group in ends.chunk_by(|a, b| a.0 == b.0) {
        // Query before inserting so edges sharing a source never cross each other.
        for &(_, lower) in group {
            crossed += inserted - fenwick_sum(bit, lower + 1);
        }
        for &(_, lower) in group {
            fenwick_add(bit, lower + 1);
        }
        inserted += group.len();
    }
    crossed
}

fn count_crossings(channels: &[Vec<usize>], hops: &[Hop], place: &[usize]) -> usize {
    let mut ends = Vec::new();
    let mut bit = Vec::new();
    let mut total = 0;
    for channel in channels {
        if channel.len() < 2 {
            continue;
        }
        ends.clear();
        ends.extend(channel.iter().map(|&h| hops[h].seats(place)));
        total += channel_crossings(&mut ends, &mut bit);
    }
    total
}

pub(super) fn order_ranks(
    slots: &[Slot],
    hops: &[Hop],
    ranks: usize,
) -> (Vec<Vec<usize>>, Vec<Vec<usize>>, Vec<usize>) {
    let mut order: Vec<Vec<usize>> = vec![Vec::new(); ranks];
    for (index, slot) in slots.iter().enumerate() {
        order[slot.rank].push(index);
    }
    let mut channels: Vec<Vec<usize>> = vec![Vec::new(); ranks];
    for (index, hop) in hops.iter().enumerate() {
        channels[slots[hop.upper].rank].push(index);
    }
    // Ports are made in the order the layout outside brings their links in, so 2 that change
    // places cross there.
    let ports: Vec<Vec<usize>> = [0, ranks - 1]
        .map(|r| {
            let port = |slot: &usize| matches!(slots[*slot].kind, Kind::Port);
            order[r].iter().copied().filter(port).collect()
        })
        .into();
    let crossings = |place: &[usize]| {
        let outside = ports.iter().map(|side| {
            let mut ends: Vec<_> = side.iter().map(|&slot| (slot, place[slot])).collect();
            channel_crossings(&mut ends, &mut Vec::new())
        });
        count_crossings(&channels, hops, place) + outside.sum::<usize>()
    };
    let mut place = vec![0usize; slots.len()];
    number_order(&order, slots, &mut place);
    let mut best = (crossings(&place), order.clone());
    for sweep in 0..SWEEPS {
        let down = sweep % 2 == 0;
        let sequence: Vec<usize> = if down {
            (1..ranks).collect()
        } else {
            (0..ranks.saturating_sub(1)).rev().collect()
        };
        for r in sequence {
            let mut keyed: Vec<(f64, usize)> = order[r]
                .iter()
                .map(|&slot| {
                    let near: Vec<usize> = if down {
                        slots[slot]
                            .ins
                            .iter()
                            .map(|&h| hops[h].seats(&place).0)
                            .collect()
                    } else {
                        slots[slot]
                            .outs
                            .iter()
                            .map(|&h| hops[h].seats(&place).1)
                            .collect()
                    };
                    let key = if near.is_empty() {
                        place[slot] as f64
                    } else {
                        near.iter().sum::<usize>() as f64 / near.len() as f64
                    };
                    (key, slot)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            order[r] = keyed.into_iter().map(|(_, slot)| slot).collect();
            number_order(&order, slots, &mut place);
        }
        let crossed = crossings(&place);
        if crossed < best.0 {
            best = (crossed, order.clone());
        }
    }
    let order = best.1;
    number_order(&order, slots, &mut place);
    (order, channels, place)
}

pub(super) fn place_slots(
    level: &Level<'_>,
    slots: &mut [Slot],
    hops: &mut [Hop],
    hop_link: &[usize],
    order: &[Vec<usize>],
    place: &[usize],
    gap: i32,
) {
    let graph = level.graph;
    let across = graph.flow.across();
    // A link that is not drawn takes no port, but its boxes still line up.
    let hidden = |h: usize| graph.links[hop_link[h]].hidden;
    for slot in slots.iter_mut() {
        slot.ins
            .sort_by_key(|&h| (hidden(h), hops[h].seats(place).0));
        slot.outs
            .sort_by_key(|&h| (hidden(h), hops[h].seats(place).1));
        let ports = |side: &[usize]| side.iter().filter(|&&h| !hidden(h)).count();
        let (ins, outs) = (ports(&slot.ins), ports(&slot.outs));
        if let Kind::Node(node) = slot.kind {
            let item = &graph.nodes[node];
            slot.port_size = port_side(item, across, ins.max(outs));
            slot.size = slot.port_size + item.loop_extra_minor(across);
        }
        let centre = |h: usize, count: usize, index: usize| match slot.kind {
            Kind::Node(node) if index < count => {
                let fixed = level.fixed.get(&(node, hop_link[h])).copied();
                fixed.unwrap_or_else(|| port(slot.port_size, count, index))
            }
            _ => (slot.size - 1) / 2,
        };
        for (index, &h) in slot.ins.iter().enumerate() {
            hops[h].entry = centre(h, ins, index);
        }
        for (index, &h) in slot.outs.iter().enumerate() {
            hops[h].exit = centre(h, outs, index);
        }
    }
    let ranks = order.len();
    for down in [true, false] {
        let sequence: Vec<usize> = if down {
            (0..ranks).collect()
        } else {
            (0..ranks.saturating_sub(1)).rev().collect()
        };
        for r in sequence {
            let mut end = -gap;
            for &slot in &order[r] {
                let (near, own): (Vec<i32>, Vec<i32>) = if down {
                    slots[slot]
                        .ins
                        .iter()
                        .map(|&h| (slots[hops[h].upper].minor + hops[h].exit, hops[h].entry))
                        .unzip()
                } else {
                    slots[slot]
                        .outs
                        .iter()
                        .map(|&h| (slots[hops[h].lower].minor + hops[h].entry, hops[h].exit))
                        .unzip()
                };
                let wanted = if near.is_empty() {
                    if down { end + gap } else { slots[slot].minor }
                } else {
                    (near.iter().sum::<i32>() - own.iter().sum::<i32>())
                        .div_euclid(near.len() as i32)
                };
                let minor = wanted.max(end + gap);
                slots[slot].minor = minor;
                end = minor + slots[slot].size;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naive_crossings(channels: &[Vec<usize>], hops: &[Hop], place: &[usize]) -> usize {
        channels
            .iter()
            .map(|channel| {
                let ends: Vec<(usize, usize)> = channel
                    .iter()
                    .map(|&h| (place[hops[h].upper], place[hops[h].lower]))
                    .collect();
                let mut crossed = 0;
                for (i, a) in ends.iter().enumerate() {
                    for b in &ends[i + 1..] {
                        if (a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1) {
                            crossed += 1;
                        }
                    }
                }
                crossed
            })
            .sum()
    }

    fn make_graph(edges: &[(usize, usize)]) -> (Vec<usize>, Vec<Hop>, Vec<usize>) {
        let max_node = edges
            .iter()
            .flat_map(|&(u, l)| [u, l])
            .max()
            .map_or(0, |m| m + 1);
        let hops: Vec<Hop> = edges
            .iter()
            .map(|&(upper, lower)| Hop {
                upper,
                lower,
                exit: 0,
                exit_seat: 0,
                entry_seat: 0,
                entry: 0,
            })
            .collect();
        let channel: Vec<usize> = (0..hops.len()).collect();
        let place: Vec<usize> = (0..max_node).collect();
        (channel, hops, place)
    }

    #[test]
    fn count_crossings_handles_empty_single_stars_duplicates_and_boundaries() {
        assert_eq!(count_crossings(&[], &[], &[]), 0);
        assert_eq!(count_crossings(&[vec![]], &[], &[]), 0);

        let (ch, hops, place) = make_graph(&[(0, 1)]);
        assert_eq!(count_crossings(&[ch], &hops, &place), 0);

        // Two crossing edges (also kills `len < 2` -> `len <= 2` and `max_lower + 2` -> `+ 1`).
        let (ch, hops, place) = make_graph(&[(0, 5), (1, 0)]);
        assert_eq!(count_crossings(&[ch], &hops, &place), 1);

        // Shared-upper star with descending lowers must not cross (kills missing group batching).
        let (ch, hops, place) = make_graph(&[(0, 4), (0, 3), (0, 1), (0, 0)]);
        assert_eq!(count_crossings(&[ch], &hops, &place), 0);

        // Shared-lower star must not cross (kills `lower + 1` -> `lower` off-by-one).
        let (ch, hops, place) = make_graph(&[(0, 2), (1, 2), (3, 2)]);
        assert_eq!(count_crossings(&[ch], &hops, &place), 0);

        // Duplicate/parallel edges keep multiplicity when crossing another edge.
        let (ch, hops, place) = make_graph(&[(0, 3), (0, 3), (1, 1), (1, 1), (2, 0)]);
        let expected = naive_crossings(std::slice::from_ref(&ch), &hops, &place);
        assert_eq!(expected, 8);
        assert_eq!(count_crossings(&[ch], &hops, &place), expected);
    }

    #[test]
    fn count_crossings_matches_complete_bipartite_formula_and_resets_between_channels() {
        let m = 7usize;
        let n = 9usize;
        let mut edges = Vec::new();
        for u in 0..m {
            for l in 0..n {
                edges.push((u, l));
            }
        }
        let (ch, hops, place) = make_graph(&edges);
        let expected = (m * (m - 1) / 2) * (n * (n - 1) / 2);
        assert_eq!(count_crossings(&[ch], &hops, &place), expected);

        // Second channel is smaller than the first to prove BIT state resets cleanly.
        let hops = vec![
            Hop {
                upper: 0,
                lower: 12,
                exit: 0,
                exit_seat: 0,
                entry_seat: 0,
                entry: 0,
            },
            Hop {
                upper: 1,
                lower: 0,
                exit: 0,
                exit_seat: 0,
                entry_seat: 0,
                entry: 0,
            },
            Hop {
                upper: 0,
                lower: 1,
                exit: 0,
                exit_seat: 0,
                entry_seat: 0,
                entry: 0,
            },
            Hop {
                upper: 0,
                lower: 2,
                exit: 0,
                exit_seat: 0,
                entry_seat: 0,
                entry: 0,
            },
            Hop {
                upper: 2,
                lower: 0,
                exit: 0,
                exit_seat: 0,
                entry_seat: 0,
                entry: 0,
            },
        ];
        let place: Vec<usize> = (0..13).collect();
        let channels = vec![vec![0, 1], vec![2], vec![3, 4], vec![]];
        assert_eq!(
            count_crossings(&channels, &hops, &place),
            naive_crossings(&channels, &hops, &place)
        );
        assert_eq!(count_crossings(&channels, &hops, &place), 2);
    }

    #[test]
    fn count_crossings_matches_naive_across_random_multichannel_graphs() {
        let mut seed = 0x51a7_c0de_9e37_79b9u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as usize
        };
        for _ in 0..64 {
            let nodes = 2 + next() % 30;
            let place: Vec<usize> = (0..nodes).map(|_| next() % (nodes + 5)).collect();
            let channel_count = 1 + next() % 5;
            let mut hops = Vec::new();
            let mut channels = vec![Vec::new(); channel_count];
            for ch in &mut channels {
                let edge_count = next() % 28;
                for _ in 0..edge_count {
                    ch.push(hops.len());
                    hops.push(Hop {
                        upper: next() % nodes,
                        lower: next() % nodes,
                        exit: 0,
                        exit_seat: 0,
                        entry_seat: 0,
                        entry: 0,
                    });
                }
            }
            let got = count_crossings(&channels, &hops, &place);
            let want = naive_crossings(&channels, &hops, &place);
            assert_eq!(got, want, "crossing count diverged from naive reference");
        }
    }
}
