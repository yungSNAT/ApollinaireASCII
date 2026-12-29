// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::draw::{DrawEnv, LabelEnv, PlacedEdge, draw_box, draw_edges, place_label};
use super::route::{RouteEnv, route_edge, segment_cost};
use super::*;

fn box_at(x: i32, y: i32, w: i32, h: i32, container: bool, lines: Vec<&str>) -> BoxItem {
    BoxItem {
        rect: Rect { x, y, w, h },
        lines: lines.into_iter().map(str::to_owned).collect(),
        container,
    }
}

fn edge(
    from: usize,
    to: usize,
    (from_side, to_side): (Option<Side>, Option<Side>),
    label: &[&str],
) -> GridEdge {
    GridEdge {
        from,
        to,
        from_side,
        to_side,
        tail: None,
        head: Some(EndMark::Arrow),
        stroke: Stroke::Solid,
        label: label.iter().map(|&s| s.to_owned()).collect(),
    }
}

#[test]
fn route_edge_place_label_and_draw_edges_handle_degenerate_and_occupied_endpoints() {
    let boxes = vec![
        box_at(0, 0, 5, 3, false, vec!["A"]),
        box_at(5, 0, 5, 3, false, vec!["B"]),
    ];
    let enclosed_by = vec![vec![], vec![]];
    let edge = edge(0, 1, (None, None), &["ok"]);
    let hull = (-3, -3, 12, 5);
    let box_index = BoxIndex::new(&boxes, hull);
    let cells = CellGrid::new(&boxes, hull);
    let env = RouteEnv {
        boxes: &boxes,
        box_index: &box_index,
        enclosed_by: &enclosed_by,
        hull,
        cells: &cells,
        crossing_cost: 600,
        own_endpoints: [(5, 1), (5, 1)],
    };
    let pts = route_edge(&env, &edge, (Side::Right, Side::Left), (5, 1), (5, 1));
    assert_eq!(pts, vec![(5, 1), (5, 1)]);

    let empty_lenv = LabelEnv {
        boxes: &boxes,
        cells: &cells,
        placed: &[],
    };
    assert_eq!(place_label(&[], &["ok".into()], &empty_lenv), None);
    let one_pt = place_label(&[(5, 1)], &["ok".into()], &empty_lenv);
    assert!(one_pt.is_some());

    let mut canvas = Canvas::new(12, 5).unwrap();
    draw_box(&mut canvas, &boxes[0], 0, 0).unwrap();
    draw_box(&mut canvas, &boxes[1], 0, 0).unwrap();
    let draw_env = DrawEnv {
        width: 12,
        height: 5,
        ox: 0,
        oy: 0,
    };
    let placed = vec![
        PlacedEdge {
            points: vec![],
            from_border: (4, 1),
            to_border: (5, 1),
            from_is_junction: false,
            to_is_junction: false,
            from_step: (1, 0),
            to_step: (-1, 0),
            tail: None,
            head: Some(EndMark::Arrow),
            stroke: Stroke::Solid,
            label: Vec::new(),
            label_pos: None,
        },
        PlacedEdge {
            points: vec![(5, 1)],
            from_border: (4, 1),
            to_border: (5, 1),
            from_is_junction: false,
            to_is_junction: false,
            from_step: (1, 0),
            to_step: (-1, 0),
            tail: None,
            head: Some(EndMark::Arrow),
            stroke: Stroke::Solid,
            label: Vec::new(),
            label_pos: None,
        },
    ];
    draw_edges(&mut canvas, &placed, &draw_env).unwrap();
    assert_eq!(canvas.get(5, 1), Some(b'>'));
}

#[test]
fn segment_cost_handles_untitled_container_and_wide_unobstructed_direct_edge() {
    let boxes = vec![
        box_at(0, 0, 20, 6, true, vec![]),
        box_at(2, 2, 5, 3, false, vec!["A"]),
        box_at(550, 2, 5, 3, false, vec!["B"]),
    ];
    let enclosed_by = vec![vec![], vec![0], vec![]];
    let container_edges = [edge(0, 2, (None, None), &[]), edge(2, 0, (None, None), &[])];
    let edge = edge(1, 2, (None, None), &[]);
    let hull = (-3, -3, 560, 10);
    let box_index = BoxIndex::new(&boxes, hull);
    let mut cells = CellGrid::new(&boxes, hull);
    cells.add_run((-3, 9), (560, 9));
    cells.add_run((0, 10), (9, 10));
    let env = RouteEnv {
        boxes: &boxes,
        box_index: &box_index,
        enclosed_by: &enclosed_by,
        hull,
        cells: &cells,
        crossing_cost: 600,
        own_endpoints: [(8, 3), (549, 3)],
    };
    assert_eq!(segment_cost(&env, &edge, (19, 4), (549, 4)), 532);
    for edge in &container_edges {
        assert_eq!(segment_cost(&env, edge, (19, 4), (549, 4)), 532);
    }
    assert_eq!(segment_cost(&env, &edge, (0, 1), (0, 4)), 400_003);
    // Only the 10 cells shared with the second run cost more: row 9 ends where row 10 starts.
    assert_eq!(segment_cost(&env, &edge, (-3, 10), (560, 10)), 5_563);
    let straight = route_edge(&env, &edge, (Side::Right, Side::Left), (8, 3), (549, 3));
    assert_eq!(straight, vec![(8, 3), (549, 3)]);
}

#[test]
fn rows_go_to_the_boxes_across_them_and_move_those_below() {
    let mut scene = GridScene {
        title: Vec::new(),
        boxes: [(0, 5), (0, 6), (5, 3)]
            .map(|(y, h)| box_at(0, y, 4, h, false, vec![]))
            .to_vec(),
        edges: Vec::new(),
    };
    scene.add_rows(5, 2);
    let rows: Vec<_> = scene.boxes.iter().map(|b| (b.rect.y, b.rect.h)).collect();
    assert_eq!(rows, [(0, 5), (0, 8), (7, 3)]);
}

#[test]
fn place_label_scores_placed_label_overlaps_and_fit_width_covers_search_paths() {
    let boxes = vec![box_at(0, 0, 12, 5, false, vec!["Block"])];
    let placed = [Rect {
        x: 3,
        y: -1,
        w: 8,
        h: 5,
    }];
    let mut cells = CellGrid::new(&boxes, (-3, -3, 14, 7));
    cells.add_run((0, 1), (11, 1));
    let lenv = LabelEnv {
        boxes: &boxes,
        cells: &cells,
        placed: &placed,
    };
    let scored = place_label(&[(0, 1), (11, 1)], &["tag".into()], &lenv);
    assert!(scored.is_some());

    // Every row holds a run and row 2 holds 2, so the label goes on the line in row 5.
    let mut busy = CellGrid::new(&[], (-3, -3, 14, 7));
    for y in (-3..=7).chain([2]) {
        busy.add_run((-3, y), (14, y));
    }
    let lenv = LabelEnv {
        boxes: &[],
        cells: &busy,
        placed: &[],
    };
    let points = [(0, 2), (11, 2), (11, 5), (0, 5)];
    let inline = place_label(&points, &["tag".into()], &lenv);
    assert_eq!(inline, Some(((4, 5, 3), true)));

    // Labels stand all along one side of each link and beside the first part of it on the other,
    // which leaves 1 place where the rest starts.
    let cells = CellGrid::new(&[], (0, 0, 40, 20));
    let rect = |x, y, w, h| Rect { x, y, w, h };
    for (link, placed, at) in [
        (
            [(10, 0), (10, 10)],
            [rect(11, -10, 10, 30), rect(8, -10, 2, 18)],
            (6, 8),
        ),
        (
            [(10, 0), (10, 10)],
            [rect(11, -10, 10, 18), rect(8, -10, 2, 30)],
            (12, 8),
        ),
        (
            [(0, 10), (30, 10)],
            [rect(-60, -10, 100, 20), rect(-60, 10, 80, 20)],
            (21, 11),
        ),
        (
            [(0, 10), (30, 10)],
            [rect(-60, 11, 100, 20), rect(-60, -10, 80, 21)],
            (21, 9),
        ),
    ] {
        let lenv = LabelEnv {
            boxes: &[],
            cells: &cells,
            placed: &placed,
        };
        let free = place_label(&link, &["tag".into()], &lenv);
        assert_eq!(free, Some(((at.0, at.1, 3), true)), "{link:?}");
    }

    let empty = fit_width("test", None, 0, |_| {
        Ok(GridScene {
            title: Vec::new(),
            boxes: Vec::new(),
            edges: Vec::new(),
        })
    });
    assert!(empty.unwrap_err().contains("1..=512 columns"));

    // Tall wrapped lines during binary search (`TooTall` path) recovering at wider wrap.
    let tall_then_ok = fit_width("test", Some(20), 20, |wrap| {
        let lines = match wrap {
            None => vec!["x".repeat(30)],
            Some(w) if w <= 10 => vec!["x".into(); MAX_HEIGHT + 2],
            Some(_) => vec!["ok".into()],
        };
        Ok(GridScene {
            title: Vec::new(),
            boxes: vec![BoxItem {
                rect: Rect {
                    x: 0,
                    y: 0,
                    w: lines.iter().map(String::len).max().unwrap_or(1) as i32 + 2,
                    h: lines.len() as i32 + 2,
                },
                lines,
                container: false,
            }],
            edges: Vec::new(),
        })
    });
    assert!(tall_then_ok.is_ok());

    // Fatal unprintable text surfaced during binary search.
    let fatal_in_search = fit_width("test", Some(10), 10, |wrap| {
        let label = if wrap.is_none() {
            "0123456789abcdef"
        } else {
            "\x01"
        };
        Ok(GridScene {
            title: Vec::new(),
            boxes: vec![box_at(0, 0, label.len() as i32 + 2, 3, false, vec![label])],
            edges: Vec::new(),
        })
    });
    assert!(fatal_in_search.is_err());

    // Post-routing height > MAX_HEIGHT and post-routing width > limit.
    let post_tall = fit_width("test", None, 10, |_| {
        Ok(GridScene {
            title: Vec::new(),
            boxes: vec![
                box_at(0, 0, 5, 3, false, vec!["A"]),
                box_at(0, 252, 5, 3, false, vec!["B"]),
            ],
            edges: vec![edge(0, 1, (Some(Side::Top), Some(Side::Bottom)), &["deep"])],
        })
    });
    assert!(post_tall.unwrap_err().contains("1..=256 rows"));

    let post_wide = fit_width("test", Some(7), 10, |_| {
        Ok(GridScene {
            title: Vec::new(),
            boxes: vec![
                box_at(0, 0, 5, 3, false, vec!["A"]),
                box_at(0, 5, 5, 3, false, vec!["B"]),
            ],
            edges: vec![edge(
                0,
                1,
                (Some(Side::Right), Some(Side::Left)),
                &["wide_edge_tag"],
            )],
        })
    });
    assert!(
        post_wide
            .unwrap_err()
            .contains("cannot fit within 7 columns")
    );

    // Links share rows where a row for each does not fit.
    let build_tall_cross = |wrap: Option<usize>| -> Result<GridScene> {
        let zz_lines = wrapped_lines("zz", wrap);
        let (zz_w, zz_h) = leaf_size(&zz_lines)?;
        let col0_w = 5.max(zz_w);
        let col1_x = col0_w + 3;
        let col2_x = col1_x + 5 + 3;
        Ok(GridScene {
            title: Vec::new(),
            boxes: vec![
                box_at(col1_x, 0, 5, 3, false, vec!["n"]),
                box_at(0, 6, col0_w, 3, false, vec!["w"]),
                box_at(col2_x, 6, 5, 3, false, vec!["e"]),
                box_at(col1_x, 12, 5, 3, false, vec!["s"]),
                BoxItem {
                    rect: Rect {
                        x: 0,
                        y: 252,
                        w: zz_w,
                        h: zz_h,
                    },
                    lines: zz_lines,
                    container: false,
                },
            ],
            edges: vec![
                edge(
                    1,
                    2,
                    (None, None),
                    &["a", "b", "c", "d", "e", "f", "g", "h"],
                ),
                edge(0, 3, (None, None), &[]),
            ],
        })
    };
    let wrapped_cross = fit_width("block diagram", Some(22), 2, build_tall_cross).unwrap();
    assert_eq!((wrapped_cross.width(), wrapped_cross.height()), (22, 256));
    let wct = wrapped_cross.text();
    for ch in ['n', 'w', 'e', 'z', 'a', 'b', 'c', 'd', 'f', 'g', 'h'] {
        assert!(wct.contains(ch), "{wct}");
    }
}

#[test]
fn checked_helpers_clamp_and_reject_i32_overflow() {
    assert!(checked_i32(usize::MAX).is_err());
    assert!(checked_add(i32::MAX, 1).is_err());
    assert!(checked_mul(i32::MAX, 2).is_err());
    assert!(checked_span(&[i32::MAX, 1], 2, 1).is_err());

    let extreme = Rect {
        x: i32::MAX - 2,
        y: i32::MAX - 2,
        w: 10,
        h: 10,
    };
    assert_eq!(extreme.right(), i32::MAX);
    assert_eq!(extreme.bottom(), i32::MAX);
    assert_eq!(extreme.center(), (i32::MAX, i32::MAX));
    assert!(!extreme.encloses(Rect {
        x: 0,
        y: 0,
        w: i32::MAX,
        h: 10
    }));

    let spec = GridSpec::new(&[], true).unwrap();
    assert!(container_bounds(i32::MAX, 10, &[], spec).is_err());
    assert!(scope_padding(true, usize::MAX, spec).is_err());
    assert!(grid_origins(&[i32::MAX], &[3], (0, 0), 3, 3, spec).is_err());
    let wide_scene = GridScene {
        title: Vec::new(),
        boxes: vec![box_at(i32::MIN + 10, 0, i32::MAX, 3, false, vec!["A"])],
        edges: Vec::new(),
    };
    assert!(wide_scene.render_within(None).is_err());
}

#[test]
fn draw_edges_draws_and_preserves_orthogonal_crossings() {
    let make_edge = |points, from_border, to_border, from_step, to_step, stroke| PlacedEdge {
        points,
        from_border,
        to_border,
        from_is_junction: false,
        to_is_junction: false,
        from_step,
        to_step,
        tail: None,
        head: None,
        stroke,
        label: Vec::new(),
        label_pos: None,
    };
    let draw_env = DrawEnv {
        width: 11,
        height: 7,
        ox: 0,
        oy: 0,
    };

    let mut c1 = Canvas::new(11, 7).unwrap();
    let hv = vec![
        make_edge(
            vec![(1, 3), (9, 3)],
            (1, 3),
            (9, 3),
            (1, 0),
            (-1, 0),
            Stroke::Solid,
        ),
        make_edge(
            vec![(5, 1), (5, 5)],
            (5, 1),
            (5, 5),
            (0, 1),
            (0, -1),
            Stroke::Solid,
        ),
        make_edge(
            vec![(1, 3), (9, 3)],
            (1, 3),
            (9, 3),
            (1, 0),
            (-1, 0),
            Stroke::Dotted,
        ),
    ];
    draw_edges(&mut c1, &hv, &draw_env).unwrap();
    assert_eq!(c1.get(5, 3), Some(b'+'));

    let mut c2 = Canvas::new(11, 7).unwrap();
    let vh = vec![
        make_edge(
            vec![(5, 1), (5, 5)],
            (5, 1),
            (5, 5),
            (0, 1),
            (0, -1),
            Stroke::Solid,
        ),
        make_edge(
            vec![(1, 3), (9, 3)],
            (1, 3),
            (9, 3),
            (1, 0),
            (-1, 0),
            Stroke::Thick,
        ),
    ];
    draw_edges(&mut c2, &vh, &draw_env).unwrap();
    assert_eq!(c2.get(5, 3), Some(b'+'));
}

#[test]
fn route_edge_trims_excess_hanan_coordinates_cleanly() {
    let mut boxes = vec![
        box_at(0, 0, 5, 3, false, vec!["S"]),
        box_at(380, 0, 5, 3, false, vec!["T"]),
    ];
    for i in 0..45 {
        let y = if i == 22 { 0 } else { 5 + (i % 5) * 4 };
        boxes.push(box_at(10 + i * 8, y, 5, 3, false, vec!["O"]));
    }
    let enclosed_by = vec![Vec::new(); boxes.len()];
    let hull = (-4, -4, 392, 40);
    let box_index = BoxIndex::new(&boxes, hull);
    let cells = CellGrid::new(&boxes, hull);
    let env = RouteEnv {
        boxes: &boxes,
        box_index: &box_index,
        enclosed_by: &enclosed_by,
        hull,
        cells: &cells,
        crossing_cost: 600,
        own_endpoints: [(5, 1), (379, 1)],
    };
    let edge = edge(0, 1, (None, None), &[]);
    let pts = route_edge(&env, &edge, (Side::Right, Side::Left), (5, 1), (379, 1));
    assert_eq!(pts.first(), Some(&(5, 1)));
    assert_eq!(pts.last(), Some(&(379, 1)));
    assert!(pts.len() > 2);
    let blocked = boxes[2 + 22].rect;
    for pair in pts.windows(2) {
        let (x0, x1) = (pair[0].0.min(pair[1].0), pair[0].0.max(pair[1].0));
        let (y0, y1) = (pair[0].1.min(pair[1].1), pair[0].1.max(pair[1].1));
        assert!(
            x1 < blocked.x || x0 > blocked.right() || y1 < blocked.y || y0 > blocked.bottom(),
            "segment {:?} entered blocked box",
            pair
        );
    }
}
