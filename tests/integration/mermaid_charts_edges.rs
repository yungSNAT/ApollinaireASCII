// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Names, marks and numbers at the edges of what the smaller Mermaid types read.

use crate::mermaid_charts::draws;
use apollinaire_ascii::diagram::mermaid;

#[test]
fn markdown_marks_pair_as_commonmark_pairs_them() {
    for (text, drawn) in [
        (r"\**x*", "*x"),
        (r"ab \*c*", "ab *c*"),
        (r"a\b \\*c*", r"a\b \c"),
        ("*a*b", "ab"),
        ("a*b*", "ab"),
        ("*a *b*", "*a b"),
        ("*a * b*", "a * b"),
        ("_a_b", "_a_b"),
        ("*a* _b c* d_", "a b c* d"),
        ("**a* b*", "a b"),
        ("**a* b**", "a b*"),
        ("*a **b***", "a b"),
        ("_a *b* c_", "a b c"),
        ("*a _b* c_", "a _b c_"),
        ("a `b * c` *d*", "a b * c d"),
        ("a `b *c*", "a `b c"),
        ("``a `b` c", "``a b c"),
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
        ("eventmodeling\ntf 01 /**/ ui a/b", &["  a/b  ", "!*"]),
        ("gitGraph\ncommit id: \"a\\\"b\"", &["o  a\"b"]),
        ("treeView-beta\na##b c", &["a##b c"]),
        (
            "usecase\nFoo--Bar\nMax--Baz",
            &["| Foo |", "| Bar |", "| Max |", "| Baz |"],
        ),
        (
            "wardley\nevolution A -> B\ncomponent X [0.5, 0.5]",
            &["A | B ->"],
        ),
        ("gantt\nA :2026-01-01,\nB :2026-01-01, 2d", &["A =", "B =="]),
        ("gantt\ndateFormat X\nexcludes weekends\nA :0, 2", &["A =="]),
        (
            "xychart\nbar [0.0000001, -0, 1]",
            &["0.0000001", ". 0\n", "!-0"],
        ),
        (
            "radar\naxis A, B, C\ncurve x{A 1, B:2, C: 3}",
            &["| A=1", "| A=2", "| A=3"],
        ),
    ]);
}
