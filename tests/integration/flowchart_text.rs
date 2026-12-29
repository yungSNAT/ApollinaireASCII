// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Text in flowcharts as Mermaid 13 draws it, and the links it may stand beside.

use crate::mermaid_support;

use apollinaire_ascii::diagram::flowchart;
use mermaid_support::rows;

fn draw(body: &str) -> Vec<String> {
    let source = format!("graph LR\n{body}");
    rows(flowchart(&source).unwrap_or_else(|error| panic!("{source}: {error}")))
}

fn refused(body: &str) -> String {
    flowchart(&format!("graph LR\n{body}")).unwrap_err()
}

#[test]
fn markdown_strings_lose_the_marks_round_bold_and_italic_words() {
    for (text, drawn) in [
        ("**bold** and *italic*", "bold and italic"),
        ("__bold__ _italic_ ***both***", "bold italic both"),
        ("*x* > y < z & #quot;w#quot;", "x > y < z & #quot;w#quot;"),
        ("2 * 3 * 4 and a*b*c", "2 * 3 * 4 and abc"),
        ("a_b_c **un closed", "a_b_c **un closed"),
        (
            "x<y List<String> <BRx> a <b c <b<i",
            "x<y List<String> <BRx> a <b c <b<i",
        ),
        (r"\*x\* a\b", r"*x* a\b"),
        ("*Basic\nStory*", "*Basic<br>Story*"),
        ("*one*<br/>\n\n  **two**\\n_three_", "one<br>two<br>three"),
        (
            "# 1. www.x.org ~~y~~ me@x.org",
            "# 1. www.x.org ~~y~~ me@x.org",
        ),
        (
            "\u{441}\u{43b}\u{43e}_a_\u{442}\u{43e} *\u{3b1}*",
            "sloato alpha",
        ),
        ("<a\nhref='x'>", "<a<br>href='x'>"),
        // A list keeps a mark before each item.
        (" - *a*\n -  b", "* a<br>- b"),
        (
            "- a\n  - b\n    - c\n- d\nend",
            "* a<br>- b<br>- c<br>* d<br>end",
        ),
        ("x<br>* b\n-c\n- ", "x<br>* b<br>-c<br>-"),
        ("x\n    - a\n  - b\n    - c", "x<br>* a<br>* b<br>- c"),
    ] {
        assert_eq!(
            draw(&format!("A[\"`{text}`\"]")),
            draw(&format!("A[\"{drawn}\"]")),
            "{text}"
        );
    }
    assert_eq!(
        draw("A -->|\"`**a** b`\"| B -- \"`_c_`\" --> C"),
        draw("A -->|a b| B -- c --> C")
    );
    // Mermaid's id for a title keeps its marks, so a link to `G` meets a node of that name.
    assert_eq!(
        draw("subgraph \"`**G**`\"\nX\nend\nB --> G"),
        draw("subgraph s [G]\nX\nend\nB --> G")
    );
    assert_eq!(
        draw("subgraph \"`G`\"\nX\nend\nB --> G"),
        draw("subgraph G\nX\nend\nB --> G")
    );
    for title in ["G ", "G<br>", "G\n", " G"] {
        assert_eq!(
            draw(&format!("subgraph \"`{title}`\"\nX\nend\nB --> G")),
            draw("subgraph s [G]\nX\nend\nB --> G"),
            "{title:?}"
        );
    }
    // Without double quotes the backticks are text.
    assert!(draw("A[`*x*`]")[1].contains("| `*x*` |"));
}

#[test]
fn markdown_strings_that_mermaid_draws_as_more_than_text_are_refused() {
    for text in ["", " ", "a`b", "a`"] {
        assert_eq!(
            refused(&format!("A[\"`{text}`\"]")),
            "Line 2: a Markdown string is text between 2 backticks",
            "{text}"
        );
    }
    for text in [
        "[a](b)",
        "<b>x</b>",
        "x</i>",
        "<SUB >x",
        "<img src='x'/>",
        "a \\#35;",
        "a \\&lt;",
    ] {
        assert_eq!(
            refused(&format!("A[\"`{text}`\"]")),
            "Line 2: a Markdown string is read only without a link, an HTML tag but <br> and a \\ before a # or &",
            "{text}"
        );
    }
    assert_eq!(
        refused("A[\"`x\"]"),
        "Line 2: a Markdown string is text between 2 backticks"
    );
    // Text after a Markdown string is Markdown too, which is not read.
    assert_eq!(
        refused("A[\"`x`\" y]"),
        "Line 2: the shape at column 2 is not closed"
    );
}

#[test]
fn text_goes_on_after_its_closing_quote_as_mermaid_reads_it() {
    for (written, drawn) in [
        (r#"A["say \"hi\""] --> B"#, r#"A["say \hi\"] --> B"#),
        (
            r#"A["x"y""]:::c --> B("p\"q\"")"#,
            r#"A["xy"] --> B["p\q\"]"#,
        ),
        (r#"A["x" y]"#, r#"A["x y"]"#),
        (r#"A["" y; z]"#, r#"A["y; z"]"#),
        (
            r#"A[/"x" y/z/] --> B(("x" y))"#,
            r#"A["x y/z"] --> B["x y"]"#,
        ),
        ("A[\"x\"\ny\n]", "A[\"x<br>y\"]"),
        (r#"A["a" *b* `c`]"#, r#"A["a *b* `c`"]"#),
        (
            r#"A -->|"x" y| B -- "p" q --> C"#,
            r#"A -->|"x y"| B -->|"p q"| C"#,
        ),
    ] {
        assert_eq!(draw(written), draw(drawn), "{written}");
    }
    for body in [
        r#"A["say "hi" now"]"#,
        r#"A["x" (y)]"#,
        r#"A["x" y"]"#,
        "A[\"x\"\nB[\"y\"]",
    ] {
        assert_eq!(
            refused(body),
            "Line 2: the shape at column 2 is not closed",
            "{body}"
        );
    }
}

#[test]
fn a_dotted_link_may_leave_out_its_first_dash() {
    for (short, long) in [
        ("A .-> B", "A -.-> B"),
        ("A<.->B", "A <-.-> B"),
        ("A <..-> B", "A <-..-> B"),
        ("A x.-x B", "A x-.-x B"),
        ("A[a]o..-oB", "A[a] o-..-o B"),
        ("A{a}.- B(b)...- C", "A[a] -.- B[b] -...- C"),
        ("A <.->|t| B", "A <-.->|t| B"),
        ("A\n.-> B", "A -.-> B"),
        ("A\n..-> B\nx.-x C", "A -..-> B x-.-x C"),
        // A name on the next line that starts with an x is no link.
        ("A --> B\nx.y --> C", "A --> B; x.y --> C"),
    ] {
        assert_eq!(draw(short), draw(long), "{short}");
    }
    for (body, error) in [
        ("A[a] . B", "expected a link such as --> at column 6"),
        ("A[a] .. B", "expected a link such as --> at column 6"),
        ("A[a] ..> B", "expected a link such as --> at column 6"),
        ("A[a] .-.- B", "expected a link such as --> at column 6"),
        (
            "A <.- B",
            "the link at column 3 has an arrowhead at its start only",
        ),
        (
            "A.->B",
            "Mermaid reads a . straight after a name as part of it; a link starts after a space",
        ),
        (
            "A[a]:::c.-> B",
            "Mermaid reads a . straight after a name as part of it; a link starts after a space",
        ),
    ] {
        assert_eq!(refused(body), format!("Line 2: {error}"), "{body}");
    }
}
