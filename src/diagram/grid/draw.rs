// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Edge label placement and canvas rendering for grid diagrams.

use super::{BoxItem, CellGrid, EndMark, Rect, Stroke};
use crate::{Canvas, Result};
use std::cmp::Reverse;

/// Cells of boxes, of other labels, of edge endpoints, of other links and of its own link
/// that a label covers.
type LabelScore = (usize, usize, usize, usize, usize);
type SegCand = (usize, (i32, i32), (i32, i32));

pub(super) struct LabelEnv<'a> {
    pub(super) boxes: &'a [BoxItem],
    pub(super) cells: &'a CellGrid,
    pub(super) placed: &'a [Rect],
}

pub(super) struct PlacedEdge {
    pub(super) points: Vec<(i32, i32)>,
    pub(super) from_border: (i32, i32),
    pub(super) to_border: (i32, i32),
    pub(super) from_is_junction: bool,
    pub(super) to_is_junction: bool,
    pub(super) from_step: (i32, i32),
    pub(super) to_step: (i32, i32),
    pub(super) tail: Option<EndMark>,
    pub(super) head: Option<EndMark>,
    pub(super) stroke: Stroke,
    pub(super) label: Vec<String>,
    pub(super) label_pos: Option<(i32, i32, usize)>,
}

pub(super) struct DrawEnv {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) ox: i32,
    pub(super) oy: i32,
}

fn label_score(cand: Rect, inline_row: Option<i32>, env: &LabelEnv<'_>) -> LabelScore {
    let mut box_hits = 0usize;
    for box_item in env.boxes {
        let r = box_item.rect;
        if cand.right() < r.x || cand.x > r.right() || cand.bottom() < r.y || cand.y > r.bottom() {
            continue;
        }
        for y in cand.y.max(r.y)..=cand.bottom().min(r.bottom()) {
            for x in cand.x.max(r.x)..=cand.right().min(r.right()) {
                if !box_item.container
                    || y == r.y
                    || y == r.bottom()
                    || x == r.x
                    || x == r.right()
                    || (!box_item.lines.is_empty() && y <= r.y + box_item.lines.len() as i32)
                {
                    box_hits += 1;
                }
            }
        }
    }
    let mut endpoint_hits = 0usize;
    let mut wire_hits = 0usize;
    let mut inline_hits = 0usize;
    for (y, cells) in env
        .cells
        .cells((cand.x, cand.y), (cand.right(), cand.bottom()))
    {
        for cell in cells {
            endpoint_hits += cell.endpoints as usize;
            if inline_row == Some(y) {
                inline_hits += cell.across as usize;
            } else {
                wire_hits += cell.across as usize;
            }
            wire_hits += cell.down as usize;
        }
    }
    let mut label_hits = 0usize;
    for r in env.placed {
        // A column keeps 2 labels in 1 row apart.
        if cand.x - 1 <= r.right()
            && r.x - 1 <= cand.right()
            && cand.y <= r.bottom()
            && r.y <= cand.bottom()
        {
            let ox = (r.right().min(cand.right() + 1) - r.x.max(cand.x - 1) + 1) as usize;
            let oy = (r.bottom().min(cand.bottom()) - r.y.max(cand.y) + 1) as usize;
            label_hits += ox * oy;
        }
    }
    (box_hits, label_hits, endpoint_hits, wire_hits, inline_hits)
}

/// Where a label goes, and whether it is clear of every box and label there.
pub(super) fn place_label(
    points: &[(i32, i32)],
    label: &[String],
    env: &LabelEnv<'_>,
) -> Option<((i32, i32, usize), bool)> {
    if label.is_empty() || points.is_empty() {
        return None;
    }
    let label_w = label.iter().map(String::len).max().unwrap_or(1).max(1);
    let lw = label_w as i32;
    let lh = label.len() as i32;
    let mut segs: Vec<SegCand> = if points.len() >= 2 {
        points
            .windows(2)
            .map(|pair| {
                let len = (pair[0].0.abs_diff(pair[1].0) + pair[0].1.abs_diff(pair[1].1)) as usize;
                let horiz = usize::from(pair[0].1 == pair[1].1) * 4;
                (len + horiz, pair[0], pair[1])
            })
            .collect()
    } else {
        vec![(0, points[0], points[0])]
    };
    segs.sort_by_key(|a| Reverse(a.0));

    let mut best: Option<(LabelScore, (i32, i32))> = None;
    for &(_, a, b) in &segs {
        let my = (a.1 + b.1) / 2;
        let base_x = if a.1 == b.1 {
            a.0.min(b.0) + (a.0.abs_diff(b.0) as i32 + 1 - lw).div_euclid(2)
        } else {
            a.0 - lw / 2
        };
        let candidates: Vec<(i32, i32, Option<i32>)> = if a.1 == b.1 {
            vec![
                (base_x, my - lh, None),
                (base_x, my + 1, None),
                (base_x, my - lh - 1, None),
                (base_x, my + 2, None),
                (base_x, my, Some(my)),
            ]
        } else {
            vec![
                (a.0 + 2, my - lh / 2, None),
                (a.0 - lw - 1, my - lh / 2, None),
                (base_x, my - lh, None),
                (base_x, my + 1, None),
                (base_x, my, None),
            ]
        };
        for (cx, cy, inline) in candidates {
            let cand = Rect {
                x: cx,
                y: cy,
                w: lw,
                h: lh,
            };
            let score = label_score(cand, inline, env);
            if best.is_none_or(|(prev, _)| score < prev) {
                best = Some((score, (cx, cy)));
                if score == (0, 0, 0, 0, 0) {
                    return Some(((cx, cy, label_w), true));
                }
            }
        }
    }
    let clear = |score: LabelScore| (score.0, score.1) == (0, 0);
    if best.is_some_and(|(score, _)| !clear(score) || score.2 > 0) {
        // Beside the middle of no part of the link: try along each part.
        let along = segs.iter().flat_map(|&(_, a, b)| {
            let (x, y) = (a.0.min(b.0), a.1.min(b.1));
            (0..=a.0.abs_diff(b.0) as i32)
                .flat_map(move |at| [(x + at, y - lh), (x + at, y + 1)])
                .filter(move |_| a.1 == b.1)
                .chain(
                    (0..=a.1.abs_diff(b.1) as i32)
                        .flat_map(move |at| [(x + 2, y + at), (x - lw - 1, y + at)])
                        .filter(move |_| a.0 == b.0),
                )
        });
        let scored = along.map(|(x, y)| {
            let cand = Rect { x, y, w: lw, h: lh };
            (label_score(cand, None, env), (x, y))
        });
        best = scored.chain(best).min_by_key(|(score, _)| *score);
    }
    let (score, (bx, by)) = best?;
    Some(((bx, by, label_w), clear(score)))
}

pub(super) fn draw_box(canvas: &mut Canvas, item: &BoxItem, ox: i32, oy: i32) -> Result<()> {
    let r = item.rect;
    let (x0, y0, x1, y1) = (r.x + ox, r.y + oy, r.right() + ox, r.bottom() + oy);
    if r.is_junction() {
        return canvas.set(x0, y0, b'o');
    }
    canvas.line((x0, y0), (x1, y0), b'-')?;
    canvas.line((x0, y1), (x1, y1), b'-')?;
    canvas.line((x0, y0), (x0, y1), b'|')?;
    canvas.line((x1, y0), (x1, y1), b'|')?;
    for (cx, cy) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
        canvas.set(cx, cy, b'+')?;
    }
    let inner_w = (x1 - x0 - 1).max(0) as usize;
    let inner_h = (y1 - y0 - 1).max(0) as usize;
    let start_y = if item.container {
        y0 + 1
    } else {
        y0 + 1 + (inner_h.saturating_sub(item.lines.len()) / 2) as i32
    };
    for (offset, line) in item.lines.iter().enumerate() {
        let text = &line[..line.len().min(inner_w)];
        let tx = x0 + 1 + ((inner_w - text.len()) / 2) as i32;
        canvas.text(tx, start_y + offset as i32, text)?;
    }
    Ok(())
}

fn end_char(mark: EndMark, dx: i32, dy: i32) -> u8 {
    match mark {
        EndMark::Arrow => match (dx, dy) {
            (1, _) => b'>',
            (-1, _) => b'<',
            (_, 1) => b'v',
            _ => b'^',
        },
        EndMark::Circle => b'o',
        EndMark::Cross => b'x',
    }
}

pub(super) fn draw_edges(canvas: &mut Canvas, edges: &[PlacedEdge], env: &DrawEnv) -> Result<()> {
    let mut layer = vec![b' '; env.width * env.height];
    let mut bends = Vec::new();
    let mut heads = Vec::new();
    let mut joins = Vec::new();
    let (ox, oy) = (env.ox, env.oy);

    for edge in edges {
        if edge.points.is_empty() {
            continue;
        }
        let pts: Vec<(i32, i32)> = edge.points.iter().map(|&(x, y)| (x + ox, y + oy)).collect();
        let fb = (edge.from_border.0 + ox, edge.from_border.1 + oy);
        let tb = (edge.to_border.0 + ox, edge.to_border.1 + oy);

        if let Some(mark) = edge.tail {
            heads.push((pts[0], end_char(mark, -edge.from_step.0, -edge.from_step.1)));
        } else if !edge.from_is_junction {
            joins.push(fb);
        }
        if let Some(mark) = edge.head {
            heads.push((
                pts[pts.len() - 1],
                end_char(mark, -edge.to_step.0, -edge.to_step.1),
            ));
        } else if !edge.to_is_junction {
            joins.push(tb);
        }

        for pair in pts.windows(2) {
            let dx = (pair[1].0 - pair[0].0).signum();
            let dy = (pair[1].1 - pair[0].1).signum();
            let stroke = match (dx == 0, edge.stroke) {
                (true, Stroke::Dotted) => b':',
                (true, _) => b'|',
                (false, Stroke::Dotted) => b'.',
                (false, Stroke::Thick) => b'=',
                (false, Stroke::Solid) => b'-',
            };
            let mut cur = pair[0];
            loop {
                let idx = cur.1 as usize * env.width + cur.0 as usize;
                layer[idx] = match (layer[idx], stroke) {
                    (b'+', _)
                    | (b'-' | b'=' | b'.', b'|' | b':')
                    | (b'|' | b':', b'-' | b'=' | b'.') => b'+',
                    _ => stroke,
                };
                if cur == pair[1] {
                    break;
                }
                cur = (cur.0 + dx, cur.1 + dy);
            }
        }
        if pts.len() >= 2 {
            let last = pts.len() - 1;
            if pts.len() > 2 {
                bends.extend_from_slice(&pts[1..last]);
            }
            if pts[0] != pts[1]
                && edge.tail.is_none()
                && (pts[0].0 == pts[1].0) != (edge.from_step.0 == 0)
            {
                bends.push(pts[0]);
            }
            if pts[last - 1] != pts[last]
                && edge.head.is_none()
                && (pts[last - 1].0 == pts[last].0) != (edge.to_step.0 == 0)
            {
                bends.push(pts[last]);
            }
        }
    }

    for (x, y) in bends {
        layer[y as usize * env.width + x as usize] = b'+';
    }
    for (x, y) in joins {
        canvas.set(x, y, b'+')?;
    }
    for ((x, y), ch) in heads {
        layer[y as usize * env.width + x as usize] = ch;
    }

    for y in 0..env.height as i32 {
        for x in 0..env.width as i32 {
            let stroke = layer[y as usize * env.width + x as usize];
            if stroke != b' ' {
                let is_mark = matches!(stroke, b'>' | b'<' | b'^' | b'v' | b'o' | b'x');
                let joined = if is_mark || canvas.get(x, y) == Some(b' ') {
                    stroke
                } else {
                    b'+'
                };
                canvas.set(x, y, joined)?;
            }
        }
    }

    for edge in edges {
        if let Some((lx, ly, lw)) = edge.label_pos {
            for (row, line) in edge.label.iter().enumerate() {
                let tx = lx + ox + ((lw - line.len()) / 2) as i32;
                canvas.text(tx, ly + oy + row as i32, line)?;
            }
        }
    }
    Ok(())
}
