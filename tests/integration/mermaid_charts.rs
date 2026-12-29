// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Charts of the smaller Mermaid types, each written with every form its type reads.

use crate::mermaid_support;
use apollinaire_ascii::diagram::mermaid;

#[test]
fn the_charts_match_their_drawings() {
    mermaid_support::golden("charts", 46, None);
}

fn rows(source: &str) -> Vec<String> {
    mermaid_support::rows(mermaid(source).unwrap_or_else(|error| panic!("{error}: {source}")))
}

#[test]
fn markdown_marks_are_left_out_and_other_marks_kept() {
    for (text, drawn) in [
        ("a \\* b **c**`d`*e*", "a * b cde"),
        ("i* j_k_ l", "i* j_k_ l"),
        ("**a* b", "*a b"),
        ("`` a ` b", "` a  b"),
        ("`` x", "`` x"),
        ("*a _b* c_", "a _b c_"),
        ("***x*** __y__", "x y"),
    ] {
        assert_eq!(rows(&format!("mindmap\n  root[{text}]")), [drawn], "{text}");
    }
    // Many runs that open nothing take no longer than the text is long.
    let long = format!(
        "mindmap\n  root[{}{}{}]",
        "_a ".repeat(200_000),
        "*b* ".repeat(200_000),
        r"\".repeat(400_000)
    );
    assert!(
        mermaid(&long)
            .unwrap_err()
            .contains("a drawing has at most 256")
    );
}

#[test]
fn text_over_several_lines_keeps_its_lines() {
    assert_eq!(
        rows("mindmap\n  root[\"one\n  two\n  three\"]\n    b"),
        ["one", "two", "three", "`-- b"]
    );
    // As many rows as a drawing has.
    let tall = format!("mindmap\n  root[\"{}\"]", "x\n".repeat(256));
    assert_eq!(rows(&tall).len(), 256);
    assert_eq!(
        rows("block\n  a[\"one\n  two\n  three\"] b[\"x <br> y\"]"),
        [
            "+-------+ +---+",
            "|  one  | | x |",
            "|  two  | | y |",
            "| three | |   |",
            "+-------+ +---+",
        ]
    );
    assert_eq!(
        rows("kanban\n  a[\"one\n  two\"]@{ label: \"La<br>bel\", ticket: \"A}1\", assigned: }"),
        [
            "+-----------+",
            "| La        |",
            "| bel (A}1) |",
            "+===========+",
            "| (empty)   |",
            "+-----------+",
        ]
    );
}

#[test]
fn c4_reads_types_directions_and_undeclared_names() {
    let drawn = rows(
        "C4Context
  Boundary(b, \"\", \"Yard\") {
    direction LR
    System(a, \"A\")
    System(c, \"C\")
  }
  direction TB
  System(a, \"A again\")
  Rel(a, c, \"to\")
  Rel(c, zed, \"ghost\")",
    );
    assert_eq!(
        drawn,
        [
            "  +------------+",
            "  | <<System>> |",
            "  |  A again   |",
            "  +-----+------+",
            "        |",
            "        to",
            "        |",
            "+-------+- [Yard] -+",
            "|       v          |",
            "| +------------+   |",
            "| | <<System>> |   |",
            "| |     C      |   |",
            "| +-----+------+   |",
            "|       |          |",
            "+-------+----------+",
            "        |",
            "      ghost",
            "        v",
            "     +-----+",
            "     | zed |",
            "     +-----+",
        ]
    );
}

#[test]
fn event_models_read_data_in_quotes() {
    let drawn = rows(
        "eventmodeling
  tf 01 cmd Pay \"in full\"
  entity Cart.Item
  tf 02 evt Paid `json`'{ \"id\": 1 }'",
    );
    assert_eq!(
        drawn,
        [
            "+----------------------+ +---------------+",
            "| [Command/Read Model] | |   [Events]    |",
            "|   <<Command>> #01    | | <<Event>> #02 |",
            "|         Pay          +>|     Paid      |",
            "+----------------------+ +---------------+",
            "| in full              | | { \"id\": 1 }   |",
            "+----------------------+ +---------------+",
        ]
    );
}

#[test]
fn tree_views_read_the_lines_tree_prints() {
    for source in [
        "treeView\n  src\n  ├── lib.rs\n  │   └── parts\n  │\n  └── main.rs ## starts here",
        "---\nconfig:\n  look: neo\n---\n\n%% note\ntreeView-beta\nsrc\n├─ lib.rs\n│\t└─ parts\n└─ main.rs ## starts here",
    ] {
        assert_eq!(
            rows(source),
            [
                "src",
                "|-- lib.rs",
                "|   `-- parts",
                "`-- main.rs  starts here",
            ],
            "{source}"
        );
    }
}

#[test]
fn a_radar_chart_with_no_curve_draws_its_axes() {
    assert_eq!(
        rows("radar\n  axis a, b")[..2],
        [
            "Range: 0..1 (circle, 5 ticks)",
            "a |-------|------|------|------|-------|"
        ]
    );
}

#[test]
fn block_links_draw_their_labels_where_boxes_are_close() {
    let drawn = rows(
        "block
  columns 3
  a b c
  d e f
  a -- \"a long label\" --> f
  c -- \"another long label\" --> d
  b -- \"third label\" --> e",
    )
    .join("\n");
    for label in ["a long label", "another long label", "third label"] {
        assert_eq!(drawn.matches(label).count(), 1, "{drawn}");
    }
}

/// Whether each chart draws every text listed with it, and none of those after `!`.
pub fn draws(charts: &[(&str, &[&str])]) {
    for (source, texts) in charts {
        let drawn = rows(source).join("\n");
        for text in *texts {
            let (absent, text) = text.strip_prefix('!').map_or((false, *text), |t| (true, t));
            assert_ne!(drawn.contains(text), absent, "{text}\n{drawn}");
        }
    }
}

#[test]
fn kanban_cards_read_their_data_as_yaml() {
    draws(&[(
        "kanban
  Todo
    a[Do]@{ \"ticket\": \"ABC-1\", 'priority': High }
    b[Old]@{
      # who
      assigned: 'It''s Sam' # lead

      label: New text
      icon: bug
    }
    c[Go]@{ ticket: 12, }
    d[Tag]@{ ticket: \"<b class=\"k\">T-1</b>\", bare }
    e[Two]@{ label: \"One line
      and more\", assigned: \"A
      B\" }",
        &[
            "Do (ABC-1, High)",
            "New text (It's Sam)",
            "Go (12)",
            "Tag (<b class=\"k\">T-1</b>)",
            "One line ",
            "and more (A B)",
            "!bare",
            "!Old",
            "!lead",
            "!bug",
        ],
    )]);
}

#[test]
fn a_directive_over_several_lines_names_the_main_branch() {
    draws(&[
        (
            "%%{init: {
  'gitGraph': {
    'nodeLabel': {'x': 1},
    'mainBranchName': 'trunk'
  }
}}%% gitGraph
  commit
  branch dev
  commit
  checkout trunk
  commit",
            &["trunk", "dev", "!main"],
        ),
        // Only the name in the `gitGraph` object counts.
        (
            "%%{init: {\"themeVariables\": {\"gitGraph\": 1, \"x\": \"mainBranchName: foo\"}}}%%\ngitGraph\ncommit",
            &["main", "!foo"],
        ),
        (
            "%%{init: {\"gitGraph\": {}, \"mainBranchName\": \"foo\"}}%%\ngitGraph\ncommit",
            &["main", "!foo"],
        ),
    ]);
}

#[test]
fn charts_read_what_shares_a_line() {
    draws(&[
        ("mindmap %% note\n  root", &["root", "!note"]),
        ("xychart\n;\ntitle Sales;; bar [1, 2]", &["Sales", "1", "2"]),
        ("journey title My day\nWork: 5: Me", &["My day", "Work"]),
        (
            "cynefin-beta\ncomplex %% one\n\"Probe\" %% two\nclear \"Sort\" %% three",
            &["Probe", "Sort", "!one", "!two", "!three"],
        ),
        (
            "treeView-beta\ntitle My tree\na b :::big icon(x) ## says  hi\n  c   d",
            &["My tree", "a b  says  hi", "c   d", "!big", "!icon"],
        ),
        (
            "treemap\n\"A\":::one\n  \"B\": 5:::two-2",
            &["A", "B", "!one", "!two"],
        ),
    ]);
}

#[test]
fn c4_calls_end_at_their_own_bracket() {
    draws(&[(
        "C4Context\nSystem(a, A (x), \"b) \\\"c\\\") d\")\nBoundary(b, \"B\") {\n}",
        &["A (x)", "b) \"c\") d"],
    )]);
}

#[test]
fn use_cases_read_link_ends_and_text_over_several_lines() {
    draws(&[(
        "usecase
actor A@{ \"icon\": \"x, y\" }, B
A o-- C
A x-- D
A --o E
A --x F
A e1@--> G
B --> H(\"`**Two**
lines`\")
note for B \"Hi\"",
        &[
            "<<actor>>",
            " B ",
            " o ",
            " x ",
            "Two ",
            "lines",
            "Hi",
            "!e1",
            "!**",
            "!icon",
        ],
    )]);
}

#[test]
fn zenuml_reads_quotes_groups_and_nested_calls() {
    draws(&[(
        "zenuml
@Starter(Bob)
group G { }
A->B
A.g(\"x\"\")
\"a\\tb\"\"c\"->B: x
try { B.f(g(1)) }
if(a(b)) { B.i() }",
        &[
            "Bob",
            "a b\"c",
            "f(g(1))",
            "g(\"x\"\")",
            "[try]",
            "[alt a(b)]",
            "i()",
            "!G",
        ],
    )]);
}

#[test]
fn zenuml_reads_kinds_emoji_hyphens_and_what_new_makes() {
    draws(&[
        (
            "zenuml
@Actor <<x>> A
@Database B as \"Data\"
[star] A.b()
[rocket] A->B: hi
[car] C
user-svc->db: q
x-y",
            &[
                "@Actor",
                "<<x>>",
                "@Database",
                "Data",
                "[star] A",
                "b()",
                "[car]C",
                " user-svc ",
                "x-y",
                "!| x-y",
            ],
        ),
        // Whoever starts sends what no one else does.
        (
            "zenuml\n@Starter A\nB.c()",
            &["| A |", "| B |", "c()", "!(*)"],
        ),
        (
            "zenuml\na = new A(1)\nb = new A(2)\nnew [sun] A()\na.go()",
            &["a:A", "b:A", "new A(1)", "new A(2)", "[sun] A", "| a |"],
        ),
    ]);
}

#[test]
fn use_case_links_end_at_a_mark_and_data_runs_over_lines() {
    draws(&[(
        "usecase
actor User@{
type: hollow
} <<staff>>
User--oB1
User--xC1
User e4@o-- D1
e4@{ animate: true }
Login@{ \"business\": \"a } b\" }:::big <<core>>",
        &[
            "<<staff>>",
            "| B1 |",
            "| C1 |",
            "| D1 |",
            "<<core>>",
            "!hollow",
            "!business",
            "!big",
            "!e4",
        ],
    )]);
}

#[test]
fn event_models_keep_notes_in_data_and_draw_a_link_to_itself() {
    draws(&[(
        "eventmodeling
%% above
data E {
q: 50 %% of
%% whole
}
tf 02 cmd B [[E]] %% after
tf 03 evt C { a: 5 %% x } %% after
tf 04 cmd D ->> 04
tf 05 evt G
->> 03",
        &["q: 50 %% of", "%% whole", "a: 5 %% x", "!after", "!above"],
    )]);
    let looped = rows("eventmodeling\ntf 01 ui A ->> 01").join("\n");
    assert_ne!(looped, rows("eventmodeling\ntf 01 ui A").join("\n"));
}

#[test]
fn wardley_maps_read_an_evolve_first_and_every_labelled_link() {
    draws(&[(
        "wardley-beta
evolve A 0.8
component A [0.9, 0.5]
component B [0.2, 0.5]
A +'back'< B
A +'both'<> B
A +'on'> B",
        &["-> 0.80", "A <- B (back)", "A <-> B (both)", "A -> B (on)"],
    )]);
}
