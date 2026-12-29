// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Names and numbers stand by the part of a chart they are for, as in Mermaid.

use apollinaire_ascii::diagram::{mermaid, mermaid_with_max_width};

/// The lines of a drawing, without the spaces that end them.
fn drawn(source: &str, max_width: Option<usize>) -> Vec<String> {
    let frame = match max_width {
        Some(width) => mermaid_with_max_width(source, width),
        None => mermaid(source),
    };
    let text = frame.unwrap_or_else(|e| panic!("{source}: {e}")).text();
    text.lines()
        .map(|line| line.trim_end().to_owned())
        .collect()
}

const WORD: &str = "packet\n0-7: \"Data\"\n8-14: \"Kind\"\n15: \"On\"\n16-20: \"Next\"";

fn with_settings(settings: &str) -> String {
    format!("---\nconfig:\n  packet:\n{settings}\n---\n{WORD}")
}

#[test]
fn packet_rows_number_the_outer_bits_of_each_field() {
    assert_eq!(
        drawn(WORD, None),
        [
            "+0-------------7+8----------14+-+16-----20+---------------------+",
            "|     Data      |    Kind     |O|  Next   |                     |",
            "|               |             |n|         |                     |",
            "+---------------+-------------+-+---------+---------------------+",
            "Fields:",
            "- bit 15: On",
        ]
    );
    // A field over 2 rows is numbered in each, and is listed if it has no room there.
    assert_eq!(
        drawn("packet\n0-30: \"A b\"\n31-32: \"C\"\n33-63: \"\"", None),
        [
            "+0----------------------------------------------------------30+-+",
            "|                             A b                             |C|",
            "+-+33---------------------------------------------------------63+",
            "|C|                                                             |",
            "+-+-------------------------------------------------------------+",
            "Fields:",
            "- bits 31-32: C",
        ]
    );
}

#[test]
fn packet_settings_set_the_row_the_order_and_the_numbers() {
    assert_eq!(
        drawn(
            &with_settings("    bitsPerRow: 16\n    bitOrder: descending"),
            None
        ),
        [
            "+15-+14------------------------8+7-----------------------------0+",
            "|On |           Kind            |             Data              |",
            "+---+---------------------------+-----------+20---------------16+",
            "|                                           |       Next        |",
            "+-------------------------------------------+-------------------+",
        ]
    );
    let row = "    bitsPerRow: 8\n    showBits: false";
    assert_eq!(
        drawn(&with_settings(row), None),
        [
            "+---------------------------------------------------------------+",
            "|                             Data                              |",
            "+-------------------------------------------------------+-------+",
            "|                         Kind                          |  On   |",
            "+---------------------------------------+---------------+-------+",
            "|                 Next                  |                       |",
            "+---------------------------------------+-----------------------+",
        ]
    );
    // A directive has the last word, and only its own section is read.
    let directive = "%%{init: {'themeVariables': {'packet': {'a': 1}}, 'packet': {'bitsPerRow': 16}, 'x': {'showBits': false}}}%%";
    let both = with_settings("    bitsPerRow: 8")
        .replace("---\npacket", &format!("---\n{directive}\npacket"));
    assert_eq!(
        drawn(&both, None),
        drawn(&with_settings("    bitsPerRow: 16"), None)
    );
    // Mermaid reads past a row length that is not a whole number above 0.
    for bits in ["0", "-8", "8.5", "wide"] {
        let source = with_settings(&format!(
            "    bitsPerRow: {bits}\n    bitOrder: up\n    rowHeight: 9"
        ));
        assert_eq!(drawn(&source, None), drawn(WORD, None), "{bits}");
    }
}

#[test]
fn packet_rows_grow_to_the_widest_drawing() {
    let source = "packet\n0-7: \"A\"\n8-1100: \"B\"";
    for (bits, width) in [
        (79, 80),
        (80, 81),
        (100, 101),
        (511, 512),
        (512, 512),
        (usize::MAX, 512),
    ] {
        let settings = format!("---\nconfig:\n  packet:\n    bitsPerRow: {bits}\n---\n{source}");
        let lines = drawn(&settings, None);
        assert_eq!(lines[1].len(), width, "{bits}");
        assert!(
            drawn(&settings, Some(30))
                .iter()
                .all(|line| line.len() <= 30)
        );
    }
}

#[test]
fn quadrant_names_stand_in_their_quadrants_clear_of_points() {
    let source = "quadrantChart\nquadrant-1 We should expand\nquadrant-3 Stop\nquadrant-4 Improve\n\
        A: [0.8, 0.95]\nB: [0.7, 0.4]\nC: [0.2, 0]";
    assert_eq!(
        drawn(source, None),
        [
            "+---------------------------------------+",
            "|                   | We should expand  |",
            "|                   |          A        |",
            "|                   |                   |",
            "|                   |                   |",
            "|                   |                   |",
            "|                   |                   |",
            "|-------------------+-------------------|",
            "|       Stop        |       B           |",
            "|                   |      Improve      |",
            "|                   |                   |",
            "|                   |                   |",
            "|                   |                   |",
            "|        C          |                   |",
            "+---------------------------------------+",
            "A: A (0.8, 0.95)",
            "B: B (0.7, 0.4)",
            "C: C (0.2, 0)",
        ]
    );
    // A name with no lines clear of points is listed.
    let points: String = (0..12)
        .map(|row| format!("P: [0.9, {}]\n", f64::from(row) / 11.0))
        .collect();
    let full = drawn(
        &format!("quadrantChart\nquadrant-1 Grow\nquadrant-3 Stop\n{points}"),
        None,
    );
    assert!(full.contains(&"Quadrant 1: Grow".to_owned()), "{full:?}");
    assert!(
        !full
            .iter()
            .any(|line| line.starts_with("Quadrant 3") || line.contains("Quadrant 2"))
    );
}

#[test]
fn wardley_stages_stand_under_their_columns_where_they_fit() {
    for (stages, names) in [
        (
            "One -> Two -> Fourteen chars",
            "  One             Two             Fourteen chars",
        ),
        (
            "One -> Two -> Fifteen letters",
            "  One | Two | Fifteen letters",
        ),
        (
            "One@0.25 -> Two@0.5 -> Three@1",
            "  One         Two         Three",
        ),
        (
            "One -> Two -> Three -> Ten in all",
            "  One         Two         Three       Ten in all",
        ),
        (
            "Ten in all -> Two -> Three -> Four",
            "  Ten in all  Two         Three       Four",
        ),
    ] {
        let lines = drawn(
            &format!("wardley\nevolution {stages}\ncomponent A [0.5, 0.5]"),
            None,
        );
        let below = lines
            .iter()
            .position(|line| line == "Evolution ->")
            .unwrap();
        assert_eq!(lines[below - 1], names);
    }
}
