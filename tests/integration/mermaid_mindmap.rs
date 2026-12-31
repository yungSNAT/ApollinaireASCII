// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use crate::mermaid_support;

use apollinaire_ascii::{
    MAX_INPUT_BYTES,
    diagram::{mermaid, mermaid_with_max_width, mindmap},
};
use mermaid_support::rows;

#[test]
fn mindmap_fixtures_match_their_golden_drawings() {
    mermaid_support::golden("mindmap", 3, None);
}

#[test]
fn mindmap_counts_a_tab_as_one_column_of_indentation_as_mermaid_does() {
    assert_eq!(
        rows(mindmap("mindmap\n\tRoot\n\t\tChild\n\t Sibling").unwrap()),
        ["Root", "|-- Child", "`-- Sibling"]
    );
}

#[test]
fn mindmap_reads_icons_in_any_case_but_its_header_in_lower_case_as_mermaid_does() {
    assert_eq!(
        rows(mindmap("mindmap\n  Root\n    A\n    ::ICON(fa fa-book)\n    ::Icon(mdi x)").unwrap()),
        ["Root", "`-- A"]
    );
    // Mermaid's detector matches `mindmap` in lower case only, so `MINDMAP` is no diagram.
    assert_eq!(
        mermaid("MINDMAP\n  Root").unwrap_err(),
        "Line 1: a Mermaid diagram starts with flowchart, graph, sequenceDiagram, stateDiagram-v2, classDiagram, erDiagram, gantt, pie, gitGraph, timeline, journey, mindmap, block, architecture-beta, quadrantChart, xychart-beta, kanban, treemap-beta, packet-beta, treeView-beta, sankey-beta, info, radar-beta, requirementDiagram, ishikawa-beta, venn-beta, cynefin-beta, wardley-beta, C4Context, usecase-beta, eventmodeling, swimlane-beta, agentflow, railroad-beta or zenuml"
    );
}

#[test]
fn mindmap_reads_from_a_markdown_code_block_and_through_mermaid() {
    let fenced = "~~~mermaid\nmindmap\n  Root\n    Leaf\n~~~\n";
    assert_eq!(mindmap(fenced).unwrap().text(), "Root    \n`-- Leaf");
    assert_eq!(
        mermaid(fenced).unwrap().text(),
        mindmap(fenced).unwrap().text()
    );
}

#[test]
fn mindmap_fits_a_narrow_width_or_says_how_wide_it_must_be() {
    let source = "mindmap\n  R\n    C";
    assert_eq!(
        mermaid_with_max_width(source, 4).unwrap_err(),
        "The mindmap needs a --max-width of at least 5 columns"
    );
    assert_eq!(
        rows(mermaid_with_max_width(source, 5).unwrap()),
        ["R", "`-- C"]
    );
    let deep: String = (0..129)
        .map(|depth| format!("{}N\n", " ".repeat(depth)))
        .collect();
    assert_eq!(
        mindmap(&format!("mindmap\n{deep}")).unwrap_err(),
        "The mindmap is nested too deeply to fit 512 columns"
    );
    let words = vec!["word"; 300].join(" ");
    assert_eq!(
        mermaid_with_max_width(&format!("mindmap\n  {words}"), 5).unwrap_err(),
        "The mindmap needs 300 rows; a drawing has at most 256"
    );
    // A text too long for 256 rows is refused before it is wrapped a byte a row.
    let long = format!("mindmap\n  {}", "x".repeat(100_000));
    assert_eq!(
        mermaid_with_max_width(&long, 1).unwrap_err(),
        "The mindmap needs more than 256 rows; a drawing has at most 256"
    );
    // A long run of spaces makes no rows, so it is drawn, not refused.
    let spaced = format!("mindmap\n  A[a{}b]", " ".repeat(3_000));
    assert_eq!(
        rows(mermaid_with_max_width(&spaced, 1).unwrap()),
        ["a", "b"]
    );
}

#[test]
fn mindmap_breaks_text_at_every_br_form_mermaid_matches() {
    // Mermaid 13.0.0's pattern is /<br\s*\/?>/gi; a line here can hold only spaces and tabs.
    for tag in [
        "<br>",
        "<BR>",
        "<bR>",
        "<br/>",
        "<br />",
        "<br\t>",
        "<br\t/>",
        "<br \t/>",
        "<br\t \t>",
        "<Br   />",
    ] {
        let source = format!("mindmap\n  A[one{tag}two]");
        assert_eq!(rows(mindmap(&source).unwrap()), ["one", "two"], "{tag:?}");
    }
    // A space or tab after a `/`, a second `/` or another letter is no tag; tabs draw as
    // spaces.
    for tag in [
        "<br/ >", "<br/\t>", "<br//>", "<brx>", "<br", "<//br>", "</ br>", "</brx>",
    ] {
        let source = format!("mindmap\n  A[one{tag}two]");
        let drawn = format!("one{}two", tag.replace('\t', " "));
        assert_eq!(rows(mindmap(&source).unwrap()), [drawn], "{tag:?}");
    }
    // These are tags, though no line break.
    for tag in ["</br>", "</BR>", "</br >", "</BR/>", "</br\t>", "<br x>"] {
        let source = format!("mindmap\n  A[one{tag}two]");
        assert_eq!(rows(mindmap(&source).unwrap()), ["onetwo"], "{tag:?}");
    }
}

#[test]
fn mindmap_breaks_text_at_br_in_one_pass_and_refuses_too_many_breaks() {
    assert_eq!(
        rows(mindmap("mindmap\n  A[one<Br   />two<bR/ >three]").unwrap()),
        ["one", "two<bR/ >three"]
    );
    let breaks = format!("mindmap\n  A[{}]", "x<br>".repeat(300));
    assert_eq!(
        mindmap(&breaks).unwrap_err(),
        "Line 2: the text needs more than 256 rows"
    );
    // 4 MiB of `<br` that breaks nothing is one long line, refused as too long, not rescanned.
    let near_misses = format!("mindmap\n  {}", "<brx".repeat(1 << 20));
    assert_eq!(
        mindmap(&near_misses).unwrap_err(),
        "The mindmap needs more than 256 rows; a drawing has at most 256"
    );
}

#[test]
fn mindmap_reads_its_root_on_the_first_line_and_markdown_text() {
    for (source, drawn) in [
        ("mindmap root\n  a", &["root", "`-- a"][..]),
        ("mindmap\n  A[\"`**bold** x`\"]", &["bold x"]),
    ] {
        assert_eq!(mermaid_support::rows(mindmap(source).unwrap()), drawn);
    }
}

#[test]
fn mindmap_refuses_what_it_cannot_draw_with_the_line() {
    for (source, error) in [
        ("", "A mindmap starts with mindmap"),
        ("mindmap", "A mindmap needs a root node"),
        ("flowchart", "Line 1: a mindmap starts with mindmap"),
        (
            "mindmap\n  A\n  B",
            "Line 3: a mindmap has one root; indent this node under it",
        ),
        (
            "mindmap\n    A\n  B",
            "Line 3: a mindmap has one root; indent this node under it",
        ),
        (
            "mindmap\n  ::icon(fa fa-book)",
            "Line 2: an icon or class follows the node it belongs to",
        ),
        (
            "mindmap\n  :::urgent",
            "Line 2: an icon or class follows the node it belongs to",
        ),
        (
            "mindmap\n  A\n  ::icon(fa fa-book",
            "Line 3: the icon is not closed with ')'",
        ),
        (
            "mindmap\n  A[text",
            "Line 2: the node's shape is not closed",
        ),
        (
            "mindmap\n  A[\"text]",
            "Line 2: the node's shape is not closed",
        ),
        ("mindmap\n  A[<br>]", "Line 2: a node needs text"),
        ("mindmap\n  <br/> <BR>", "Line 2: a node needs text"),
        (
            "mindmap\n  A{text}",
            "Line 2: a node's shape opens with [, (, ((, )), ) or {{",
        ),
        (
            "mindmap\n  A[text] more",
            "Line 2: ' more' follows the node's shape",
        ),
        ("mindmap\n  A[]", "Line 2: a node needs text"),
        (
            "mindmap\n  Caf\u{4e2d}",
            "Line 2: \u{4e2d} (U+4E2D) cannot be written in ASCII",
        ),
        (
            "mindmap\n  A[#8734;]",
            "Line 2: #8734; is not an entity for a printable ASCII character",
        ),
    ] {
        assert_eq!(mindmap(source).unwrap_err(), error, "{source:?}");
    }
    let many = format!("mindmap\n  R\n{}", "    C\n".repeat(256));
    assert_eq!(
        mindmap(&many).unwrap_err(),
        "Line 258: a mindmap has at most 256 nodes"
    );
    let huge = format!("mindmap\n  {}", "x".repeat(MAX_INPUT_BYTES));
    assert_eq!(
        mindmap(&huge).unwrap_err(),
        "The mindmap exceeds the 16 MiB input limit"
    );
}

#[test]
fn mindmap_draws_an_exploding_node_with_no_id_by_its_text() {
    assert_eq!(
        mindmap("mindmap\n  root\n    -)boom(-").unwrap().text(),
        "root    \n`-- boom"
    );
}

#[test]
fn mindmap_skips_comment_lines_inside_multiline_node_text() {
    for source in [
        "mindmap\n  root[\"line1\n  %% comment\n  line2\"]",
        "mindmap\n  root[\"line1\n  %% \" comment\n  line2\"]",
        "mindmap\n  root[line1\n  %% comment\n  line2]",
        "mindmap\n  root[line1\n  %% ] comment\n  line2]",
        "mindmap\n  root[\"`**line1**\n  %% **comment**\n  *line2*`\"]",
    ] {
        assert_eq!(
            rows(mindmap(source).unwrap()),
            ["line1", "line2"],
            "{source}"
        );
    }
    // Inline %% is literal text, not a comment, matching Mermaid 13.0.0.
    assert_eq!(
        rows(mindmap("mindmap\n  root[line1 %% inline\n  line2]").unwrap()),
        ["line1 %% inline", "line2"]
    );
    // A closing bracket on a comment line does not close the shape.
    assert_eq!(
        mindmap("mindmap\n  root[line1\n  %% comment ]").unwrap_err(),
        "Line 2: the node's shape is not closed"
    );
}
