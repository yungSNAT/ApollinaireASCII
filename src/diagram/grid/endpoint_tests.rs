// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::draw::{LabelEnv, place_label};
use super::route::{RouteEnv, segment_cost};
use super::{BoxIndex, BoxItem, CellGrid, EndMark, GridEdge, Rect, Stroke};

fn plain_box(x: i32, y: i32, w: i32, h: i32, name: &str) -> BoxItem {
    BoxItem {
        rect: Rect { x, y, w, h },
        lines: vec![name.to_owned()],
        container: false,
    }
}

fn arrow_edge(from: usize, to: usize) -> GridEdge {
    GridEdge {
        from,
        to,
        from_side: None,
        to_side: None,
        tail: None,
        head: Some(EndMark::Arrow),
        stroke: Stroke::Solid,
        label: Vec::new(),
    }
}

#[test]
fn endpoint_cells_penalise_other_edges_across_both_crossing_costs() {
    let boxes = vec![plain_box(0, 0, 5, 3, "A"), plain_box(12, 0, 5, 3, "B")];
    let enclosed_by = vec![vec![], vec![]];
    let hull = (-2, -2, 18, 8);
    let box_index = BoxIndex::new(&boxes, hull);
    let mut cells = CellGrid::new(&boxes, hull);

    // Exact hull corners record endpoints; outside all 4 edges are ignored cleanly.
    cells.add_endpoint((-2, -2));
    cells.add_endpoint((18, 8));
    cells.add_endpoint((18, 8));
    for outside in [(-3, -2), (19, 8), (0, -3), (0, 9)] {
        cells.add_endpoint(outside);
        assert_eq!(cells.endpoints_at(outside), 0);
    }
    assert_eq!(cells.endpoints_at((-2, -2)), 1);
    assert_eq!(cells.endpoints_at((18, 8)), 2);

    // Ordinary straight crossing vs another edge's endpoint at (8, 4).
    cells.add_run((6, 2), (10, 2));
    cells.add_endpoint((8, 4));
    cells.add_endpoint((5, 1));
    cells.add_endpoint((11, 1));
    cells.add_endpoint((11, 1));

    let e = arrow_edge(0, 1);
    for crossing_cost in [600, 4] {
        let env = RouteEnv {
            boxes: &boxes,
            box_index: &box_index,
            enclosed_by: &enclosed_by,
            hull,
            cells: &cells,
            crossing_cost,
            own_endpoints: [(5, 1), (11, 1)],
        };
        // Straight crossing at (8, 2) costs only distance + crossing_cost.
        assert_eq!(segment_cost(&env, &e, (8, 0), (8, 3)), 3 + crossing_cost);
        // Crossing another edge's endpoint at (8, 4) adds ENDPOINT_COST in both passes.
        assert_eq!(segment_cost(&env, &e, (8, 3), (8, 6)), 3 + 20_000);
        // Own endpoints (even when shared with another edge, count == 2) add no penalty.
        assert_eq!(segment_cost(&env, &e, (5, 1), (11, 1)), 6);

        let degenerate = RouteEnv {
            own_endpoints: [(11, 1), (11, 1)],
            ..env
        };
        assert_eq!(segment_cost(&degenerate, &e, (10, 1), (11, 1)), 1);
    }

    // Label placement avoids an endpoint cell when a clear spot along the segment exists.
    let mut label_cells = CellGrid::new(&[], (0, 0, 20, 10));
    label_cells.add_endpoint((10, 4));
    let lenv = LabelEnv {
        boxes: &[],
        cells: &label_cells,
        placed: &[],
    };
    let placed = place_label(&[(2, 5), (18, 5)], &["tag".into()], &lenv);
    assert_eq!(placed, Some(((9, 6, 3), true)));

    // When every midpoint candidate touches an endpoint, the along-segment scan finds a clear spot.
    for y in 3..=7 {
        label_cells.add_endpoint((10, y));
    }
    let lenv = LabelEnv {
        boxes: &[],
        cells: &label_cells,
        placed: &[],
    };
    let along = place_label(&[(2, 5), (18, 5)], &["tag".into()], &lenv);
    assert_eq!(along, Some(((2, 4, 3), true)));
}
