// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Names, marks and numbers at the edges of what the smaller Mermaid types read.

use crate::mermaid_charts::draws;
use apollinaire_ascii::diagram::mermaid;

#[test]
fn markdown_marks_pair_as_mermaid_pairs_them() {
    for (text, drawn) in [
        (r"\**x*", "*x"),
        (r"ab \*c*", "ab *c*"),
        (r"a\b \\*c*", r"a\b \c"),
        ("*a*b", "ab"),
        ("a*b*", "ab"),
        ("*a *b*", "a *b"),
        ("*a * b*", "a * b"),
        ("_a_b", "a_b"),
        ("*a* _b c* d_", "a b c d_"),
        ("**a* b*", "*a b*"),
        ("**a* b**", "a* b"),
        ("*a **b***", "a b"),
        ("_a *b* c_", "a *b c_"),
        ("*a _b* c_", "a _b c_"),
        ("a `b * c` *d*", "a b * c d"),
        ("a `b *c*", "a `b c"),
        ("*x `a*`", "x a*"),
        ("*a*b _c* d_", "ab c d_"),
        ("``a `b` c", "`a b` c"),
        ("***x** y*", "x y"),
        ("**x**y** z", "xy** z"),
        ("**a.**b", "a.b"),
        ("*x * 2 * 3", "x * 2 * 3"),
        ("__init__ a__b__c", "init a__b__c"),
        ("p_q_ _r_", "p_q_ r"),
        ("****", "****"),
        ("a `` b `c`", "a ` b c`"),
        ("(_x_)", "(x)"),
        ("x\\ *y*", "x\\ y"),
    ] {
        let chart = mermaid(&format!("mindmap\n  a[\"`{text} .`\"]")).unwrap();
        assert_eq!(chart.text().trim_end(), format!("{drawn} ."), "{text}");
    }
}

#[test]
fn zenuml_reads_titles_and_names_where_they_stand() {
    draws(&[
        ("zenuml\ntitle.go()", &["| title |", "go()"]),
        ("zenuml\nA; title B", &["| title |", "| B |"]),
        ("zenuml\nA\ntitle My T", &["My T", "| A |", "!| title |"]),
        (
            "zenuml\na_b->$c: x\n\u{e9}t\u{e9}->a_b",
            &["| a_b |", "| $c |", "| ete |"],
        ),
        ("zenuml\nA->B: a } b", &[" a } b "]),
        ("zenuml\nA->B: x\nC as D\nE #fff", &["| D |", "| E |"]),
        // Braces in a message's text do not close its block.
        (
            "zenuml\nif (x) { A->B: say {hi} }\nC->D: next",
            &["alt x", " say {hi} ", " next "],
        ),
        // A string ends with its line, even after a `\\`.
        ("zenuml\nA->B: \"x\\\nB->A: y", &["\"x\\", " y "]),
        (
            "zenuml\n@_a B #fff C 5",
            &["@_a", "|  B  |", "| C |", "!fff", "!5"],
        ),
        ("zenuml\nA.f(\"x\n\")\")", &["f(\"x \")\")"]),
        (
            "zenuml\nA.m() { return x\" }\nA.n() { return \"a\" + \"b\" }",
            &["x\"", "\"a\" + \"b\""],
        ),
    ]);
    // A group stands where the first of its members does.
    let grouped = mermaid("zenuml\nA\nB\ngroup G { A C }").unwrap().text();
    let order: Vec<Option<usize>> = ["| A |", "| C |", "| B |"]
        .map(|name| grouped.find(name))
        .into();
    assert!(order.is_sorted() && order[0].is_some(), "{grouped}");
}

#[test]
fn charts_keep_marks_inside_names_and_values() {
    draws(&[
        (
            "kanban\n  t[Todo]\n    a[\"x]\n    y\"]\n    :::big",
            &["x]", "| y ", "!big"],
        ),
        // Data over more lines than a drawing has rows.
        (
            &*format!(
                "kanban\n  t[Todo]\n    a[Do]@{{\n{}priority: High }}",
                "# note\n".repeat(300)
            ),
            &["Do", "High"],
        ),
        ("eventmodeling\ntf 01 /**/ ui a/b", &["  a/b  ", "!*"]),
        ("gitGraph\ncommit id: \"a\\\"b\"", &["o  a\"b"]),
        ("treeView-beta\na##b c", &["a##b c"]),
        // Names a column out of line stay beside the one above.
        (
            "treeView-beta\na\n\u{251c}\u{2500}\u{2500} b\n\u{2502}   \u{251c}\u{2500}\u{2500} c\n\u{2502}  \u{251c}\u{2500}\u{2500} d\n\u{2502}    \u{251c}\u{2500}\u{2500} e",
            &["`-- b", "    |-- c", "    |-- d", "    `-- e"],
        ),
        (
            "usecase\nFoo--Bar\nMax--Baz",
            &["| Foo |", "| Bar |", "| Max |", "| Baz |"],
        ),
        // Only a style for a link's name draws nothing.
        ("usecase\nA e1@--> B\ne1", &["| A |", "| B |", "| e1 |"]),
        (
            "usecase\nA e1@--> B\ne1@{ animate: true }",
            &["| A |", "| B |", "!e1"],
        ),
        (
            "wardley\nevolution A -> B\ncomponent X [0.5, 0.5]",
            &["  A                       B"],
        ),
        // Equal stages when 1 end is not given, even the last.
        (
            "wardley\nevolution A@0.1 -> B@0.2 -> C\ncomponent X [0.5, 0.5]",
            &["|                :               :               |"],
        ),
        // Every series spans the axis, which the first sets when it is not given.
        (
            "xychart\nx-axis 0 --> 6\nline [3, 2, 5]\nline [1, 4, 2, 6]",
            &[
                "0 | ", " 3/1", "2 | ", " -/4", "3 | ", " 2/-", "4 | ", " -/2", "6 | ", " 5/6",
            ],
        ),
        (
            "xychart\nline [3]\nline [1, 4]",
            &["1 | ", " 3/1", " -/4", "!2 | "],
        ),
        (
            "xychart\nline [3, 2]\nline [1, 4, 2]",
            &[" 3/1", "1.5 | ", " -/4", "2 | ", " 2/2"],
        ),
        ("gantt\nA :2026-01-01,\nB :2026-01-01, 2d", &["A =", "B =="]),
        ("gantt\ndateFormat X\nexcludes weekends\nA :0, 2", &["A =="]),
        // A value past the last name is numbered by its place.
        (
            "xychart\nx-axis [a, b]\nbar [1, 2, 3]",
            &["a | ", "b | ", "3 | "],
        ),
        (
            "xychart\nbar [0.0000001, -0, 1]",
            &["0.0000001", ". 0\n", "!-0"],
        ),
        (
            "radar\naxis A, B, C\ncurve x{A 1, B:2, C: 3}",
            &["| A=1", "| A=2", "| A=3"],
        ),
        (
            "radar\naxis A, B, C\ncurve x{A:1,B:2,C:3}",
            &["| A=1", "| A=2", "| A=3"],
        ),
    ]);
}
