// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::*;

/// The chart's rows without their right padding.
fn drawn(source: &str) -> String {
    let frame = zenuml(source).unwrap_or_else(|error| panic!("{source}: {error}"));
    let text = frame.text();
    text.lines()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_same_chart_is_drawn_however_it_is_written() {
    let plain = "A->B: hi\nB.go(1) {\nif (x) {\nreturn y\n}\n}\nz = A.ask()";
    for other in [
        "@Starter(A) A->B: hi\n B.go(1) { if (x) { return y } };const z = A.ask()",
        "A->B:hi\n\n/* a\nb */B.go( 1 ) {\nif x { return \"y\" // so\n} }\nstatic T z=A.ask()",
        "A->B:  hi  \n@startuml\nA->B.go(1) {if \"x\" {return y;}}\nz = A.ask()\n@EndUml",
        "\"A\"->\"B\": hi\n\"B\".\"go\"(1) {if(x){return y}}readonly z = await A.ask()",
    ] {
        let starter = |chart: &str| format!("zenuml\nA B\n@Starter(A)\n{chart}");
        assert_eq!(drawn(&starter(other)), drawn(&starter(plain)), "{other}");
    }
}

#[test]
fn quotes_that_do_not_close_are_plain_text() {
    let source = "zenuml\nA.say(5\" wide)\nA.b(\"x\" + 6\" tall) {\nreturn 7\" deep\n}";
    let text = drawn(source);
    for said in ["say(5\" wide)", "b(\"x\" + 6\" tall)", "7\" deep"] {
        assert!(text.contains(said), "{text}");
    }
}

#[test]
fn a_refusal_names_the_line_and_what_is_wrong() {
    for (source, error) in [
        ("", "A zenuml diagram needs at least one participant"),
        ("\nA B\n}", "Line 4: this } closes no block"),
        (
            "A.b() {\n c()",
            "Line 2: the block that starts here is not closed",
        ),
        ("A.b(\n c", "Line 2: the ( here is not closed"),
        (
            "if (a)\n\nb",
            "Line 4: expected a { to start the block of if, not 'b'",
        ),
        ("else { a }", "Line 2: else follows no if"),
        ("a()\ncatch { a }", "Line 3: catch follows no try"),
        ("finally { a }", "Line 2: finally follows no try"),
        ("ref \"a\"", "Line 2: expected a ( after ref, not '\"a\"'"),
        ("ref(\"a\" b)", "Line 2: expected a , or ) in ref, not 'b'"),
        (
            "ref(\"a\", 2)",
            "Line 2: expected a participant in ref, not '2'",
        ),
        ("ref(2)", "Line 2: expected a title, not '2'"),
        (
            "@Starter()\nA",
            "Line 2: expected the starter's name, not ')'",
        ),
        (
            "@Starter(A B)",
            "Line 2: expected a ) after the starter's name, not 'B'",
        ),
        (
            "group {\n group b { } }",
            "Line 3: a group holds no other group",
        ),
        ("A\ngroup b {\n c", "Line 3: the group here is not closed"),
        (
            "group 2 { }",
            "Line 2: expected a group's name or {, not '2'",
        ),
        ("A as 3", "Line 2: expected a name after as, not '3'"),
        (
            "A , B",
            "Line 2: expected a message or another participant, not ','",
        ),
        (
            "\"\"->A: b",
            "Line 2: a participant's name in quotes needs some text",
        ),
        (
            "A->: hi",
            "Line 2: expected a participant after the arrow, not ':'",
        ),
        (
            "A->B hi",
            "Line 2: expected the : before a message's text, not 'hi'",
        ),
        ("->B: hi", "Line 2: expected a statement, not '->'"),
        ("@reply\nA.b()", "Line 3: expected an arrow, not '.'"),
        (
            "@reply\n: a",
            "Line 3: expected the participant that replies, not ':'",
        ),
        (
            "A.\n",
            "Line 2: expected a method after the ., not the end of the line",
        ),
        (
            "A.",
            "Line 2: expected a method after the ., not the end of the line",
        ),
        (
            "const a b c",
            "Line 2: expected the = after a variable's name, not 'c'",
        ),
        ("const 3 = b", "Line 2: expected a variable's name, not '3'"),
        (
            "new 3",
            "Line 2: expected the participant that new makes, not '3'",
        ),
        ("a = 3", "Line 2: expected a statement, not '3'"),
        (
            "a = \"b",
            "Line 2: expected a statement, not a quote that does not close",
        ),
        (
            "A->B: \u{4e2d}",
            "Line 2: \u{4e2d} (U+4E2D) cannot be written in ASCII",
        ),
    ] {
        let given = zenuml(&format!("zenuml\n{source}")).unwrap_err();
        assert_eq!(given, error, "{source}");
    }
}

#[test]
fn the_most_blocks_and_messages_are_drawn_and_1_more_is_refused() {
    let nested = |depth: usize| {
        let source = format!(
            "zenuml\nA.b(){}{}",
            "{ c()".repeat(depth),
            "}".repeat(depth)
        );
        zenuml(&source)
    };
    assert!(nested(MAX_NESTING).is_ok());
    assert_eq!(
        nested(MAX_NESTING + 1).unwrap_err(),
        "Line 2: blocks nest at most 64 deep"
    );
    let several = |count: usize| {
        let mut reader = Reader::default();
        (0..count).try_for_each(|_| reader.message(0, 0, b'-', String::new()))
    };
    assert!(several(MAX_EVENTS).is_ok());
    assert_eq!(
        several(MAX_EVENTS + 1).unwrap_err(),
        "Line 1: a zenuml diagram has at most 256 messages, notes and block lines"
    );
    let people = |count: usize| {
        let mut reader = Reader::default();
        (0..count).try_for_each(|name| reader.person(&format!("p{name}")).map(drop))
    };
    assert!(people(MAX_PARTICIPANTS).is_ok());
    assert_eq!(
        people(MAX_PARTICIPANTS + 1).unwrap_err(),
        "Line 1: a zenuml diagram has at most 64 participants"
    );
}
