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
}

/// Each form was drawn with Mermaid 13.0.0.
#[test]
fn packet_settings_are_read_as_mermaid_reads_them() {
    let sixteen = drawn(&with_settings("    bitsPerRow: 16"), None);
    let hidden = drawn(&with_settings("    showBits: false"), None);
    let plain = drawn(WORD, None);
    for (settings, expected) in [
        ("bitsPerRow: \"16\"", &sixteen),
        ("bitsPerRow: 16.0", &sixteen),
        ("bitsPerRow: 0", &plain),
        ("bitsPerRow: -8", &plain),
        ("bitsPerRow: 8.5", &plain),
        ("bitsPerRow: wide", &plain),
        ("bitsPerRow: ~", &plain),
        ("showBits: False", &hidden),
        ("showBits: 0", &hidden),
        ("showBits: null", &plain),
        ("showBits: true", &plain),
        ("bitOrder: up", &plain),
        ("rowHeight: 9", &plain),
    ] {
        let source = with_settings(&format!("    {settings}"));
        assert_eq!(&drawn(&source, None), expected, "{settings}");
    }
    for (directives, expected) in [
        ("{init: {'packet': {'bitsPerRow': 16}}}", &sixteen),
        (
            "{initialize {\"packet\": {\"bitsPerRow\": \" 16 \"}}}",
            &sixteen,
        ),
        ("{init: {'config': {'bitsPerRow': 16}}}", &sixteen),
        (
            "{init: {'config': {'x': 1}, 'packet': {'bitsPerRow': 16}}}",
            &sixteen,
        ),
        (
            "{init: {'themeVariables': {'packet': {'bitsPerRow': 8}}, 'packet': {'bitsPerRow': 16}}}",
            &sixteen,
        ),
        ("{init: {'packet': {'showBits': 0}}}", &hidden),
        ("{init: {'packet': {'showBits': ''}}}", &hidden),
        ("{init: {'packet': {'showBits': 'false'}}}", &plain),
        ("{init: {'packet': {'bitsPerRow': true}}}", &plain),
        ("{wrap: {'packet': {'bitsPerRow': 16}}}", &plain),
        ("{init: {packet: {bitsPerRow: 16}}}", &plain),
        ("{init: {'packet': {'bitsPerRow': 16,}}}", &plain),
        ("{init: {'packet': {'bitsPerRow': 0}}}", &plain),
        ("{init: {'packet': {'bitsPerRow': null}}}", &sixteen),
    ] {
        // Front matter comes first, so a directive has the last word.
        let first = if directives.contains(": null") || directives.contains(": 0}") {
            "    bitsPerRow: 16\n    showBits: true"
        } else {
            "    showBits: true"
        };
        let first = if expected == &hidden {
            "    rowHeight: 9"
        } else {
            first
        };
        let source =
            with_settings(first).replace("\npacket\n", &format!("\n%%{directives}%%\npacket\n"));
        assert_eq!(&drawn(&source, None), expected, "{directives}");
    }
    // Forms that are not read are refused, as a chart without its settings would be wrong. Other
    // types of chart pass over them.
    for (config, line) in [
        ("  packet: {bitsPerRow: 16}", 3),
        ("  packet:\n    bitsPerRow:\n      16", 4),
        ("  packet:\n    showBits: # none", 4),
        (
            "  packet:\n    rowHeight: 9\n    bitOrder: |\n      descending",
            5,
        ),
    ] {
        let source = |chart: &str| format!("---\nconfig:\n{config}\n---\n{chart}");
        assert_eq!(
            mermaid(&source(WORD)).unwrap_err(),
            format!("Line {line}: front matter is read only as block key: value lines")
        );
        assert!(mermaid(&source("pie\n\"a\": 1")).is_ok(), "{config}");
    }
    for config in [
        "  packet: {}",
        "  packet:\n    paddingX:",
        "  packet:\n    y: {a: 1}",
    ] {
        let source = format!("---\nconfig:\n{config}\n---\n{WORD}");
        assert_eq!(drawn(&source, None), plain, "{config}");
    }
    // A label too long for a drawing is refused before it is wrapped.
    assert_eq!(
        mermaid(&format!("packet\n0-1: \"{}\"", "a".repeat(800))).unwrap_err(),
        "The packet diagram needs more than 256 rows; a drawing has at most 256"
    );
}

#[test]
fn git_graph_directives_are_read_as_mermaid_reads_them() {
    for (directive, name) in [
        ("init: {'gitGraph': {'mainBranchName': 'trunk'}}", "trunk"),
        ("init: {'config': {'mainBranchName': 'trunk'}}", "trunk"),
        ("init: {'gitGraph': {'mainBranchName': 'a\\tb'}}", "a b"),
        (
            "init: {'gitGraph': {'mainBranchName': 'caf\u{e9}'}}",
            "cafe",
        ),
        (
            "init: {'gitGraph': {'mainBranchName': 'caf\\u00e9'}}",
            "cafe",
        ),
        ("init: {'gitGraph': {'mainBranchName': 5}}", "main"),
        ("init: {gitGraph: {mainBranchName: 'trunk'}}", "main"),
        ("wrap: {'gitGraph': {'mainBranchName': 'trunk'}}", "main"),
        (
            "init: {'gitGraph': {'a': 1}, 'x': {'gitGraph': {'mainBranchName': 'trunk'}}}",
            "main",
        ),
    ] {
        let lines = drawn(&format!("%%{{{directive}}}%%\ngitGraph\ncommit"), None);
        assert_eq!(lines[0], name, "{directive}");
    }
    // An escape may not bring in a character that cannot be drawn.
    for name in ["", " ", "a\\nb", "\\u001e\\u0001"] {
        let source = format!(
            "%%{{init: {{'gitGraph': {{'mainBranchName': '{name}'}}}}}}%%\ngitGraph\ncommit"
        );
        assert_eq!(
            mermaid(&source).unwrap_err(),
            "Line 1: mainBranchName is read from a directive before gitGraph, as a quoted name"
        );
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
        .map(|row| f64::from(row) / 11.0)
        .map(|y| format!("P: [0.9, {y}]\nP: [0.1, {y}]\n"))
        .collect();
    let full = drawn(
        &format!("quadrantChart\nquadrant-1 Grow\nquadrant-2 \"\"\nquadrant-3 Stop\n{points}"),
        None,
    );
    let listed = |lines: &[String]| -> Vec<String> {
        let names = lines.iter().filter(|line| line.starts_with("Quadrant"));
        names.cloned().collect()
    };
    assert_eq!(listed(&full), ["Quadrant 1: Grow", "Quadrant 3: Stop"]);
    // So is one with a word too long for its quadrant, rather than broken.
    let narrow = "quadrantChart\nquadrant-1 Four by 4\nquadrant-2 Fives\nquadrant-3 Stop";
    let lines = drawn(narrow, Some(11));
    assert_eq!(lines[1..3], ["|    |Four|", "|    |by 4|"]);
    assert_eq!(listed(&lines), ["Quadrant 2:"]);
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
