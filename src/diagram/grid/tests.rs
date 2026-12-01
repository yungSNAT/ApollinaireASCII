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

#[test]
fn route_edge_place_label_and_draw_edges_handle_degenerate_and_occupied_endpoints() {
    let boxes = vec![
        box_at(0, 0, 5, 3, false, vec!["A"]),
        box_at(5, 0, 5, 3, false, vec!["B"]),
    ];
    let enclosed_by = vec![vec![], vec![]];
    let edge = GridEdge {
        from: 0,
        to: 1,
        from_side: None,
        to_side: None,
        tail: None,
        head: Some(EndMark::Arrow),
        stroke: Stroke::Solid,
        label: vec!["ok".into()],
    };
    let env = RouteEnv {
        boxes: &boxes,
        enclosed_by: &enclosed_by,
        hull: (-3, -3, 12, 5),
        used_h: &[],
        used_v: &[],
    };
    let pts = route_edge(&env, &edge, (Side::Right, Side::Left), (5, 1), (5, 1));
    assert_eq!(pts, vec![(5, 1), (5, 1)]);

    let empty_lenv = LabelEnv {
        boxes: &boxes,
        used_h: &[],
        used_v: &[],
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
    let edge = GridEdge {
        from: 1,
        to: 2,
        from_side: None,
        to_side: None,
        tail: None,
        head: Some(EndMark::Arrow),
        stroke: Stroke::Solid,
        label: Vec::new(),
    };
    let env = RouteEnv {
        boxes: &boxes,
        enclosed_by: &enclosed_by,
        hull: (-3, -3, 560, 10),
        used_h: &[],
        used_v: &[],
    };
    assert_eq!(segment_cost(&env, &edge, (19, 4), (549, 4)), 532);
    assert!(segment_cost(&env, &edge, (0, 1), (0, 4)) >= 400_000);
    let straight = route_edge(&env, &edge, (Side::Right, Side::Left), (8, 3), (549, 3));
    assert_eq!(straight, vec![(8, 3), (549, 3)]);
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
    let lenv = LabelEnv {
        boxes: &boxes,
        used_h: &[(1, 0, 11)],
        used_v: &[],
        placed: &placed,
    };
    let scored = place_label(&[(0, 1), (11, 1)], &["tag".into()], &lenv);
    assert!(scored.is_some());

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
            edges: vec![GridEdge {
                from: 0,
                to: 1,
                from_side: Some(Side::Top),
                to_side: Some(Side::Bottom),
                tail: None,
                head: Some(EndMark::Arrow),
                stroke: Stroke::Solid,
                label: vec!["deep".into()],
            }],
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
            edges: vec![GridEdge {
                from: 0,
                to: 1,
                from_side: Some(Side::Right),
                to_side: Some(Side::Left),
                tail: None,
                head: Some(EndMark::Arrow),
                stroke: Stroke::Solid,
                label: vec!["wide_edge_tag".into()],
            }],
        })
    });
    assert!(
        post_wide
            .unwrap_err()
            .contains("cannot fit within 7 columns")
    );
}
