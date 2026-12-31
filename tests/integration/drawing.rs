// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use crate::mermaid_support::rows;
use apollinaire_ascii::canvas::{GradientStyle, bounds};
use apollinaire_ascii::diagram::{TableRules, flowchart, mermaid_with_max_width, table, tree};
use apollinaire_ascii::{Canvas, Frame};

fn canvas(text: &str) -> Canvas {
    Canvas::from_frame(&Frame::from_text(text).unwrap())
}
fn blank(width: usize, height: usize) -> Canvas {
    Canvas::new(width, height).unwrap()
}
fn text(canvas: Canvas) -> String {
    canvas.finish().text()
}

#[test]
fn bounds_normalise_corners_in_any_order() {
    assert_eq!(bounds((4, 1), (1, 3)), (1, 1, 4, 3));
    assert_eq!(bounds((2, 2), (2, 2)), (2, 2, 1, 1));
    assert_eq!(
        bounds((i32::MIN, 0), (i32::MAX, 0)).2,
        u32::MAX as usize + 1
    );
}

#[test]
fn get_reads_cells_and_reports_outside_as_none() {
    let grid = canvas("ab\ncd");
    assert_eq!((grid.width(), grid.height()), (2, 2));
    assert_eq!(grid.get(1, 1), Some(b'd'));
    assert_eq!(
        (grid.get(-1, 0), grid.get(2, 0), grid.get(0, 2)),
        (None, None, None)
    );
}

#[test]
fn rectangle_draws_a_clipped_outline_and_rejects_coordinate_overflow() {
    let mut grid = blank(4, 3);
    grid.rectangle(-1, 0, 4, 3, b'#').unwrap();
    assert!(grid.rectangle(i32::MAX, 0, 2, 1, b'!').is_err());
    assert!(grid.rectangle(0, i32::MAX, 1, 2, b'!').is_err());
    assert_eq!(text(grid), "### \n  # \n### ");
}

#[test]
fn text_and_overlays_clip_to_the_canvas_without_wrapping() {
    let mut grid = canvas("abcd\nefgh");
    grid.text(-1, 0, "Croft").unwrap();
    grid.text(i32::MAX, 0, "XY").unwrap();
    assert!(grid.text(0, 0, "é").is_err());

    let stamp = Frame::from_text(" X").unwrap();
    grid.overlay(&stamp, 0, 1, true).unwrap();
    grid.overlay(&stamp, 2, 1, false).unwrap();
    assert_eq!(text(grid), "roft\neX X");
}

#[test]
fn oversized_text_is_refused_and_overflowing_overlays_are_clipped() {
    let mut grid = canvas("ab\ncd");
    let stamp = Frame::from_text("WX\nYZ").unwrap();
    grid.overlay(&stamp, i32::MAX, i32::MAX, false).unwrap();
    let oversized = "A".repeat(apollinaire_ascii::MAX_CELLS + 1);
    assert!(
        grid.text(0, 0, &oversized)
            .unwrap_err()
            .contains("too long")
    );
    assert_eq!(text(grid), "ab\ncd");
}

#[test]
fn ellipse_outlines_are_symmetrical_at_odd_and_even_sizes() {
    let mut grid = blank(9, 5);
    grid.ellipse(0, 0, 9, 5, b'#').unwrap();
    assert_eq!(
        text(grid),
        "  #####  \n##     ##\n#       #\n##     ##\n  #####  "
    );
    let mut grid = blank(6, 4);
    grid.ellipse(0, 0, 6, 4, b'o').unwrap();
    assert_eq!(text(grid), " oooo \no    o\no    o\n oooo ");
}

#[test]
fn ellipse_collapses_to_a_line_or_cell_clips_and_validates() {
    let mut grid = blank(5, 3);
    grid.ellipse(1, 1, 3, 1, b'-').unwrap();
    grid.ellipse(0, 0, 1, 3, b'|').unwrap();
    grid.ellipse(4, 2, 1, 1, b'.').unwrap();
    assert_eq!(text(grid), "|    \n|--- \n|   .");
    let mut grid = blank(4, 3);
    grid.ellipse(-2, -1, 5, 3, b'#').unwrap();
    assert_eq!(text(grid), "  # \n##  \n    ");
    let mut grid = blank(2, 2);
    grid.ellipse(i32::MAX, i32::MIN, 3, 3, b'#').unwrap();
    assert_eq!(text(grid), "  \n  ");
    assert!(blank(2, 2).ellipse(0, 0, 0, 1, b'#').is_err());
    assert!(blank(2, 2).ellipse(0, 0, 1, 1, b'\n').is_err());
}

#[test]
fn curve_bends_towards_its_control_point_and_stays_joined() {
    let mut grid = blank(9, 3);
    // The control point may lie outside the grid.
    grid.curve((0, 2), (4, -2), (8, 2), b'#').unwrap();
    assert_eq!(text(grid), "   ###   \n ##   ## \n#       #");
    let mut grid = blank(7, 4);
    grid.curve((0, 0), (6, 0), (6, 3), b'#').unwrap();
    assert_eq!(text(grid), "####   \n    ## \n      #\n      #");
    // A control point on the line, or at an end, draws the straight line.
    for control in [(2, 0), (0, 0), (4, 0)] {
        let mut grid = blank(5, 1);
        grid.curve((0, 0), control, (4, 0), b'*').unwrap();
        assert_eq!(text(grid), "*****");
    }
    let mut grid = blank(2, 1);
    grid.curve((1, 0), (1, 0), (1, 0), b'.').unwrap();
    assert_eq!(text(grid), " .");
    assert!(blank(2, 2).curve((0, 0), (4097, 0), (1, 1), b'#').is_err());
    assert!(blank(2, 2).curve((0, -4097), (0, 0), (1, 1), b'#').is_err());
    assert!(blank(2, 2).curve((0, 0), (0, 0), (1, 1), b'\n').is_err());
}

#[test]
fn fill_area_is_solid_clipped_and_validated() {
    let mut grid = blank(4, 3);
    grid.fill_area(-1, 1, 3, 9, b'#').unwrap();
    assert_eq!(text(grid), "    \n##  \n##  ");
    let mut grid = blank(2, 2);
    grid.fill_area(i32::MAX, i32::MIN, usize::MAX, usize::MAX, b'x')
        .unwrap();
    assert_eq!(text(grid), "  \n  ");
    let mut grid = blank(2, 2);
    grid.fill_area(0, 0, usize::MAX, usize::MAX, b'x').unwrap();
    assert_eq!(text(grid), "xx\nxx");
    assert!(blank(2, 2).fill_area(0, 0, 1, 1, b'\n').is_err());
}

#[test]
fn flood_fill_replaces_only_the_four_connected_run() {
    let mut grid = canvas("#####\n#   #\n#####\n     ");
    grid.flood_fill(2, 1, b'.').unwrap();
    assert_eq!(text(grid), "#####\n#...#\n#####\n     ");
    // Corners touch the start cell only diagonally, so they stay blank.
    let mut grid = canvas(" # \n# #\n # ");
    grid.flood_fill(0, 0, b'.').unwrap();
    assert_eq!(text(grid), ".# \n# #\n # ");
    let mut grid = canvas("ab\nab");
    grid.flood_fill(0, 0, b'a').unwrap();
    grid.flood_fill(5, 5, b'z').unwrap();
    assert_eq!(text(grid), "ab\nab");
    assert!(blank(1, 1).flood_fill(0, 0, 0x7f).is_err());
}

const LINEAR: GradientStyle = GradientStyle {
    radial: false,
    dither: false,
};
const RADIAL: GradientStyle = GradientStyle {
    radial: true,
    dither: false,
};

#[test]
fn gradient_fill_spreads_the_ramp_along_the_drag_within_the_run() {
    let mut grid = blank(5, 1);
    grid.gradient_fill((0, 0), (4, 0), b"abcde", LINEAR)
        .unwrap();
    assert_eq!(text(grid), "abcde");
    // Before the start and past the end, the first and last characters hold.
    let mut grid = blank(7, 1);
    grid.gradient_fill((1, 0), (3, 0), b"abc", LINEAR).unwrap();
    assert_eq!(text(grid), "aabcccc");
    // Only the run of the start cell's character changes.
    let mut grid = canvas("#####\n#   #\n#####");
    grid.gradient_fill((1, 1), (3, 1), b"123", LINEAR).unwrap();
    assert_eq!(text(grid), "#####\n#123#\n#####");
    // The ramp may hold the character it replaces.
    let mut grid = blank(3, 1);
    grid.gradient_fill((0, 0), (2, 0), b" x", LINEAR).unwrap();
    assert_eq!(text(grid), " xx");
}

#[test]
fn radial_gradient_counts_rows_double() {
    let mut grid = blank(5, 3);
    grid.gradient_fill((2, 1), (4, 1), b"abc", RADIAL).unwrap();
    // One row up is as far as 2 columns across.
    assert_eq!(text(grid), "ccccc\ncbabc\nccccc");
}

#[test]
fn dithered_gradient_mixes_the_2_nearest_characters_in_a_4_by_4_pattern() {
    let dither = GradientStyle {
        radial: false,
        dither: true,
    };
    // Columns 0 to 8 run from a to c: column 1 is a quarter of the way to b, column 2 half and
    // column 3 three quarters, so the 4 x 4 block of columns 0 to 3 holds 0 + 0 + 2 + 4 b.
    let mut grid = blank(9, 4);
    grid.gradient_fill((0, 0), (8, 0), b"abc", dither).unwrap();
    assert_eq!(text(grid), "aabbbbccc\naaabbbbcc\naabbbbccc\naaabbbbcc");
    // At a character exactly, every cell takes it.
    let mut grid = blank(4, 4);
    grid.gradient_fill((0, 0), (0, 0), b"ab", dither).unwrap();
    assert_eq!(text(grid), "aaaa\naaaa\naaaa\naaaa");
}

#[test]
fn gradient_fill_without_length_or_start_uses_the_first_character_or_nothing() {
    for style in [LINEAR, RADIAL] {
        let mut grid = blank(2, 1);
        grid.gradient_fill((0, 0), (0, 0), b"ab", style).unwrap();
        assert_eq!(text(grid), "aa");
        let mut grid = blank(2, 1);
        grid.gradient_fill((5, 0), (0, 0), b"ab", style).unwrap();
        assert_eq!(text(grid), "  ");
    }
    assert!(
        blank(1, 1)
            .gradient_fill((0, 0), (0, 0), b"", LINEAR)
            .is_err()
    );
    assert!(
        blank(1, 1)
            .gradient_fill((0, 0), (0, 0), b"a\n", LINEAR)
            .is_err()
    );
}

#[test]
fn flood_fill_covers_the_largest_grid() {
    let mut grid = blank(apollinaire_ascii::MAX_WIDTH, apollinaire_ascii::MAX_HEIGHT);
    grid.flood_fill(100, 100, b'~').unwrap();
    assert!(grid.finish().cells().iter().all(|cell| *cell == b'~'));
}

#[test]
fn diagram_boxes_have_corners_labels_and_join_crossings() {
    let mut grid = blank(13, 5);
    grid.diagram_box((10, 4), (0, 0), "VARROCK").unwrap();
    assert_eq!(
        text(grid),
        "+---------+  \n|         |  \n| VARROCK |  \n|         |  \n+---------+  "
    );
    let mut grid = blank(7, 5);
    grid.diagram_box((0, 0), (4, 2), "").unwrap();
    grid.diagram_box((2, 1), (6, 4), "").unwrap();
    assert_eq!(text(grid), "+---+  \n| +-+-+\n+-+-+ |\n  |   |\n  +---+");
    let mut grid = blank(5, 3);
    grid.diagram_box((0, 0), (4, 2), "LUMBRIDGE").unwrap();
    assert_eq!(text(grid), "+---+\n|LUM|\n+---+");
}

#[test]
fn connectors_bend_once_join_boxes_and_point_their_arrows() {
    let mut grid = blank(8, 4);
    grid.connector((0, 0), (6, 3), true).unwrap();
    assert_eq!(text(grid), "------+ \n      | \n      | \n      v ");
    let mut grid = blank(3, 5);
    grid.connector((0, 4), (2, 0), true).unwrap();
    assert_eq!(text(grid), "+->\n|  \n|  \n|  \n|  ");
    for (end, head) in [
        ((0, 2), b'<'),
        ((2, 0), b'^'),
        ((4, 2), b'>'),
        ((2, 4), b'v'),
    ] {
        let mut grid = blank(5, 5);
        grid.connector((2, 2), end, true).unwrap();
        assert_eq!(grid.get(end.0, end.1), Some(head));
    }
    let mut grid = blank(3, 3);
    grid.connector((1, 1), (1, 1), true).unwrap();
    assert_eq!(text(grid), "   \n + \n   ");
}

#[test]
fn connectors_cross_lines_and_attach_to_box_edges() {
    let mut grid = blank(7, 5);
    grid.connector((3, 0), (3, 4), false).unwrap();
    grid.connector((0, 2), (6, 2), true).unwrap();
    assert_eq!(text(grid), "   |   \n   |   \n---+-->\n   |   \n   |   ");
    let mut grid = blank(8, 3);
    grid.diagram_box((0, 0), (3, 2), "").unwrap();
    grid.connector((3, 1), (7, 1), true).unwrap();
    assert_eq!(text(grid), "+--+    \n|  +--->\n+--+    ");
}

#[test]
fn arrowheads_keep_the_edges_they_reach_and_join_lines_that_cross_them() {
    let mut grid = blank(8, 3);
    grid.diagram_box((4, 0), (7, 2), "").unwrap();
    grid.connector((0, 1), (4, 1), true).unwrap();
    assert_eq!(text(grid), "    +--+\n--->|  |\n    +--+");
    let mut grid = blank(8, 3);
    grid.connector((3, 0), (3, 2), false).unwrap();
    grid.diagram_box((4, 0), (7, 2), "").unwrap();
    grid.connector((0, 1), (4, 1), true).unwrap();
    assert_eq!(text(grid), "   |+--+\n-->+|  |\n   |+--+");
    // Every cell before the edge is a junction, so no arrowhead fits.
    let mut grid = blank(5, 3);
    for x in 1..4 {
        grid.connector((x, 0), (x, 2), false).unwrap();
    }
    grid.diagram_box((4, 0), (4, 2), "").unwrap();
    grid.connector((1, 1), (4, 1), true).unwrap();
    assert_eq!(text(grid), " |||+\n +++|\n |||+");
    let mut grid = blank(5, 3);
    grid.connector((2, 0), (2, 2), true).unwrap();
    grid.connector((0, 2), (4, 2), false).unwrap();
    assert_eq!(text(grid), "  |  \n  |  \n--+--");
}

#[test]
fn diagram_output_is_plain_ascii_and_input_is_validated() {
    let mut grid = blank(4, 4);
    assert!(grid.diagram_box((0, 0), (3, 3), "caf\u{e9}").is_err());
    assert!(grid.diagram_box((0, 0), (5000, 3), "").is_err());
    assert!(grid.connector((0, 0), (0, -5000), false).is_err());
    grid.diagram_box((-3, -3), (9, 9), "").unwrap();
    grid.connector((-2, 1), (9, 1), true).unwrap();
    let frame = grid.finish();
    assert!(frame.cells().iter().all(|b| b" +-|<>^v".contains(b)));
}

#[test]
fn tables_size_columns_to_their_widest_cell_and_rule_the_chosen_rows() {
    let ledger = "Item\tQty\nRune scimitar\t1\n Lobster \t 28 \n";
    assert_eq!(
        table(ledger, b'\t', TableRules::Header).unwrap().text(),
        "+---------------+-----+\n\
         | Item          | Qty |\n\
         +---------------+-----+\n\
         | Rune scimitar | 1   |\n\
         | Lobster       | 28  |\n\
         +---------------+-----+"
    );
    assert_eq!(
        table("a,b\nc,d", b',', TableRules::Every).unwrap().text(),
        "+---+---+\n| a | b |\n+---+---+\n| c | d |\n+---+---+"
    );
    assert_eq!(
        table("a|b\r\n\r\nc", b'|', TableRules::None)
            .unwrap()
            .text(),
        "+---+---+\n| a | b |\n| c |   |\n+---+---+"
    );
    // One row has no header to rule off; an empty cell keeps its padding.
    assert_eq!(
        table("|x", b'|', TableRules::Header).unwrap().text(),
        "+--+---+\n|  | x |\n+--+---+"
    );
}

#[test]
fn tables_fill_every_row_a_drawing_has() {
    for (rules, most) in [
        (TableRules::Header, 253),
        (TableRules::Every, 127),
        (TableRules::None, 254),
    ] {
        table(&"a\n".repeat(most), b'|', rules).unwrap();
        let error = table(&"a\n".repeat(most + 1), b'|', rules).unwrap_err();
        assert_eq!(error, "The table is taller than 256 rows");
    }
}

#[test]
fn tables_refuse_blank_text_unprintable_bytes_and_oversized_results() {
    for blank in ["", "\n \n"] {
        assert_eq!(
            table(blank, b'\t', TableRules::Header).unwrap_err(),
            "A table needs at least one row of text"
        );
    }
    assert!(
        table("a\tb", b',', TableRules::Header)
            .unwrap_err()
            .contains("printable ASCII")
    );
    assert!(table("caf\u{e9}", b',', TableRules::Header).is_err());
    assert_eq!(
        table("a", b'\n', TableRules::Header).unwrap_err(),
        "The separator must be a tab or printable ASCII"
    );
    // The line and byte are named, and a CR is dropped only before LF.
    assert_eq!(
        table("a,b\nc,d\x07", b',', TableRules::Header).unwrap_err(),
        "Line 2: byte 4 is 0x07, not printable ASCII"
    );
    assert_eq!(
        table("a,b\r", b',', TableRules::Header).unwrap_err(),
        "Line 1: byte 4 is 0x0d, not printable ASCII"
    );
    assert!(table("a,b\r\nc,d\r\n", b',', TableRules::Header).is_ok());
    assert_eq!(
        table(&"x".repeat(600), b',', TableRules::Header).unwrap_err(),
        "The table is wider than 512 columns"
    );
    // Many empty columns are refused by width before any rule is drawn.
    assert_eq!(
        table(&",".repeat(200_000), b',', TableRules::Header).unwrap_err(),
        "The table is wider than 512 columns"
    );
    assert!(table(&"x\n".repeat(300), b',', TableRules::Header).is_err());
}

/// Rows padded with spaces to the widest, as a frame holds them.
fn padded(rows: &[&str]) -> String {
    let width = rows.iter().map(|r| r.len()).max().unwrap();
    let rows: Vec<String> = rows.iter().map(|r| format!("{r:width$}")).collect();
    rows.join("\n")
}

#[test]
fn trees_draw_indented_outlines_with_ascii_branches() {
    let outline = "src\n  lib.rs\n  web\n      draw.rs\n      tests.rs\n  main.rs\n";
    assert_eq!(
        tree(outline).unwrap().text(),
        padded(&[
            "src",
            "|-- lib.rs",
            "|-- web",
            "|   |-- draw.rs",
            "|   `-- tests.rs",
            "`-- main.rs",
        ])
    );
    // Several roots, a dedent of more than one level, blank lines and CRLF.
    let outline =
        "Misthalin\r\n Varrock\r\n  Palace\r\n\r\n Lumbridge\r\nKandarin\r\n Ardougne\r\n   Castle";
    assert_eq!(
        tree(outline).unwrap().text(),
        padded(&[
            "Misthalin",
            "|-- Varrock",
            "|   `-- Palace",
            "`-- Lumbridge",
            "Kandarin",
            "`-- Ardougne",
            "    `-- Castle",
        ])
    );
}

#[test]
fn trees_refuse_unmatched_dedents_tabs_and_blank_outlines() {
    assert_eq!(
        tree("a\n    b\n  c").unwrap_err(),
        "Line 3: its indentation matches no outer line"
    );
    assert_eq!(
        tree("a\n\tb").unwrap_err(),
        "Line 2: indent with spaces, not tabs"
    );
    assert_eq!(
        tree(" \n").unwrap_err(),
        "A tree needs at least one line of text"
    );
    // A first line that is indented is a root like any other at that depth.
    assert_eq!(tree("  a\n  b").unwrap().text(), "a\nb");
    // A dedent past every earlier line matches none of them either.
    assert_eq!(
        tree("  a\nb").unwrap_err(),
        "Line 2: its indentation matches no outer line"
    );
    assert!(tree("a\n caf\u{e9}").is_err());
    assert!(tree("root\r").is_err());
    assert!(tree(&"x\n".repeat(300)).is_err());
}

fn chart(source: &str) -> String {
    flowchart(source).unwrap().text()
}

// The expected drawings below follow the layout rules: boxes are their text plus 4 wide, and
// wider where several links leave or arrive, 2 apart and centred; a rank is placed over the
// ports above it, then under the ports below it; a link that does not line up turns once in a
// lane of the channel between ranks, and an arrowhead stops one cell short of its box.
#[test]
fn flowcharts_rank_boxes_and_route_links_between_them() {
    let two = padded(&[
        "+---+", "| A |", "+-+-+", "  v  ", "+---+", "| B |", "+---+",
    ]);
    assert_eq!(chart("flowchart TD\n  A --> B"), two);
    assert_eq!(
        chart("```mermaid\nflowchart TD; A-->B; B-.->C; C==>D; D---E\n```"),
        padded(&[
            "+---+", "| A |", "+-+-+", "  v  ", "+---+", "| B |", "+-+-+", "  v  ", "+---+",
            "| C |", "+-+-+", "  v  ", "+---+", "| D |", "+-+-+", "  |  ", "+-+-+", "| E |",
            "+---+",
        ])
    );
    // Fanning out and back in: each jog takes the first lane where it cuts the fewest links.
    assert_eq!(
        chart("flowchart TD\n  A --> B & C\n  B --> D\n  C --> D"),
        padded(&[
            "  +-----+   ",
            "  |  A  |   ",
            "  +-+-+-+   ",
            "    | |     ",
            "  +-+ +--+  ",
            "  v      v  ",
            "+---+  +---+",
            "| B |  | C |",
            "+-+-+  +-+-+",
            "  |      |  ",
            "  | +----+  ",
            "  v v       ",
            "+-----+     ",
            "|  D  |     ",
            "+-----+     ",
        ])
    );
    // A rank is reordered to uncross its links: D moves under A and C under B.
    assert_eq!(
        chart("graph TD\nC\nD\nA --> D\nB --> C"),
        padded(&[
            "+---+  +---+",
            "| A |  | B |",
            "+-+-+  +-+-+",
            "  v      v  ",
            "+---+  +---+",
            "| D |  | C |",
            "+---+  +---+",
        ])
    );
    // A longer arrow passes through a rank of its own.
    assert_eq!(
        chart("graph TD\n  A ---> B"),
        padded(&[
            "+---+", "| A |", "+-+-+", "  |  ", "  |  ", "  v  ", "+---+", "| B |", "+---+"
        ])
    );
    // Link text takes the first rank of its link, and the line runs under it.
    assert_eq!(
        chart("graph TD\n  A -->|a long label here| B\n  A --> C"),
        padded(&[
            "     +-----+            ",
            "     |  A  |            ",
            "     +-+-+-+            ",
            "       | |              ",
            "  +----+ +-----+        ",
            "  v            |        ",
            "+---+          |        ",
            "| C |  a long label here",
            "+---+          |        ",
            "               v        ",
            "             +---+      ",
            "             | B |      ",
            "             +---+      ",
        ])
    );
    // A cycle: the link back up keeps its arrowhead at the box it points to.
    assert_eq!(
        chart("graph TD\n  A --> B --> C --> A"),
        padded(&[
            " +-----+", " |  A  |", " +-+---+", "   | ^  ", "  ++ +-+", "  v    |", "+---+  |",
            "| B |  |", "+-+-+  |", "  |    |", "  | +--+", "  v |   ", "+---+-+ ", "|  C  | ",
            "+-----+ ",
        ])
    );
    // Across and mirrored: LR, BT with text, and RL with arrowheads at both ends.
    assert_eq!(
        chart("graph LR\n  A --> B"),
        padded(&["+---+ +---+", "| A +>| B |", "+---+ +---+"])
    );
    assert_eq!(
        chart("flowchart BT\n  A -- go --> B"),
        padded(&[
            "+---+", "| B |", "+---+", "  ^  ", "  go ", "  |  ", "+-+-+", "| A |", "+---+"
        ])
    );
    assert_eq!(
        chart("flowchart RL\n  A <--> B"),
        padded(&["+---+  +---+", "| B |<>| A |", "+---+  +---+"])
    );
}

#[test]
fn flowcharts_keep_crossing_links_apart() {
    // N2 -> N1 and N5 -> N3 each leave from the column where the other arrives, so neither
    // can turn first: N2 -> N1, the later link, takes a second jog through column 20.
    assert_eq!(
        chart("flowchart TD\n  N2 --> N4\n  N5 --> N3\n  N2 --> N3\n  N5 --> N1\n  N2 --> N1"),
        padded(&[
            "      +-------+  +-----+",
            "      |  N2   |  | N5  |",
            "      +-+-+-+-+  +-+-+-+",
            "        | | |      | |  ",
            "  +-----+ | +------|+|  ",
            "  |       | +------+||  ",
            "  |       | |      ++|  ",
            "  v       v v      v v  ",
            "+----+  +-----+  +-----+",
            "| N4 |  | N3  |  | N1  |",
            "+----+  +-----+  +-----+",
        ])
    );
    // Where links cross, the vertical line is kept, so `+` marks only bends and box edges.
    let k33 = "flowchart TD\n  A & B & C --> D & E & F";
    let drawn = chart(k33);
    assert_eq!(drawn.matches('v').count(), 9);
    assert!(drawn.contains("-|-"), "{drawn}");
    assert_eq!(chart(k33), drawn);
    // B -> D would fit in the first lane, but from there it cuts B -> C twice.
    assert_eq!(
        chart("flowchart TD\n  A & B --> C & D"),
        padded(&[
            "   +-----+  +-----+",
            "   |  A  |  |  B  |",
            "   +-+-+-+  +-+-+-+",
            "     | |      | |  ",
            "  +--+ +---+  | |  ",
            "  | +------|--+ |  ",
            "  | |      | +--+  ",
            "  v v      v v     ",
            "+-----+  +-----+   ",
            "|  C  |  |  D  |   ",
            "+-----+  +-----+   ",
        ])
    );
    // Bends in one lane keep a gap: the 2 links to D would touch, so the upper takes the next.
    assert_eq!(
        chart("graph LR\n  A --> F\n  A --> D\n  A --> D"),
        padded(&[
            "         +---+",
            "+---+ +->| F |",
            "|   | |  +---+",
            "|   +-+       ",
            "|   |    +---+",
            "| A +--+ |   |",
            "|   |  +>|   |",
            "|   +-+  | D |",
            "|   | +->|   |",
            "+---+    |   |",
            "         +---+",
        ])
    );
    // A lane for each crossing saved would take this past 256 rows, so its lanes are packed.
    let ranks = ["A", "B", "C", "D", "E", "F", "G"].map(|rank| {
        (1..8)
            .map(|n| format!("{rank}{n}"))
            .collect::<Vec<_>>()
            .join(" & ")
    });
    let dense = chart(&format!("flowchart TD\n  {}", ranks.join(" --> ")));
    assert_eq!(dense.lines().count(), 213);
    // Across the page lanes are columns, and packed ones may fit a narrower limit as well.
    let width = |limit| {
        let across = "flowchart LR\n  A & B --> C & D";
        mermaid_with_max_width(across, limit).unwrap().width()
    };
    assert_eq!((width(15), width(14)), (15, 14));
    // Links that all meet one box never need to cross, whichever way they run.
    let names: Vec<String> = (0..40).map(|n| format!("N{n}")).collect();
    for direction in ["TB", "BT", "LR", "RL"] {
        for count in 2..=names.len() {
            let boxes = names[..count].join(" & ");
            for links in [format!("{boxes} --> Z"), format!("Z --> {boxes}")] {
                let drawn = chart(&format!("flowchart {direction}\n  {links}"));
                assert!(!drawn.contains("-|") && !drawn.contains("|-"), "{drawn}");
            }
        }
    }
}

#[test]
fn flowcharts_read_every_shape_and_link_form_alike() {
    let boxed = padded(&[
        "+---+", "| x |", "+-+-+", "  v  ", "+---+", "| B |", "+---+",
    ]);
    for node in [
        "A[x]",
        "A(x)",
        "A{x}",
        "A((x))",
        "A(((x)))",
        "A([x])",
        "A[[x]]",
        "A[(x)]",
        "A{{x}}",
        "A>x]",
        "A[/x/]",
        "A[/x\\]",
        "A[\\x\\]",
        "A[\\x/]",
        "A[\"x\"]",
        "A[ x ]",
        "A[\"x\" ]",
        "A[x]:::warm",
    ] {
        assert_eq!(chart(&format!("graph TD\n{node} --> B")), boxed, "{node}");
    }
    assert_eq!(chart("graph TD\nA --> B\nA[x]"), boxed);
    // Styling is skipped to the end of its statement, not its line.
    assert_eq!(
        chart("graph TD; A --> B; style A fill:#f00; B --> C;"),
        chart("graph TD; A --> B; B --> C")
    );
    // Mermaid's `style.*:\S*#.*;` rewrite drops the line's last `;`, so it joins the statements
    // either side, and Mermaid reads `style A fill:#f00 B --> C`.
    for source in [
        "graph TD; A --> B; style A fill:#f00; B --> C",
        "graph TD\nA[style:#1] --> B; C --> D",
    ] {
        assert_eq!(
            flowchart(source).unwrap_err(),
            format!(
                "Line {}: Mermaid's style or classDef rewrite drops this ;, joining the statements either side; put the next statement on its own line",
                source.lines().count()
            ),
            "{source}"
        );
    }
    // When both rewrites fire, the first-dropped `;` alone may follow the second.
    assert_eq!(
        chart("graph TD\nA --> B; style A fill:#f00; classDef w fill:#f96;;"),
        chart("graph TD; A --> B")
    );
    assert_eq!(
        chart("graph TD; A --> B; style A fill:#f00;  "),
        chart("graph TD; A --> B")
    );
    assert_eq!(
        chart("graph TD; A --> B; classDef warm fill:#f96;class A warm; B --> C;"),
        chart("graph TD; A --> B; B --> C")
    );
    let arrow = chart("graph TD\nA --> B");
    for source in [
        "graph\nA -.-> B",
        "flowchart TB\nA ==> B",
        "flowchart TD;A-->B;",
        "graph TD\n%% a comment\n\nA:::warm\t-->\tB\r\nclassDef warm fill:#f96\nclass A warm\nstyle A fill:#f00\nlinkStyle 0 stroke:#f00",
        "~~~\ngraph TD\nA --> B\n~~~\n",
        "```\ngraph TD\nA --> B\n```\n\n",
    ] {
        assert_eq!(chart(source), arrow, "{source}");
    }
    let open = chart("graph TD\nA --- B");
    assert_eq!(
        open,
        padded(&[
            "+---+", "| A |", "+-+-+", "  |  ", "+-+-+", "| B |", "+---+"
        ])
    );
    // A name starting with o or x is a node, not a circle or cross end.
    assert_eq!(
        chart("graph TD\nA --- xray"),
        padded(&[
            " +---+", " | A |", " +-+-+", "   |", "+--+---+", "| xray |", "+------+"
        ])
    );
    assert_eq!(chart("graph TD\nA -.- B"), open);
    assert_eq!(chart("graph TD\nA === B"), open);
    let text = chart("graph TD\nA -->|t| B");
    for source in [
        "graph TD\nA -- t --> B",
        "graph TD\nA -. t .-> B",
        "graph TD\nA == t ==> B",
    ] {
        assert_eq!(chart(source), text, "{source}");
    }
    assert_eq!(
        chart("graph TD\nA -- t --- B"),
        chart("graph TD\nA ---|t| B")
    );
    assert_eq!(chart("graph TD\nA -..-> B"), chart("graph TD\nA ---> B"));
    assert_eq!(chart("graph TD\nA ===> B"), chart("graph TD\nA ---> B"));
    assert_eq!(
        chart("graph TD\nA <-- t --> B"),
        chart("graph TD\nA <-->|t| B")
    );
}

#[test]
fn flowchart_text_reads_mermaid_entity_codes() {
    // Node and link text decode decimal codes and HTML names for printable ASCII; a `;`
    // inside a code ends no statement.
    assert_eq!(
        chart("graph LR\nA[a#59;b] -->|#quot;q#quot;| B[#35;1]; B -- #lt;#62; --> C"),
        "+-----+     +----+    +---+\n| a;b +-\"q\">| #1 +-<>>| C |\n+-----+     +----+    +---+"
    );
    // Every HTML name Mermaid 13.0.0 decodes for printable ASCII, and decimal codes with leading zeros.
    let names = "#excl;#num;#dollar;#percnt;#amp;#apos;#lpar;#rpar;#ast;#plus;\
        #comma;#period;#sol;#colon;#semi;#lt;#equals;#gt;#quest;#commat;#lsqb;\
        #bsol;#rsqb;#lowbar;#grave;#lcub;#verbar;#vert;#rcub;#nbsp;#065;#0126;";
    assert_eq!(
        chart(&format!("graph TD\nA[\"{names}\"] --> B")),
        chart("graph TD\nA[\"!#$%&'()*+,./:;<=>?@[\\]_`{||} A~\"] --> B")
    );
    assert_eq!(
        chart("graph TD\nA[#quot;] --> B"),
        chart("graph TD\nA[x] --> B").replace('x', "\"")
    );
    // Additional Mermaid 13.0.0 named entities with ASCII forms.
    assert_eq!(
        chart("graph TD\nA[\"a#shy;b #sect;1 #pound;2 #euro;3 c #rArr; d #hArr; e\"] --> B"),
        chart("graph TD\nA[\"ab sec.1 GBP2 EUR3 c => d <=> e\"] --> B")
    );
    // Names Mermaid 13.0.0 leaves literal are refused as `#name;` and kept literal as `&name;`.
    for alias in [
        "QUOT",
        "AMP",
        "midast",
        "LT",
        "GT",
        "lbrack",
        "rbrack",
        "Hat",
        "UnderBar",
        "DiacriticalGrave",
        "lbrace",
        "VerticalLine",
        "rbrace",
        "NonBreakingSpace",
        "cross",
    ] {
        assert_eq!(
            flowchart(&format!("graph TD\nA[#{alias};] --> B")).unwrap_err(),
            format!("Line 2: #{alias}; is not an entity for a printable ASCII character"),
            "#{alias};"
        );
        assert!(
            chart(&format!("graph TD\nA[\"&{alias};\"] --> B")).contains(&format!("&{alias};")),
            "&{alias};"
        );
    }
    // A `#` that starts no code stays as written.
    for kept in ["#;", "# 59;", "C#", "Issue #1", "#xyz"] {
        assert_eq!(
            chart(&format!("graph TD\nA[\"{kept}\"] --> B")),
            chart(&format!(
                "graph TD\nA[\"{}\"] --> B",
                kept.replace('#', "#35;")
            )),
            "{kept}"
        );
        assert!(
            chart(&format!("graph TD\nA[{kept}] --> B")).contains(kept),
            "{kept}"
        );
    }
    // A code for a character outside printable ASCII, or an unknown name, is refused.
    for code in ["#8734;", "#infin;", "#0;", "#127;", "#heart;"] {
        for source in [
            format!("graph TD\nA[{code}] --> B"),
            format!("graph TD\nA -->|{code}| B"),
            format!("graph TD\nA -- {code} --> B"),
        ] {
            assert_eq!(
                flowchart(&source).unwrap_err(),
                format!("Line 2: {code} is not an entity for a printable ASCII character"),
                "{source}"
            );
        }
    }
}

/// Node and link text Mermaid 12.3.0 draws as other than its text is refused, in brackets,
/// quotes and both link text forms; checked with its `getVertices` and `getEdges`.
#[test]
fn flowchart_text_mermaid_draws_differently_is_refused() {
    let refused = [
        // KaTeX maths.
        (
            "$$x^2$$",
            "text holding $$ twice is drawn by Mermaid as maths; put a space between 2 of the $",
        ),
        (
            "a $$ b $$",
            "text holding $$ twice is drawn by Mermaid as maths; put a space between 2 of the $",
        ),
        // A hexadecimal code, which Mermaid shows as `&x3B;` (`#x3B` where a style rewrite drops
        // its `;`).
        (
            "x #x3B; y",
            "write #x3B; in decimal; Mermaid draws no hexadecimal code as its character",
        ),
        (
            "#X3b;",
            "write #X3b; in decimal; Mermaid draws no hexadecimal code as its character",
        ),
        // A decimal code naming no character, which Mermaid shows as U+FFFD.
        (
            "x #99999999; y",
            "remove #99999999;, which names no character (Mermaid draws U+FFFD)",
        ),
        (
            "#1114112;",
            "remove #1114112;, which names no character (Mermaid draws U+FFFD)",
        ),
        (
            "#55296;",
            "remove #55296;, which names no character (Mermaid draws U+FFFD)",
        ),
        (
            "#99999999999;",
            "remove #99999999999;, which names no character (Mermaid draws U+FFFD)",
        ),
    ];
    for (text, message) in refused {
        for source in [
            format!("graph TD\nA[{text}] --> B"),
            format!("graph TD\nA[\"{text}\"] --> B"),
            format!("graph TD\nA -->|{text}| B"),
            format!("graph TD\nA -- {text} --> B"),
        ] {
            assert_eq!(
                flowchart(&source).unwrap_err(),
                format!("Line 2: {message}"),
                "{source}"
            );
        }
    }
    // Mermaid's `style` and `classDef` rewrite drops the line's last `;`: `A[lifestyle:#59; b]`
    // shows `lifestyle:#59 b`. Only a `;` in the text it drops is refused.
    for source in [
        "graph TD\nA[lifestyle:#59; b]",
        "graph TD\nA[a] --> B[classDef:#59; b]",
        "graph TD\nA[x] --> B[style:#59; z]",
        "graph TD\nA -->|style:#59; z| B",
    ] {
        assert_eq!(
            flowchart(source).unwrap_err(),
            "Line 2: Mermaid's style or classDef rewrite drops the ; in this text; end the line with ;",
            "{source}"
        );
    }
    // Text Mermaid shows as written is drawn: no rewrite without `:` before the `#`, a rewrite
    // dropping a `;` outside the text, and a `fa`, `:fa-` or `$` that is no icon or maths
    // (Mermaid 12.3.0's `/(fa[bklrs]?):fa-([\w-]+)/g` and `/\$\$(.*?)\$\$/g`).
    for (source, shown) in [
        ("graph TD\nA[style #59; b]", "style ; b"),
        ("graph TD\nA[\"a; b\"] --> B; style B fill:#f9f;", "a; b"),
        ("graph TD\nA[a#59;b] --> B; style B fill:#f9f;", "a;b"),
        ("graph TD\nA[lifestyle:#59; b];", "lifestyle:; b"),
        ("graph TD\nA[Revenue $$$] --> B", "Revenue $$$"),
        ("graph TD\nA[see x:fa-y] --> B", "see x:fa-y"),
        ("graph TD\nA[FA:fa-user] --> B", "FA:fa-user"),
        ("graph TD\nA[fa:fa- x] --> B", "fa:fa- x"),
        ("graph TD\nA[see fas:fa-user] --> B", "see fas:fa-user"),
        ("graph TD\nA[x fa y]", "x fa y"),
        ("graph TD\nA[a $ b $ c]", "a $ b $ c"),
    ] {
        assert!(
            flowchart(source).unwrap().text().contains(shown),
            "{source}"
        );
    }
}

#[test]
fn flowcharts_refuse_what_they_cannot_draw_with_its_line() {
    for (source, error) in [
        ("", "A flowchart starts with flowchart or graph"),
        ("graph TD\n", "A flowchart needs at least one node"),
        (
            "graph XY",
            "Line 1: the direction XY is not one of TD, TB, BT, LR or RL",
        ),
        (
            "sequenceDiagram",
            "Line 1: a flowchart starts with flowchart or graph and a direction",
        ),
        (
            "pie LR",
            "Line 1: a flowchart starts with flowchart or graph and a direction",
        ),
        (
            "graph TD\nA --> caf\u{e9}",
            "Line 2: a node is named with ASCII letters, digits and _; other letters go in its text",
        ),
        ("graph TD\nA[a\tb] --> B", "Line 2: text holds a tab"),
        (
            "graph TD\nclick A go",
            "A flowchart needs at least one node",
        ),
        (
            "graph TD\ndirection up",
            "Line 2: the direction up is not one of TD, TB, BT, LR or RL",
        ),
        (
            "graph TD\nA[x",
            "Line 2: the shape at column 2 is not closed",
        ),
        (
            "graph TD\nA[\"x] --> B",
            "Line 2: the shape at column 2 is not closed",
        ),
        (
            "graph TD\nA[\"x\" (y)] --> B",
            "Line 2: the shape at column 2 is not closed",
        ),
        (
            "graph TD\nA x--o B",
            "Line 2: the link at column 3 has different marks at its ends",
        ),
        (
            "graph TD\nA <-- text --x B",
            "Line 2: the link at column 3 has different marks at its ends",
        ),
        (
            "graph TD\nA o--- B",
            "Line 2: the link at column 3 has a mark at its start only",
        ),
        (
            "graph TD\nA x-- B",
            "Line 2: the link at column 3 has a mark at its start only",
        ),
        (
            "graph TD\nA --o A",
            "Line 2: a link from a node to itself is drawn only as -->",
        ),
        (
            "graph TD\nA e1@--> B\ne1@{ animate: true",
            "Line 3: the link's metadata at column 1 is not closed",
        ),
        (
            "graph TD\nA e1@ B",
            "Line 2: expected a link such as --> at column 6",
        ),
        (
            "graph TD\nA <--- B",
            "Line 2: the link at column 3 has an arrowhead at its start only",
        ),
        // The shortest such link is not mistaken for link text that is never closed.
        (
            "graph TD\nA <-- B",
            "Line 2: the link at column 3 has an arrowhead at its start only",
        ),
        (
            "graph TD\nA -> B",
            "Line 2: expected a link such as --> at column 3",
        ),
        (
            "graph TD\nA B",
            "Line 2: expected a link such as --> at column 3",
        ),
        (
            "graph TD\nA -.-. B",
            "Line 2: expected a link such as --> at column 3",
        ),
        (
            "graph TD\nA -- B",
            "Line 2: the link text at column 3 is not closed",
        ),
        (
            "graph TD\nA -- t -- B",
            "Line 2: the link text at column 3 is not closed",
        ),
        (
            "graph TD\nA -->|t B",
            "Line 2: the link text at column 6 is not closed",
        ),
        ("graph TD\nA -- s -->|t| B", "Line 2: a link has text twice"),
        ("graph TD\nA -->|a\tb| B", "Line 2: link text holds a tab"),
        (
            "graph TD\nA --> ",
            "Line 2: expected a node name at column 7",
        ),
        (
            "graph TD\n--> B",
            "Line 2: expected a node name at column 1",
        ),
        (
            "```mermaid\ngraph TD\nA-->B",
            "The code block opened on line 1 is not closed",
        ),
        ("```js\n```", "Line 1: only a mermaid code block is read"),
        (
            "```\ngraph TD\nA\n```\nmore",
            "Line 5: text after the code block",
        ),
    ] {
        assert_eq!(flowchart(source).unwrap_err(), error, "{source}");
    }
    let nodes: String = (0..1025).map(|i| format!("N{i}\n")).collect();
    assert_eq!(
        flowchart(&format!("graph TD\n{nodes}")).unwrap_err(),
        "A flowchart has at most 1024 nodes"
    );
    let group = |name: &str, count: usize| {
        (0..count)
            .map(|i| format!("{name}{i}"))
            .collect::<Vec<_>>()
            .join(" & ")
    };
    assert_eq!(
        flowchart(&format!(
            "graph TD\n{} --> {}",
            group("A", 65),
            group("B", 64)
        ))
        .unwrap_err(),
        "A flowchart has at most 4096 links"
    );
}

#[test]
fn flowcharts_refuse_drawings_over_512_columns_or_256_rows() {
    let chain = |count: usize| -> String {
        (0..count)
            .map(|i| format!("  N{i} --> N{}\n", i + 1))
            .collect()
    };
    // 70 ranks of 3 rows with a row between each: refused before any layout.
    assert_eq!(
        flowchart(&format!("flowchart TD\n{}", chain(69))).unwrap_err(),
        "The flowchart needs at least 279 rows; the limit is 256"
    );
    let row: String = (0..200).map(|i| format!("  N{i}\n")).collect();
    assert_eq!(
        flowchart(&format!("flowchart TD\n{row}")).unwrap_err(),
        "The flowchart needs at least 1888 columns; the limit is 512"
    );
    let column: String = (0..90).map(|i| format!("  N{i}\n")).collect();
    assert_eq!(
        flowchart(&format!("flowchart LR\n{column}")).unwrap_err(),
        "The flowchart needs at least 359 rows; the limit is 256"
    );
    // 64 ranks fit in 255 rows until a jog adds a lane and 2 rows.
    assert_eq!(
        flowchart(&format!("flowchart TD\n{}  N0 --> M\n", chain(63))).unwrap_err(),
        "The flowchart needs 14 columns by 257 rows; the limit is 512 by 256"
    );
    // A link spanning 1,000 ranks needs a row for each and one between each pair, at least:
    // refused before any rank is laid out.
    assert_eq!(
        flowchart(&format!("graph TD\nA {}> B", "-".repeat(1001))).unwrap_err(),
        "The flowchart needs at least 2001 rows; the limit is 256"
    );
    assert_eq!(
        flowchart(&format!("graph LR\nA {}> B", "-".repeat(301))).unwrap_err(),
        "The flowchart needs at least 601 columns; the limit is 512"
    );
    // Links that each fit can still chain into more ranks than fit: 511 ranks need 1,021
    // columns at least, refused before any rank is measured.
    let long = "-".repeat(256);
    assert_eq!(
        flowchart(&format!("graph LR\nA {long}> B {long}> C")).unwrap_err(),
        "The flowchart needs at least 1021 columns; the limit is 512"
    );
    // A box widens to hold its links' ends 2 apart: 4,096 links leaving A need 8,195 columns,
    // refused with the other early checks, before the ranks are ordered.
    assert_eq!(
        flowchart(&format!("graph TD\n{}", "A --> B\n".repeat(4096))).unwrap_err(),
        "The flowchart needs at least 8195 columns; the limit is 512"
    );
    // Arriving and leaving links each count on their own: X's 301 ports need 605 rows whilst
    // every other rank fits.
    assert_eq!(
        flowchart(&format!(
            "graph LR\n{}B ---> X\n",
            "A ----> X\n".repeat(300)
        ))
        .unwrap_err(),
        "The flowchart needs at least 605 rows; the limit is 256"
    );
    assert_eq!(
        flowchart(&format!(
            "graph LR\n{}X ---> B\n",
            "X ----> A\n".repeat(300)
        ))
        .unwrap_err(),
        "The flowchart needs at least 605 rows; the limit is 256"
    );
    // Input over 16 MiB is refused before it is read.
    assert_eq!(
        flowchart(&format!(
            "graph TD\nA{}",
            " ".repeat(apollinaire_ascii::MAX_INPUT_BYTES)
        ))
        .unwrap_err(),
        "The flowchart exceeds the 16 MiB input limit"
    );
}

#[test]
fn cow_files_give_their_art_under_a_tailless_bubble() {
    use apollinaire_ascii::{BorderStyle, bubble::cowsay};
    // An owl drawn for this test, using each substitution and escape a cow file may hold.
    let owl = r#"## An owl drawn for these tests
$the_cow = <<EOC
  $thoughts
   $thoughts  {${eyes}}
      /)  (\\  \$5
     ("\@)$tongue@)  $
EOC

# A comment after the art
"#;
    let expected = [
        "+-----+         ",
        "| Hoo |         ",
        "+-----+         ",
        "  \\             ",
        "   \\  {oo}      ",
        "      /)  (\\  $5",
        "     (\"@)  @)  $",
    ];
    assert_eq!(
        cowsay("Hoo", 40, BorderStyle::Plain, owl).unwrap().text(),
        expected.join("\n")
    );
    assert_eq!(
        cowsay("Hoo", 40, BorderStyle::Plain, &owl.replace('\n', "\r\n"))
            .unwrap()
            .text(),
        expected.join("\n")
    );
    // A single-quoted heredoc is taken as it stands, as Perl would.
    let raw = "$the_cow = <<'EOC';\n$thoughts \\\\\nEOC\n";
    assert_eq!(
        cowsay("Hoo", 40, BorderStyle::Plain, raw).unwrap().text(),
        "+-----+     \n| Hoo |     \n+-----+     \n$thoughts \\\\"
    );
    // Perl ends the variable before these, as the drawing does.
    let ends = "$the_cow = <<EOC;\n$eyes-x\n$eyes'\n$eyes-> |\nEOC\n";
    assert_eq!(
        cowsay("Hoo", 40, BorderStyle::Plain, ends).unwrap().text(),
        "+-----+\n| Hoo |\n+-----+\noo-x   \noo'    \noo-> | "
    );
    for (cow, error) in [
        (
            "$eyes = \"..\" unless ($eyes);\n$the_cow = <<EOC;\nx\nEOC\n",
            "Line 1: only the art is read, and this Perl code would be needed to draw it",
        ),
        (
            "$the_cow = <<EOC;\nx\nEOC\nprint 1;\n",
            "Line 4: only the art is read, and this Perl code would be needed to draw it",
        ),
        (
            "$the_cow = <<EOC;\n$foo\nEOC\n",
            "Line 2: the variable $foo is not drawn",
        ),
        (
            "$the_cow = <<EOC;\n\\e[31m\nEOC\n",
            "Line 2: the escape \\e is not drawn; a backslash keeps only punctuation",
        ),
        (
            "$the_cow = <<EOC;\n@ARGV\nEOC\n",
            "Line 2: an unescaped @ would be read by Perl as an array",
        ),
        (
            "$the_cow = <<EOC;\n$)\nEOC\n",
            "Line 2: an unescaped $ would be read by Perl as a variable",
        ),
        // Perl would read these as array elements, hash entries or package variables, and
        // @- and @+ as its match arrays.
        (
            "$the_cow = <<EOC;\n$eyes[0]\nEOC\n",
            "Line 2: $eyes followed by [ would be read by Perl as part of a larger variable expression",
        ),
        (
            "$the_cow = <<EOC;\n${eyes}[0]\nEOC\n",
            "Line 2: $eyes followed by [ would be read by Perl as part of a larger variable expression",
        ),
        (
            "$the_cow = <<EOC;\n$thoughts{key}\nEOC\n",
            "Line 2: $thoughts followed by { would be read by Perl as part of a larger variable expression",
        ),
        (
            "$the_cow = <<EOC;\n$tongue::x\nEOC\n",
            "Line 2: $tongue followed by :: would be read by Perl as part of a larger variable expression",
        ),
        (
            "$the_cow = <<EOC;\n$eyes'x\nEOC\n",
            "Line 2: $eyes followed by ' would be read by Perl as part of a larger variable expression",
        ),
        (
            "$the_cow = <<EOC;\n$eyes->[0]\nEOC\n",
            "Line 2: $eyes followed by ->[ would be read by Perl as part of a larger variable expression",
        ),
        (
            "$the_cow = <<EOC;\n(@-@)\nEOC\n",
            "Line 2: an unescaped @ would be read by Perl as an array",
        ),
        (
            "$the_cow = <<EOC;\n@+\nEOC\n",
            "Line 2: an unescaped @ would be read by Perl as an array",
        ),
        (
            "$the_cow = <<EOC;\ncaf\u{e9}\nEOC\n",
            "Line 2: Only printable ASCII is allowed: byte 3 is 0xc3",
        ),
        ("$the_cow = <<EOC;\nx\n", "The art has no closing line EOC"),
        (
            "$the_cow = <<EOC;\nx \\\nEOC\n",
            "Line 2: a backslash ends the line",
        ),
        (
            "## no art\n",
            "The cow file has no art: no line such as $the_cow = <<\"EOC\";",
        ),
    ] {
        assert_eq!(
            cowsay("Hoo", 40, BorderStyle::Plain, cow).unwrap_err(),
            error,
            "{cow}"
        );
    }
    // Art that fits on its own can still be too tall under the bubble.
    let tall = format!("$the_cow = <<EOC;\n{}EOC\n", "x\n".repeat(254));
    assert_eq!(
        cowsay("Hoo", 40, BorderStyle::Plain, &tall).unwrap_err(),
        "Dimensions must be 1..=512 columns and 1..=256 rows"
    );
    let huge = "#".repeat(apollinaire_ascii::MAX_INPUT_BYTES + 1);
    assert_eq!(
        cowsay("Hoo", 40, BorderStyle::Plain, &huge).unwrap_err(),
        "The cow file exceeds the 16 MiB input limit"
    );
}

#[test]
fn flowcharts_draw_loops_joined_names_and_links_that_only_place() {
    let drawn = |source: &str| rows(flowchart(source).unwrap());
    assert_eq!(
        drawn("graph TD\nA -->|again| A -->|more| A"),
        ["+---+--+", "| A |  | again, more", "+---+<-+"]
    );
    // An o or x straight after the link is its end, as Mermaid reads it.
    for (joined, spaced) in [
        ("A---oB", "A ---o B"),
        ("A -- text --oB", "A --o|text| B"),
        ("A == text ===x B", "A ===x|text| B"),
        ("A -. text .-oB", "A -.-o|text| B"),
        ("Ao--oB", "Ao --o B"),
        ("A --xylo--> B", "A --x ylo --> B"),
    ] {
        assert_eq!(
            drawn(&format!("graph TD\n{joined}")),
            drawn(&format!("graph TD\n{spaced}")),
            "{joined}"
        );
    }
    for name in ["A-B", "a.b", "a/b", "back-end", "ending-1.2", "default-x"] {
        let plain = drawn(&format!("graph TD\nX[{name}]-->Y\nX --- Z"));
        let joined = format!("graph TD\n{name}-->Y\n{name}---Z");
        assert_eq!(drawn(&joined), plain, "{joined}");
    }
    for (source, error) in [
        (
            "graph TD\n-A --> B",
            "Line 2: expected a node name at column 1",
        ),
        (
            "graph TD\nA --> end",
            "Line 2: Mermaid reads the end in end as a word of its own; name the node another way",
        ),
        (
            "graph TD\nA --> 1class-x",
            "Line 2: Mermaid reads the class in 1class-x as a word of its own; name the node another way",
        ),
        (
            "graph TD\nend-user --> A",
            "Line 2: Mermaid reads the end in end-user as a word of its own; name the node another way",
        ),
        (
            "graph TD\nA --- A",
            "Line 2: a link from a node to itself is drawn only as -->",
        ),
        (
            "graph TD\nA <--> A",
            "Line 2: a link from a node to itself is drawn only as -->",
        ),
        (
            "graph TD\nA --> A\nA -->|x| A",
            "Line 3: links from a node to itself are drawn as 1, so each needs text",
        ),
        (
            "graph TD\nA -->|x| A\nA --> A",
            "Line 3: links from a node to itself are drawn as 1, so each needs text",
        ),
    ] {
        assert_eq!(flowchart(source).unwrap_err(), error, "{source}");
    }
    // A joiner that no letter or digit follows is not in the name.
    assert_eq!(drawn("graph TD\nA-.->B"), drawn("graph TD\nA --> B"));
    assert_eq!(
        flowchart("graph TD\nA. --> B").unwrap_err(),
        "Line 2: Mermaid reads a . straight after a name as part of it; a link starts after a space"
    );
    // A link that only places a node takes no port and no row, and may cross a frame.
    let place = drawn("graph TD\nA ~~~ B\nB ~~~ B");
    assert_eq!(
        place,
        ["+---+", "| A |", "+---+", "", "+---+", "| B |", "+---+"]
    );
    let apart = drawn("graph TD\nA~~~~B\nA --> C");
    // An `o` or `x` after `-.` starts a link's text, though after 2 dashes it ends the link.
    for text in ["on it", "x"] {
        assert_eq!(
            drawn(&format!("graph TD\nA -.{text}.-> B")),
            drawn(&format!("graph TD\nA -. {text} .-> B"))
        );
    }
    let heights =
        ["---", "----", "-----"].map(|link| drawn(&format!("graph TD\nA -- x {link} B")).len());
    assert_eq!(heights, [9, 11, 13]);
    let heights =
        ["A~~~B", "A~~~~B", "A~~~~~B"].map(|link| drawn(&format!("graph TD\n{link}")).len());
    assert_eq!(heights, [7, 9, 11]);
    assert_eq!(apart[..3], ["  +---+", "  | A |", "  +-+-+"]);
    let row = |text: &str| apart.iter().position(|row| row.contains(text));
    assert!(row("| B |") > row("| C |"));
    let framed = drawn("graph TD\nsubgraph s\nA\nend\nA ~~~ B").concat();
    assert_eq!(framed.matches('+').count(), 12, "{framed}");
    let links = "A --> A\n".repeat(4097);
    assert_eq!(
        flowchart(&format!("graph TD\n{links}")).unwrap_err(),
        "A flowchart has at most 4096 links"
    );
}

#[test]
fn flowchart_text_goes_on_over_lines_until_it_is_closed() {
    let drawn = |body: &str| {
        let source = format!("graph TD\n{body}");
        rows(flowchart(&source).unwrap_or_else(|error| panic!("{error}\n{source}")))
    };
    let rows_of = |count| format!("A[\"{0}\"] & B[\"{0}\"] & C[\"{0}\"]", "x\n".repeat(count));
    for (over_lines, with_breaks) in [
        ("A[\"one\n   two\"]", "A[\"one<br>two\"]"),
        ("A[\"\n one\n\n\ttwo\n\"]", "A[\"one<br><br>two\"]"),
        (
            "A[one\n\ttwo\n] --> B((x\ny))",
            "A[one<br>two] --> B((x<br>y))",
        ),
        ("A -->|a\nb| B", "A -->|a<br>b| B"),
        (
            "A -- \"a\nb\" --> B -- c\nd --> C",
            "A -- a<br>b --> B -- c<br>d --> C",
        ),
        (
            "subgraph s [\"one\ntwo\"]\nA\nend",
            "subgraph s [\"one<br>two\"]\nA\nend",
        ),
        (
            "subgraph \"one\ntwo\"\nA\nend",
            "subgraph \"one<br>two\"\nA\nend",
        ),
        (
            "A --> B; A -->|t| A --> C[\"x\ny\"] --> D[\"x\ny\"]; D --> E",
            "A --> B; A -->|t| A --> C[\"x<br>y\"] --> D[\"x<br>y\"]; D --> E",
        ),
        ("A[\"x < y\nz\"]", "A[\"x < y<br>z\"]"),
        ("A[\"x < br\nz\"]", "A[\"x < br<br>z\"]"),
        ("A -- \n\t\n \"x\" --> B", "A -- x --> B"),
        ("A -.goes\nto.-> B", "A -. goes<br>to .-> B"),
        ("A -- box--> B", "A -- box --> B"),
        ("subgraph \"\none\n\"\nA\nend", "subgraph one\nA\nend"),
        // A title with a space in it is no id, in a Markdown string too.
        (
            "subgraph \"` one`\"\nA\nend\nB --> one",
            "subgraph \" one\"\nA\nend\nB --> one",
        ),
        // The limit on rows is for each text, once its ends are trimmed.
        (
            &rows_of(100),
            &rows_of(100).replace("x\n\"", "x\"").replace('\n', "<br>"),
        ),
        (&format!("A[\"x{}\"]", "\n".repeat(300)), "A[x]"),
    ] {
        assert_eq!(drawn(over_lines), drawn(with_breaks), "{over_lines}");
    }
    // A code block closes at its own mark alone, not at an empty line or a mark with text after it.
    let fenced = "```mermaid\ngraph TD\n\nA[\"x\n```y\"]\n```\n";
    assert_eq!(rows(flowchart(fenced).unwrap()), drawn("A[\"x<br>```y\"]"));
    // A Markdown string with no Markdown in it is its text.
    assert_eq!(drawn("A[\"`one`\"]"), drawn("A[one]"));
    assert_eq!(
        drawn("A[\"`\u{c9}t\u{e9} x_1\n    (two)`\"]"),
        drawn("A[\"Ete x_1<br>(two)\"]")
    );
    assert_eq!(
        drawn("subgraph \"`one`\"\nA\nend"),
        drawn("subgraph one\nA\nend")
    );
    let quotes = "Line 2: the shape at column 2 is not closed, or its text needs double quotes around all of it";
    let long = format!("A[\"{}\"]", "x\n".repeat(258));
    let blank = format!("A[\"x{}y\"]", "\n".repeat(1 << 20));
    let end = |place: &str, mark: char| {
        format!(
            "{place} takes in the {mark} before it; leave that out, or put the text in double quotes"
        )
    };
    for (body, error) in [
        (
            "A[x\nB --> C",
            "Line 2: the shape at column 2 is not closed",
        ),
        (
            "A[\"x]\nB[\"y\"]",
            "Line 2: the shape at column 2 is not closed",
        ),
        ("A[x\nB[y]", quotes),
        ("A[\n\"x\"]", quotes),
        (
            "A[\"x\"] --> B[(x)\n]",
            "Line 2: the shape at column 13 is not closed",
        ),
        ("A[\n(x)\n]", quotes),
        (
            "A -->|\n\"x\"\n| B",
            "Line 2: the link text at column 6 is not closed, or its text needs double quotes around all of it",
        ),
        (
            "A -- x\n\"y\" --> B",
            "Line 2: the link text at column 3 is not closed, or its text needs double quotes around all of it",
        ),
        (
            "A[\"x\n%% y\nz\"]",
            "Line 3: a comment is inside the shape opened on line 2",
        ),
        (
            "A[\"x<br\n/>y\"]",
            "Line 2: a <br> in this text goes on over 2 lines",
        ),
        ("A[\"x\ty\nz\"]", "Line 2: text holds a tab"),
        (
            "A[\"x\n#x3B;\"]",
            "Line 2: write #x3B; in decimal; Mermaid draws no hexadecimal code as its character",
        ),
        // What follows the text is on the line and column that it is written at.
        (
            "A[\"x\ny\"] B",
            "Line 3: expected a link such as --> at column 5",
        ),
        (
            "A[\"x\ny\"]; B[\"\nz\"]; C[x",
            "Line 4: the shape at column 7 is not closed",
        ),
        (
            "A <---|x\ny| B",
            "Line 2: the link at column 3 has an arrowhead at its start only",
        ),
        (
            "A -- \"x\ny\" -- B",
            "Line 2: the link text at column 3 is not closed",
        ),
        (
            "A -- \n\n",
            "Line 2: the link text at column 3 is not closed",
        ),
        ("subgraph s [\"x\ny\"]", "Line 2: the subgraph has no end"),
        (&long, "Line 2: the text needs more than 256 rows"),
        (&blank, "Line 2: the text needs more than 256 rows"),
        (
            "subgraph \"x<br\t\n>y\"\nA\nend",
            "Line 2: a <br> in this text goes on over 2 lines",
        ),
        // A link's end takes in the mark before it, which may be of a link on a later line.
        (
            "A -. B\nC -.-> D",
            &end("Line 3: the link's end at column 4", '-'),
        ),
        (
            "A -. B\nC -..-> D",
            &end("Line 3: the link's end at column 5", '.'),
        ),
        (
            "A -- B\nC <--> D",
            &end("Line 3: the link's end at column 4", '<'),
        ),
        (
            "A <-- B[\"x\"]\nC --> D",
            "Line 2: the link at column 3 has an arrowhead at its start only",
        ),
        (
            "A <-- \"x\n%% y\nz\" --> B",
            "Line 3: a comment is inside the link text opened on line 2",
        ),
        (
            "A --- A[\"x\ny\"]",
            "Line 2: a link from a node to itself is drawn only as -->",
        ),
        (
            "A[\"x\nstyle a:#b;c\nz\"]",
            "Line 3: Mermaid's style or classDef rewrite drops the ; in this text; end the line with ;",
        ),
    ] {
        assert_eq!(
            flowchart(&format!("graph TD\n{body}")).unwrap_err(),
            error,
            "{body}"
        );
    }
}

#[test]
fn links_go_on_over_line_breaks_as_mermaid_reads_them() {
    let draw = |body: &str| rows(flowchart(&format!("graph TD\n{body}")).unwrap());
    for (written, plain) in [
        ("A\n--> B", "A --> B"),
        (
            "A[one]\n\n%% note\n  ==> B[two]\n  -.-> C",
            "A[one] ==> B[two] -.-> C",
        ),
        ("A & B\n--> C", "A & B --> C"),
        ("A:::r \n-->|x| B", "A -->|x| B"),
        ("A\n-- x --> B", "A -- x --> B"),
        ("A\n-. x .-> B\n== y ==> C", "A -. x .-> B == y ==> C"),
        ("A\n~~~ B", "A ~~~ B"),
        ("A\n<--> B", "A <--> B"),
        ("A\no--o B", "A o--o B"),
        ("A\nx== t ==x B", "A x== t ==x B"),
        ("Z --> B;A\n--> B", "Z --> B\nA --> B"),
        ("subgraph s\nA\n--> B\nend", "subgraph s\nA --> B\nend"),
        // A letter with a space after it is a node.
        ("A\no --> B", "A\no[o] --> B"),
        ("A -->\nB", "A --> B"),
        (
            "A --> \n\n%% note\n\tB & C -->\nD",
            "A --> B & C\nB & C --> D",
        ),
        ("A ~~~\nB", "A ~~~ B"),
        ("A -->\n|x| B", "A -->|x| B"),
        ("A -- x\n-->\nB", "A -- x --> B"),
        // Blank text is none.
        ("A -->|\" \"| B", "A --> B"),
        ("A -- \" \" --> B", "A --> B"),
        ("A -->|<br>| B", "A --> B"),
    ] {
        assert_eq!(draw(written), draw(plain), "{written}");
    }
    for (body, error) in [
        ("A;\n--> B", "Line 3: expected a node name at column 1"),
        (
            "A\nstyle A fill:red\n--> B",
            "Line 4: expected a node name at column 1",
        ),
        (
            "subgraph s\nA\nend\n--> B",
            "Line 5: expected a node name at column 1",
        ),
        ("A\n&B", "Line 3: expected a node name at column 1"),
        (
            "A --> x\nx--> B",
            "Line 3: the link at column 1 has different marks at its ends",
        ),
        ("A -->|x|\nB", "Line 2: expected a node name at column 9"),
        (
            "A -->\n\n%% note\n",
            "Line 2: expected a node name at column 6",
        ),
        (
            "A -->\n  B C",
            "Line 3: expected a link such as --> at column 5",
        ),
        (
            "A -->\nend",
            "Line 3: Mermaid reads the end in end as a word of its own; name the node another way",
        ),
    ] {
        assert_eq!(
            flowchart(&format!("graph TD\n{body}")).unwrap_err(),
            error,
            "{body}"
        );
    }
}

#[test]
fn node_names_may_hold_the_marks_mermaid_reads_in_them() {
    let draw = |body: &str| rows(flowchart(&format!("graph TD\n{body}")).unwrap());
    for name in [
        "C#", "C++", "A'", "'A'", "+A", "#A", "?A", "A!", "A#b", "x&y", "a_&_b", "A-+B", "A.'b",
        "+end", "a&end",
    ] {
        assert_eq!(
            draw(&format!("{name} --> B;C --> {name}[{name}]")),
            draw(&format!("n[\"{name}\"] --> B\nC --> n")),
            "{name}"
        );
    }
    assert_eq!(draw("A#;B"), draw("n[A#]\nB"));
    for (body, error) in [
        ("A#b;", "Line 2: expected a link such as --> at column 2"),
        (
            "A#1b_c; --> B",
            "Line 2: expected a link such as --> at column 2",
        ),
        (
            "A --> B& C",
            "Line 2: an & is read only with a space on each side",
        ),
        (
            "A &B",
            "Line 2: an & is read only with a space on each side",
        ),
        (
            "end' --> A",
            "Line 2: Mermaid reads the end in end' as a word of its own; name the node another way",
        ),
    ] {
        assert_eq!(
            flowchart(&format!("graph TD\n{body}")).unwrap_err(),
            error,
            "{body}"
        );
    }
    let same = draw("subgraph s[\"Up\\\\down<br>x\"]\nA\nend");
    assert_eq!(draw("subgraph Up\\\\down\\nx\nA\nend"), same);
    assert_eq!(
        chart("flowchart-elk LR\nA --> B"),
        chart("flowchart LR\nA --> B")
    );
    assert_eq!(chart("flowchart-elk\nA --> B"), chart("flowchart\nA --> B"));
}
