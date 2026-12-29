// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use crate::mermaid_support;

use apollinaire_ascii::{
    MAX_INPUT_BYTES,
    diagram::{journey, mermaid, mermaid_with_max_width},
};

#[test]
fn journey_fixtures_match_their_golden_drawings() {
    mermaid_support::golden("journey", 3, None);
}

fn rows(source: &str) -> Vec<String> {
    mermaid_support::rows(journey(source).unwrap())
}

#[test]
fn journey_draws_a_face_for_each_score_as_mermaid_does() {
    assert_eq!(
        rows("journey\n  One: 1\n  Two: 2\n  Three: 3\n  Four: 4\n  Five: 5"),
        [
            "One   [#    ] 1 :(",
            "Two   [##   ] 2 :(",
            "Three [###  ] 3 :|",
            "Four  [#### ] 4 :)",
            "Five  [#####] 5 :)",
        ]
    );
}

#[test]
fn journey_keeps_actors_in_order_and_drops_empty_ones() {
    assert_eq!(
        rows("journey\n  Pack: 3: Me, , Cat,\n  Go: 3:"),
        ["Pack [###  ] 3 :|  Me, Cat", "Go   [###  ] 3 :|"]
    );
}

#[test]
fn journey_skips_only_whole_accessibility_directives_as_mermaid_does() {
    // A task whose name starts like a directive is still a task.
    assert_eq!(
        rows("journey\n  First: 5\n  accTitleExtra: 3\n  accDescription: 4"),
        [
            "First          [#####] 5 :)",
            "accTitleExtra  [###  ] 3 :|",
            "accDescription [#### ] 4 :)",
        ]
    );
    // Directives in any case; a block's text runs to its `}`, past `#` and `;`.
    assert_eq!(
        rows(
            "journey\n  ACCTITLE: a; b # c\n  First: 5\n  AccDescr {\n    text #tag; more }\n  accDescr { one line } Second: 4\n  accDescr:x\n  Third: 1"
        ),
        [
            "First  [#####] 5 :)",
            "Second [#### ] 4 :)",
            "Third  [#    ] 1 :(",
        ]
    );
}

#[test]
fn journey_reads_from_a_markdown_code_block_and_through_mermaid() {
    let fenced = "```mermaid\njourney\n  Wake: 2: Me\n```\n";
    assert_eq!(journey(fenced).unwrap().text(), "Wake [##   ] 2 :(  Me");
    assert_eq!(
        mermaid(fenced).unwrap().text(),
        journey(fenced).unwrap().text()
    );
}

#[test]
fn journey_fits_a_narrow_width_or_says_how_wide_it_must_be() {
    let source =
        "journey\n  section A long section name\n  A long task name: 4: Someone with a long name";
    for width in 17..=60 {
        let frame = mermaid_with_max_width(source, width).unwrap();
        assert!(frame.width() <= width, "{width}:\n{}", frame.text());
    }
    assert_eq!(
        mermaid_with_max_width(source, 16).unwrap_err(),
        "A user journey needs a --max-width of at least 17 columns"
    );
    assert_eq!(
        mermaid_with_max_width("journey\n  A: 5", 13).unwrap_err(),
        "A user journey needs a --max-width of at least 14 columns"
    );
    assert_eq!(
        mermaid_with_max_width("journey\n  A: 5", 14)
            .unwrap()
            .text(),
        "A [#####] 5 :)"
    );
    // A name too long for 256 rows is refused before it is wrapped a byte a row.
    // A long run of spaces makes no rows, so it is drawn, not refused.
    let spaced = format!("journey\n  a{}b: 5", " ".repeat(3_000));
    assert_eq!(
        mermaid_with_max_width(&spaced, 14)
            .unwrap()
            .text()
            .lines()
            .map(str::trim_end)
            .collect::<Vec<_>>(),
        ["a [#####] 5 :)", "b"]
    );
    let long = format!("journey\n  {}: 5", "x".repeat(100_000));
    assert_eq!(
        mermaid_with_max_width(&long, 14).unwrap_err(),
        "The user journey needs more than 256 rows; a drawing has at most 256"
    );
}

#[test]
fn journey_draws_one_heading_for_a_section_name_repeated_as_mermaid_does() {
    let expected = ["A", "  T1 [#####] 5 :)", "  T2 [###  ] 3 :|"];
    assert_eq!(
        rows("journey\n  section A\n  T1: 5\n  section A\n  T2: 3"),
        expected
    );
    assert_eq!(
        rows("journey\n  section A\n  T1: 5\n  section B\n  section A\n  T2: 3"),
        expected
    );
}

#[test]
fn journey_draws_scores_outside_1_to_5_and_in_parts() {
    assert_eq!(
        rows("journey\nMake tea: 0: Me\nPour: 6\nSip: 3.5: Me\nSit: -1: Me"),
        [
            "Make tea [     ] 0   :(  Me",
            "Pour     [#####] 6   :)",
            "Sip      [#### ] 3.5 :)  Me",
            "Sit      [     ] -1  :(  Me",
        ]
    );
}

#[test]
fn journey_refuses_what_it_cannot_draw_with_the_line() {
    for (source, error) in [
        ("", "A user journey starts with journey"),
        ("flowchart", "Line 1: a user journey starts with journey"),
        (
            "journey title Day",
            "A user journey needs at least one task",
        ),
        (
            "journey\n  A: 5\n  accDescr {\n  B: 3",
            "Line 3: accDescr { is not closed with }",
        ),
        (
            "journey\n  Tab #9;: 5",
            "Line 2: #9; is not an entity for a printable ASCII character",
        ),
        (
            "journey\n  Nul #0;: 5",
            "Line 2: #0; is not an entity for a printable ASCII character",
        ),
        ("journey", "A user journey needs at least one task"),
        (
            "journey\n  title Only a title\n  section Empty",
            "A user journey needs at least one task",
        ),
        (
            "journey\n  Make tea",
            "Line 2: 'Make tea' is not a user journey statement; a task is written Name: score: actors",
        ),
        (
            "journey\n  Make tea: 5: Me: Cat",
            "Line 2: 'Make tea: 5: Me: Cat' is not a user journey statement; a task is written Name: score: actors",
        ),
        (
            "journey\n  : 5: Me",
            "Line 2: a task needs a name before ':'",
        ),
        (
            "journey\n  Make tea: : Me",
            "Line 2: a task's score is a number, such as 1 to 5, not ''",
        ),
        (
            "journey\n  section Go: 5: Me",
            "Line 2: a section name has no ':'",
        ),
        (
            "journey\n  Caf\u{4e2d}: 5: Me",
            "Line 2: \u{4e2d} (U+4E2D) cannot be written in ASCII",
        ),
        (
            "journey\n  Tea #8734;: 5: Me",
            "Line 2: #8734; is not an entity for a printable ASCII character",
        ),
    ] {
        assert_eq!(journey(source).unwrap_err(), error, "{source:?}");
    }
    let many = format!("journey\n{}", "  Step: 3\n".repeat(257));
    assert_eq!(
        journey(&many).unwrap_err(),
        "Line 258: a user journey has at most 256 tasks"
    );
    let huge = format!("journey\n  A: 5: {}", "x".repeat(MAX_INPUT_BYTES));
    assert_eq!(
        journey(&huge).unwrap_err(),
        "The user journey exceeds the 16 MiB input limit"
    );
}

#[test]
fn journey_keeps_the_row_of_a_name_of_only_spaces_wider_than_its_column() {
    let source = format!("journey\n  {}: 5", "#32;".repeat(20));
    let text = mermaid_with_max_width(&source, 14).unwrap().text();
    assert!(text.contains("[#####] 5 :)"), "{text:?}");
}

#[test]
fn journey_refuses_too_many_sections_or_rows_with_the_count() {
    let sections: String = (0..257).map(|n| format!("  section S{n}\n")).collect();
    assert_eq!(
        journey(&format!("journey\n{sections}")).unwrap_err(),
        "Line 258: a user journey has at most 256 sections"
    );
    let tall: String = (0..129)
        .map(|n| format!("  section S{n}\n  T: 3\n"))
        .collect();
    assert_eq!(
        journey(&format!("journey\n{tall}")).unwrap_err(),
        "The user journey needs 258 rows; a drawing has at most 256"
    );
}

#[test]
fn journey_is_the_same_until_the_width_is_too_narrow_for_it() {
    let chart = "journey\nMake tea: 5: Me, Cat\nDrink: 3: Me";
    let full = mermaid(chart).unwrap();
    let width = full
        .text()
        .lines()
        .map(|line| line.trim_end().len())
        .max()
        .unwrap();
    let within = |width| mermaid_with_max_width(chart, width).unwrap();
    assert_eq!(within(width).text(), full.text());
    assert!(within(width - 1).width() < width);
}
