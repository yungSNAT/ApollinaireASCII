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
        // Text on both sides of a mark is not read as one piece.
        (r"use \<br\> here", "use #lt;br#gt; here"),
        ("<*br*> x&am*p*; y", "#lt;br#gt; x#amp;amp; y"),
        ("#**35**; #*1*;", "#35;35; #35;1;"),
        (r"a\\*n*", "a#92;n"),
        (r"$\$x$\$", "$#36;x$#36;"),
        (
            r"\#35; \#lt; \&lt; \# \&",
            "#amp;#35;35; #amp;lt; #amp;lt; # &",
        ),
        // What Mermaid reads as no tag or link is text.
        ("a](b) f(x](y) <b/x> </", "a](b) f(x](y) <b/x> </"),
        ("<//b> <img src=x> <a b", "<//b> <img src=x> <a b"),
        ("x<br/>y<BR />z", "x<br>y<br>z"),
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
    for (written, drawn) in [
        // It is linked to, merged and nested by that id.
        (
            "subgraph \"`_G_`\"\nX\nend\nB --> _G_",
            "subgraph s [G]\nX\nend\nB --> s",
        ),
        (
            "subgraph \"`*G*`\" [T]\nX\nend\nB --> G",
            "subgraph s [T]\nX\nend\nB --> G",
        ),
        (
            "subgraph \"`G `\" [T]\nX\nend\nB --> G",
            "subgraph s [T]\nX\nend\nB --> s",
        ),
        (
            "subgraph \"`*G*`\"\nX\nend\nsubgraph \"`*G*`\"\nY\nend",
            "subgraph s [G]\nX\nend\nsubgraph s [G]\nY\nend",
        ),
        (
            "subgraph subGraph0\nsubgraph \"`*G*`\"\nX\nend\nend",
            "subgraph a [subGraph0]\nsubgraph b [G]\nX\nend\nend",
        ),
    ] {
        assert_eq!(draw(written), draw(drawn), "{written}");
    }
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
    assert_eq!(
        refused("A[\"`[a](b)`\"]"),
        "Line 2: a Markdown string is read only without ]("
    );
    assert_eq!(
        refused("A[\"`x\"]"),
        "Line 2: a Markdown string is text between 2 backticks"
    );
    for title in ["a\tb", "`a\tb`"] {
        assert_eq!(
            refused(&format!("subgraph \"{title}\"\nX\nend")),
            "Line 2: text holds a tab"
        );
    }
    // A code is refused by its name, with a `\` before it or not.
    for code in ["#fff;", "#1a;"] {
        for text in [code.to_string(), format!("\\{code}")] {
            assert_eq!(
                refused(&format!("A[\"`{text}`\"]")),
                format!("Line 2: {code} is not an entity for a printable ASCII character")
            );
        }
    }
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
        ("A[\"`x`\"\n]", "A[x]"),
        ("A -- \"`x`\"\n%% c\n--> B", "A -- x --> B"),
        (r#"A -- "x" (y) --> B"#, r#"A -- "x (y)" --> B"#),
        // In a slanted shape a quote after a space is text.
        (
            r#"A[/ "x"/] --> B[/ "x" y\]"#,
            r##"A[x] --> B["#quot;x#quot; y"]"##,
        ),
        (r#"A[/"x"""/] --> B[\"x"""""/]"#, "A[x] --> B[x]"),
        (r#"A[/"x"""y""""/]"#, r##"A["xy#quot;#quot;#quot;#quot;"]"##),
        ("A[/ \"x\ny\"/]", "A[\"x<br>y\"]"),
        ("A[/x\"y|\nz/]", "A[\"x#quot;y|<br>z\"]"),
        (r#"A[/"x" y|"z"/]"#, r##"A["x y|#quot;z#quot;"]"##),
        (
            r#"A[\ "`*x*`"\] --> B[/"a b"a"" /]"#,
            r##"A["#96;*x*#96;"] --> B["a ba#quot;#quot;"]"##,
        ),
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
        r#"A[/"x""y"/]"#,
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

#[test]
fn input_limit_counts_source_bytes_not_held_characters() {
    // 6 MiB of 2-byte Cyrillic expands to ~18 MiB of held codes, yet is well under 16 MiB raw.
    let cyrillic_6mib = "\u{0430}".repeat(3 * 1024 * 1024);
    let under = format!("graph LR\naccDescr {{\n{cyrillic_6mib}\n}}\nA --> B\n");
    assert!(under.len() < apollinaire_ascii::MAX_INPUT_BYTES);
    assert_eq!(rows(flowchart(&under).unwrap()), draw("A --> B"));

    // Exact 16 MiB containing non-ASCII still encodes and renders cleanly.
    let prefix = "graph LR\nA[Caf\u{e9}]\n";
    let exact = format!(
        "{prefix}{}",
        " ".repeat(apollinaire_ascii::MAX_INPUT_BYTES - prefix.len())
    );
    assert_eq!(exact.len(), apollinaire_ascii::MAX_INPUT_BYTES);
    assert_eq!(rows(flowchart(&exact).unwrap()), draw("A[Cafe]"));

    // Just over 16 MiB raw is refused as oversized even when containing unencodable scripts.
    let over = format!(
        "graph LR\nA[\"{}\"]\n",
        "\u{4e2d}".repeat(apollinaire_ascii::MAX_INPUT_BYTES / 3 + 10)
    );
    assert!(over.len() > apollinaire_ascii::MAX_INPUT_BYTES);
    assert_eq!(
        flowchart(&over).unwrap_err(),
        "The flowchart exceeds the 16 MiB input limit"
    );
}
