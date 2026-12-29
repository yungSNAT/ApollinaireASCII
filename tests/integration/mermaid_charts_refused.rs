// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! What the charts of the smaller Mermaid types refuse, with the line at fault.

use apollinaire_ascii::diagram::{flowchart, journey, mermaid, swimlane, zenuml};

#[test]
fn charts_refuse_what_they_cannot_read_with_the_line() {
    let flows: String = (0..65).map(|i| format!("flow a{i}\n")).collect();
    let boundaries: String = (0..13)
        .map(|i| format!("Boundary(b{i}, \"B\") {{\n"))
        .collect();
    let points: String = (0..56)
        .map(|i| format!("p{i}: [0.{}, 0.{}]\n", i % 8 * 125, i / 8 * 125))
        .collect();
    for (source, message) in [
        (
            "mindmap\n  root[\"one\n  two",
            "Line 2: the node's shape is not closed",
        ),
        (
            &*format!("mindmap\n  root[\"{}\"]", "x\n".repeat(260)),
            "Line 2: the node's text has 260 rows; a drawing has at most 256",
        ),
        // Strings that do not close, each on a line that ends in a `\\`.
        (
            &*format!("zenuml\na(\n{}", "\\\"\\\n".repeat(200_000)),
            "Line 2: the ( here is not closed",
        ),
        (
            &*format!("agentflow\n{flows}"),
            "Line 66: flows nest at most 64 deep",
        ),
        (
            "C4Context\nBoundary(b, \"B\") {\nBoundary(b, \"B\") {",
            "Line 3: C4 boundary b is inside itself",
        ),
        (
            &*format!("C4Context\n{boundaries}"),
            "Line 13: C4 boundaries nest at most 11 deep",
        ),
        (
            "C4Context\nSystem(a, \"A\")\nRel(a)",
            "Line 3: C4 relationship requires source, target and label",
        ),
        (
            "eventmodeling\ntf 01 cmd Pay \"in full",
            "Line 2: unclosed inline data",
        ),
        (
            "eventmodeling\ntf 01 cmd Pay\n/* not closed",
            "The comment opened on line 3 is not closed",
        ),
        (
            "gitGraph LR\ncommit",
            "Line 1: a Git graph starts with gitGraph, gitGraph LR:, gitGraph TB: or gitGraph BT:",
        ),
        (
            "kanban\na[\"x",
            "Line 2: the shape or @{ } opened here is not closed",
        ),
        (
            &*format!("kanban\na[\"{}\"]", "x\n".repeat(260)),
            "Line 2: the node's text has 260 rows; a drawing has at most 256",
        ),
        (
            "kanban\na[x]@{ ticket: 1 } b",
            "Line 2: 'b' follows the node's @{ }",
        ),
        (
            "quadrantChart\na: [0.1, 0.2] fast",
            "Line 2: only a style such as radius: 5 follows a point's coordinates, not 'fast'",
        ),
        (
            &*format!("quadrantChart\n{points}"),
            "A quadrant chart has points in at most 52 places",
        ),
        (
            "railroad-ebnf\n",
            "A railroad diagram needs at least one grammar rule",
        ),
        (
            "treemap\n\"a\" 40",
            "Line 2: expected `:` and a value after the treemap label, not `40`",
        ),
        (
            "C4Context\nPerson(a, \"A\") Person(b, \"B\")",
            "Line 2: 'Person(b, \"B\")' follows a C4 statement; put it on a line of its own",
        ),
        (
            "C4Context\nPerson(a, \"A)",
            "Line 2: unclosed quoted C4 argument",
        ),
        (
            "usecase\nactor A <<x>> lost",
            "Line 2: 'lost' follows the name here",
        ),
        (
            "usecase\nLogin@{ business: true } lost",
            "Line 2: 'lost' follows the name here",
        ),
        (
            "usecase\nactor A <<x",
            "Line 2: '<<x' follows the name here",
        ),
        (
            "usecase\nactor A@{\ntype: hollow",
            "The `@{ }` opened on line 2 is not closed",
        ),
        (
            "wardley-beta\nevolve Z 0.8\ncomponent A [0.9, 0.5]",
            "Line 2: evolve references unknown component `Z`",
        ),
        (
            "block
columns 1
n0
n1
n0-- \"word word word\" -->n1
n0-- \"word word word\" -->n1
n0-- \"word word word\" -->n1
n0-- \"word word word\" -->n1
n0-- \"word word word\" -->n1
n0-- \"word word word\" -->n1
n0-- \"word word word\" -->n1
n0-- \"word word word\" -->n1",
            "The labels of the links do not fit between the boxes; use shorter labels",
        ),
        (
            "treemap\n\"E\":::c: 5",
            "Line 2: 'c: 5' is not a class name",
        ),
        (
            "kanban\na[x]@{\nlabel: |\n  Fix it\n}",
            "Line 2: the node's data is read only as key: text entries, not 'label: |'",
        ),
        (
            "kanban\na[x]@{\nlabel: two\n  lines\n}",
            "Line 2: the node's data is read only as key: text entries, not 'lines'",
        ),
        (
            "kanban\na[x]@{ assigned: [a, b] }",
            "Line 2: the node's data is read only as key: text entries, not 'assigned: [a'",
        ),
        (
            "kanban\na[x]@{ label: \"a\\nb\" }",
            "Line 2: the node's data is read only as key: text entries, not 'label: \"a\\nb\"'",
        ),
        (
            "%%{init: {\ngitGraph\ncommit",
            "Line 1: unclosed directive `%%{`",
        ),
        (
            "treeView-beta\na\n  my├file.txt",
            "Line 3: ├ (U+251C) cannot be written in ASCII",
        ),
        (
            "treeView-beta\na\n├──\n└── b",
            "Line 3: ├ (U+251C) cannot be written in ASCII",
        ),
        (
            "C4Context\nRelIndex(, a, b, \"x\")",
            "Line 2: RelIndex requires an index",
        ),
        (
            "C4Context\nRel(, b, \"x\")",
            "Line 2: C4 element alias cannot be empty",
        ),
        (
            "gantt\nA :2026-01-01, 999999999h",
            "Line 2: a task lasts at most 100 years",
        ),
        (
            "C4Context\nPerson(a, \"x (\") Person(b, \"y\")",
            "Line 2: 'Person(b, \"y\")' follows a C4 statement; put it on a line of its own",
        ),
        (
            "mindmap\n  a├b",
            "Line 2: ├ (U+251C) cannot be written in ASCII",
        ),
        (
            &*format!("xychart-beta\nbar [{}1]", "1, ".repeat(300)),
            "The xychart exceeds the 256-row limit",
        ),
        (
            "usecase\nactor A(\"`x\ny",
            "The text opened on line 2 is not closed",
        ),
        (
            "usecase\nactor A\nnote for Z \"Hi\"",
            "Line 3: the note is for Z, which is not declared",
        ),
        (
            "usecase\nactor A\nnote A \"Hi\"",
            "Line 3: a note is written note for Name \"text\"",
        ),
        (
            "usecase\njson X",
            "Line 2: a json node is not drawn; use actors, use cases, boundaries and notes",
        ),
        (
            "wardley-beta\nsize [a, 2]",
            "Line 2: size takes 2 numbers in brackets",
        ),
        (
            "wardley-beta\nannotation x,[0.5, 0.5] \"t\"",
            "Line 2: annotation is written annotation 1,[0.5, 0.5] \"text\"",
        ),
        (
            "wardley-beta\nnote \"t\" 0.5",
            "Line 2: note is written note \"text\" [0.5, 0.5]",
        ),
        (
            "wardley-beta\nnote [0.5, 0.5]",
            "Line 2: note is written note \"text\" [0.5, 0.5]",
        ),
        (
            "wardley-beta\nevolution One",
            "Line 2: evolution needs at least 2 stages",
        ),
        (
            &*format!("wardley-beta\nevolution {}Z", "A -> ".repeat(40)),
            "Line 2: evolution has at most 16 stages",
        ),
        (
            &*format!("wardley-beta\n{}", "note \"t\" [0.5, 0.5]\n".repeat(600)),
            "Line 66: wardley map exceeds 64 components",
        ),
        ("zenuml\n<<x A", "Line 2: expected a statement, not '<'"),
        ("zenuml\n[x A", "Line 2: expected a statement, not '['"),
        (
            "zenuml\nif(x)",
            "Line 2: expected a { to start the block of if, not the end of the diagram",
        ),
        (
            "zenuml\nif(x) {",
            "Line 2: the block that starts here is not closed",
        ),
        (
            &*format!("zenuml\n{}", "A.f()\n".repeat(20_000)),
            "Line 258: a zenuml diagram has at most 256 messages, notes and block lines",
        ),
    ] {
        assert_eq!(
            mermaid(source).unwrap_err(),
            message,
            "{}",
            &source[..60.min(source.len())]
        );
    }
}

#[test]
fn an_agentflow_chart_refuses_what_a_flowchart_does() {
    let long = "x".repeat(513);
    for (source, error) in [
        (
            "agentflow TB now\na[A]",
            "Line 1: unexpected text on agentflow diagram header",
        ),
        (
            "agentflow\naccDescr {\nwhat it shows",
            "The accDescr block opened on line 2 is not closed",
        ),
        ("agentflow\na[A]:::b c", "Line 2: invalid node class"),
        (
            &*format!("agentflow\na[A] -->|{long}| b[B]"),
            "Line 2: edge label exceeds the canvas width",
        ),
    ] {
        assert_eq!(mermaid(source).unwrap_err(), error, "{source}");
    }
}

#[test]
fn a_type_read_by_its_own_function_refuses_other_types() {
    for read in [flowchart, swimlane, zenuml] {
        read("pie LR\n\"a\": 1").unwrap_err();
    }
    journey("journeyed\nWork: 5: Me").unwrap_err();
    // As much text as is read at all.
    let error = flowchart(&"%".repeat(16 << 20)).unwrap_err();
    assert!(!error.contains("limit"), "{error}");
}

#[test]
fn charts_name_the_line_of_an_odd_mark_or_a_missing_part() {
    for (source, error) in [
        (
            "zenuml\n\"\"\"b\"->A: x",
            "Line 2: a participant's name in quotes needs some text",
        ),
        (
            "zenuml\n\"\"\nA",
            "Line 2: a participant's name in quotes needs some text",
        ),
        ("zenuml\n%A", "Line 2: expected a statement, not '%'"),
        ("zenuml\n/A", "Line 2: expected a statement, not '/'"),
        ("zenuml\n<A", "Line 2: expected a statement, not '<'"),
        (
            "zenuml\n<<a\nb>> A",
            "Line 2: expected a statement, not '<'",
        ),
        ("zenuml\n@1 A", "Line 2: expected a statement, not '@'"),
        ("zenuml\n[]A", "Line 2: expected a statement, not '['"),
        (
            "zenuml\nA->;",
            "Line 2: expected a participant after the arrow, not ';'",
        ),
        (
            "zenuml\nif(x) { A }; else { B }",
            "Line 2: else follows no if",
        ),
        ("zenuml\nA.f(\"x", "Line 2: the ( here is not closed"),
        (
            "zenuml\ntry foo { A.b() } catch { A.c() }",
            "Line 2: expected a { to start the block of try, not 'foo'",
        ),
        (
            "zenuml\nA -> <x>> B: hi",
            "Line 2: expected a participant after the arrow, not '<'",
        ),
        (
            "zenuml\nA - B: hi",
            "Line 2: expected a message or another participant, not '-'",
        ),
        // Only letters are in a name, not every character outside ASCII.
        (
            "zenuml\nA \u{2192} B: hi",
            "Line 2: expected a message or another participant, not '\u{2192}'",
        ),
        (
            "zenuml\nA\u{2192}B: hi",
            "Line 2: expected a message or another participant, not '\u{2192}'",
        ),
        (
            "zenuml\n\u{1f47b}->B: x",
            "Line 2: expected a statement, not '\u{1f47b}'",
        ),
        (
            "eventmodeling\nfoo bar",
            "Line 2: `foo bar` is not an eventmodeling statement this reads",
        ),
        (
            "eventmodeling\nfoo",
            "Line 2: `foo` is not an eventmodeling statement this reads",
        ),
        (
            "eventmodeling\nentity a b",
            "Line 2: `entity a b` is not an eventmodeling statement this reads",
        ),
        (
            "radar\naxis A, B\ncurve x{1 2, 3}",
            "Line 3: invalid radar number `1 2`",
        ),
        (
            "radar\naxis A, B\ncurve x{abc, 3}",
            "Line 3: invalid radar number `abc`",
        ),
        (
            "C4Context\nSystem(a, \"A (x\") junk",
            "Line 2: 'junk' follows a C4 statement; put it on a line of its own",
        ),
        (
            "C4Context\nSystem(a, A)\nRel(a, a)",
            "Line 3: C4 relationship requires source, target and label",
        ),
        (
            "C4Context\nSystem(a, A)\nRelIndex(1, a, a)",
            "Line 3: C4 relationship requires source, target and label",
        ),
        (
            "treeView-beta\na :::",
            "Line 2: ':::' follows the node's name",
        ),
        (
            "treeView-beta\na\n\u{2502} foo\n\u{2514}\u{2500}\u{2500} b",
            "Line 3: \u{2502} (U+2502) cannot be written in ASCII",
        ),
        (
            "wardley\nevolution A",
            "Line 2: evolution needs at least 2 stages",
        ),
        (
            "wardley\nevolution  -> B",
            "Line 2: each stage needs a name, and an end after the stage before it",
        ),
        (
            "wardley\nevolution A@0.5 -> B@0.5 -> C",
            "Line 2: each stage needs a name, and an end after the stage before it",
        ),
        (
            "usecase\nA --> B --> C",
            "Line 2: invalid usecase identifier \"B --> C\"",
        ),
        (
            "railroad-ebnf\na = \"x\"\n\n  (* c\n  *) \"y\" ) ;",
            "Line 5: expected `;` after rule `a`",
        ),
        (
            "railroad-ebnf\n\na = \"x\" ;\n\n   b = \"y\" ) ;\nc = \"z\" ;",
            "Line 5: expected `;` after rule `b`",
        ),
        (
            "railroad-ebnf\na = \"x\ny\"\n\"z\" ) ;",
            "Line 4: expected `;` after rule `a`",
        ),
        (
            "xychart\ntitle\nbar [1]",
            "Line 2: unexpected xychart statement `title`",
        ),
        (
            "xychart\nx-axis\nbar [1]",
            "Line 2: unexpected xychart statement `x-axis`",
        ),
        (
            "xychart\ny-axis\nbar [1]",
            "Line 2: unexpected xychart statement `y-axis`",
        ),
        ("xychart\nbar", "Line 2: unexpected xychart statement `bar`"),
    ] {
        assert_eq!(mermaid(source).unwrap_err(), error, "{source}");
    }
}
