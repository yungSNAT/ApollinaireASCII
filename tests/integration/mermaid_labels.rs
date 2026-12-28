// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid label parsing parity checks: quoted labels, brackets/braces/parentheses inside quoted
//! labels, edge labels, special characters and HTML entities, multi-line `<br>` labels, and
//! whitespace handling.

use crate::mermaid_support;

use apollinaire_ascii::diagram::{
    architecture, block, class_diagram, er_diagram, flowchart, mermaid, mermaid_with_max_width,
    mindmap, sequence, state_diagram, timeline,
};
use mermaid_support::assert_ascii;

fn draw(source: &str) -> String {
    let frame = flowchart(source).unwrap();
    assert_ascii(&frame);
    frame.text()
}

#[test]
fn quoted_flowchart_labels_preserve_brackets_braces_parens_and_delimiters() {
    let cases = [
        ("A[\"arr[0] (x) {y}\"]", "arr[0] (x) {y}"),
        ("A(\"fn(a, b)\")", "fn(a, b)"),
        ("A{\"if {a} [b]\"}", "if {a} [b]"),
        ("A((\"r(1) ((2))\"))", "r(1) ((2))"),
        ("A(((\"d(((3)))\")))", "d(((3)))"),
        ("A([\"st([x])\"])", "st([x])"),
        ("A[[\"sub[[y]]\"]]", "sub[[y]]"),
        ("A[(\"db[(z)]\")]", "db[(z)]"),
        ("A{{\"hex{{w}}\"}}", "hex{{w}}"),
        ("A>\"flag]here\"]", "flag]here"),
        ("A[/\"a /] b\"/]", "a /] b"),
        ("A[\\\"a \\] b\"/]", "a \\] b"),
        ("A[/\"a \\] b\"\\]", "a \\] b"),
        ("A[\\\"a /] b\"\\]", "a /] b"),
        ("A[\"/path/to/file\"]", "/path/to/file"),
        ("A[\"(foo) bar\"]", "(foo) bar"),
        ("A[ \"spaced [quotes]\" ]", "spaced [quotes]"),
        ("A[\"a | b -- c --> d\"]", "a | b -- c --> d"),
    ];
    for (node, expected) in cases {
        let text = draw(&format!("flowchart TD\n  {node} --> B"));
        assert!(
            text.contains(&format!("| {expected} |")),
            "{node} ->\n{text}"
        );
    }

    // Semicolons inside quoted node labels do not split statements.
    let multi = draw("flowchart LR\n  A[\"a; b\"] --> B; C[\"c; d\"] --> D");
    assert!(multi.contains("| a; b +>"), "{multi}");
    assert!(multi.contains("| c; d +>"), "{multi}");

    // Unquoted labels that include quotes inside still parse cleanly.
    let inner_quotes = draw("flowchart TD\n  A[say \"hi\"] --> B");
    assert!(inner_quotes.contains("| say \"hi\" |"), "{inner_quotes}");
}

#[test]
fn quoted_labels_with_delimiters_work_across_other_mermaid_families() {
    // Class diagrams: braces and brackets inside quoted class labels, plus colons inside quoted
    // cardinalities.
    let cls = class_diagram(
        "classDiagram\n  class MapEntry[\"Map {k, v}\"]\n  class Boxed[\"Box {a, b}\"] { +int size }\n  class List[\"List [T] (v2)\"]\n  MapEntry \"0:1\" --> \"1:n\" List : maps\n",
    )
    .unwrap();
    assert_ascii(&cls);
    let cls_text = cls.text();
    assert!(cls_text.contains("Map {k, v}"), "{cls_text}");
    assert!(cls_text.contains("Box {a, b}"), "{cls_text}");
    assert!(cls_text.contains("+int size"), "{cls_text}");
    assert!(cls_text.contains("List [T] (v2)"), "{cls_text}");
    assert!(cls_text.contains("0:1 to 1:n maps"), "{cls_text}");

    // State diagrams: arrows, brackets, braces, colons and semicolons inside quoted descriptions.
    let st = state_diagram(
        "stateDiagram-v2\n  state \"A --> B\" as Flow\n  state \"Wait [1] (2) {3}\" as Wait\n  state \"a; b : c\" as Mixed\n  Flow --> Wait\n  Wait --> Mixed\n",
    )
    .unwrap();
    assert_ascii(&st);
    let st_text = st.text();
    assert!(st_text.contains("| A --> B |"), "{st_text}");
    assert!(st_text.contains("| Wait [1] (2) {3} |"), "{st_text}");
    assert!(st_text.contains("| a; b : c |"), "{st_text}");

    // Mindmap, block, architecture and ER diagrams with brackets/parens/braces inside quotes.
    let mm = mindmap("mindmap\n  root[\"Root [a] (b) {c}\"]\n    leaf(\"Sub (1) [2]\")").unwrap();
    assert_ascii(&mm);
    assert!(mm.text().contains("Root [a] (b) {c}"), "{}", mm.text());
    assert!(mm.text().contains("Sub (1) [2]"), "{}", mm.text());

    let blk = block(
        "block-beta\n  columns 2\n  A[\"Block [1] (2) {3}\"] B[\"Out\"]\n  A -- \"edge [a]\" --> B",
    )
    .unwrap();
    assert_ascii(&blk);
    assert!(blk.text().contains("Block [1] (2) {3}"), "{}", blk.text());
    assert!(blk.text().contains("edge [a]"), "{}", blk.text());

    let arch = architecture(
        "architecture-beta\n  service api[\"API [v2] (prod) {eu}\"]\n  service db[\"DB\"]\n  api:R -[\"req [1]\"]-> L:db",
    )
    .unwrap();
    assert_ascii(&arch);
    assert!(
        arch.text().contains("API [v2] (prod) {eu}"),
        "{}",
        arch.text()
    );
    assert!(arch.text().contains("req [1]"), "{}", arch.text());

    let er = er_diagram("erDiagram\n  CUSTOMER ||--o{ ORDER : \"places (1..n) [active]\"").unwrap();
    assert_ascii(&er);
    assert!(
        er.text().contains("||--o{ places (1..n) [active]"),
        "{}",
        er.text()
    );
}

#[test]
fn flowchart_edge_labels_strip_quotes_and_allow_embedded_delimiters() {
    // Quoted pipe labels strip quotes and match unquoted equivalents.
    assert_eq!(
        draw("flowchart TD\n  A -->|\"yes\"| B"),
        draw("flowchart TD\n  A -->|yes| B")
    );
    assert_eq!(
        draw("flowchart TD\n  A -->| \"yes\" | B"),
        draw("flowchart TD\n  A -->|yes| B")
    );
    // Embedded pipe, brackets, parens, braces, and semicolons inside quoted pipe labels.
    let pipe_bar = draw("flowchart TD\n  A -->|\"a | b\"| B");
    assert!(pipe_bar.contains("a | b"), "{pipe_bar}");
    assert!(!pipe_bar.contains('"'), "{pipe_bar}");

    let pipe_brackets = draw("flowchart TD\n  A -->|\"f(x) [0] {k}\"| B");
    assert!(pipe_brackets.contains("f(x) [0] {k}"), "{pipe_brackets}");

    let pipe_semi = draw("flowchart LR\n  A -->|\"a; b\"| B; C -->|c; d| D");
    assert!(pipe_semi.contains("a; b"), "{pipe_semi}");
    assert!(pipe_semi.contains("c; d"), "{pipe_semi}");

    // Inline edge labels across solid, dotted, thick, open and bidirectional links.
    assert_eq!(
        draw("flowchart TD\n  A -- \"yes\" --> B"),
        draw("flowchart TD\n  A -- yes --> B")
    );
    let inline_dashes = draw("flowchart TD\n  A -- \"a -- b\" --> B");
    assert!(inline_dashes.contains("a -- b"), "{inline_dashes}");
    assert!(!inline_dashes.contains('"'), "{inline_dashes}");

    let inline_dots = draw("flowchart TD\n  A -. \"a .- b\" .-> B");
    assert!(inline_dots.contains("a .- b"), "{inline_dots}");

    let inline_thick = draw("flowchart TD\n  A == \"a == b\" ==> B");
    assert!(inline_thick.contains("a == b"), "{inline_thick}");

    let inline_open = draw("flowchart TD\n  A -- \"open -- link\" --- B");
    assert!(inline_open.contains("open -- link"), "{inline_open}");

    let inline_both = draw("flowchart TD\n  A <-- \"both -- ways\" --> B");
    assert!(inline_both.contains("both -- ways"), "{inline_both}");

    // Refused edge label forms.
    for (source, expected) in [
        (
            "flowchart TD\n  A -->|\"unclosed| B",
            "Line 2: the link text at column 8 is not closed",
        ),
        (
            "flowchart TD\n  A -->|\"a\" extra| B",
            "Line 2: the link text at column 8 is not closed",
        ),
        (
            "flowchart TD\n  A -- \"unclosed --> B",
            "Line 2: the link text at column 5 is not closed",
        ),
        (
            "flowchart TD\n  A -- \"a\" extra --> B",
            "Line 2: the link text at column 5 is not closed",
        ),
        (
            "flowchart TD\n  A -->|\"\"| B",
            "Line 2: link text must hold printable characters and no tab",
        ),
        (
            "flowchart TD\n  A -->|\"   \"| B",
            "Line 2: link text must hold printable characters and no tab",
        ),
        (
            "flowchart TD\n  A -- \"\" --> B",
            "Line 2: link text must hold printable characters and no tab",
        ),
        (
            "flowchart TD\n  A -->|<br>| B",
            "Line 2: link text must hold printable characters and no tab",
        ),
        (
            "flowchart TD\n  A -->|\"\t\"| B",
            "Line 2: link text must hold printable characters and no tab",
        ),
        (
            "flowchart TD\n  A -->|\"a\tb\"| B",
            "Line 2: link text must hold printable characters and no tab",
        ),
        (
            "flowchart TD\n  A -- \"a\tb\" --> B",
            "Line 2: link text must hold printable characters and no tab",
        ),
        (
            "flowchart TD\n  A -->|\"`**bold**`\"| B",
            "Line 2: a Markdown string is read only when each line starts with a letter or ( and holds no Markdown",
        ),
        (
            "flowchart TD\n  A -- \"`**bold**`\" --> B",
            "Line 2: a Markdown string is read only when each line starts with a letter or ( and holds no Markdown",
        ),
        (
            "flowchart TD\n  A -- \"s\" -->|\"t\"| B",
            "Line 2: a link has text twice",
        ),
    ] {
        assert_eq!(flowchart(source).unwrap_err(), expected, "{source:?}");
    }
}

#[test]
fn special_characters_and_entities_decode_consistently_across_labels() {
    // Entities inside quoted node labels, quoted pipe labels, and quoted inline link labels.
    let flow = draw(
        "flowchart LR\n  A[\"say #quot;hi#quot; #amp; #00059; #lsqb;0#rsqb;\"] -->|\"a #verbar; b #lt; c #gt; d\"| B -- \"#lcub;k#rcub; #lpar;1#rpar;\" --> C[C# Issue #1 #; #xyz]",
    );
    assert!(flow.contains("say \"hi\" & ; [0]"), "{flow}");
    assert!(flow.contains("a | b < c > d"), "{flow}");
    assert!(flow.contains("{k} (1)"), "{flow}");
    assert!(flow.contains("C# Issue #1 #; #xyz"), "{flow}");

    // Entity-encoded `<br>` stays literal `<br>` and does not split into multiple lines.
    let literal_br = draw("flowchart TD\n  A[a #lt;br#gt; b] -->|x #60;br/#62; y| B");
    assert!(literal_br.contains("| a <br> b |"), "{literal_br}");
    assert!(literal_br.contains("x <br/> y"), "{literal_br}");

    // Refused entities in quoted edge labels too.
    for (source, expected) in [
        (
            "flowchart TD\n  A -->|\"#x3B;\"| B",
            "Line 2: write #x3B; in decimal; Mermaid draws no hexadecimal code as its character",
        ),
        (
            "flowchart TD\n  A -- \"#55296;\" --> B",
            "Line 2: remove #55296;, which names no character (Mermaid draws U+FFFD)",
        ),
        (
            "flowchart TD\n  A -->|\"#8734;\"| B",
            "Line 2: #8734; is not an entity for a printable ASCII character",
        ),
        (
            "flowchart TD\n  A -- \"#heart;\" --> B",
            "Line 2: #heart; is not an entity for a printable ASCII character",
        ),
    ] {
        assert_eq!(flowchart(source).unwrap_err(), expected, "{source:?}");
    }

    // Sequence diagram participant, message and note entity decoding.
    let seq = sequence(
        "sequenceDiagram\n  participant A as Auth #amp; API\n  A->>B: send #quot;ok#quot; #59; #35;1\n  Note over A,B: #lt;tag#gt;\n",
    )
    .unwrap();
    assert_ascii(&seq);
    assert!(seq.text().contains("Auth & API"), "{}", seq.text());
    assert!(seq.text().contains("send \"ok\" ; #1"), "{}", seq.text());
    assert!(seq.text().contains("<tag>"), "{}", seq.text());
}

#[test]
fn multiline_br_labels_render_across_nodes_edges_and_directions() {
    // Exact TD layout for multi-line `<br>` node and `<br/>` edge labels.
    let td =
        draw("flowchart TD\n  A[Line 1<br>Line 2] -->|top<br/>bottom| B[\"First<br />Second\"]");
    assert_eq!(
        td,
        [
            "+--------+",
            "| Line 1 |",
            "| Line 2 |",
            "+---+----+",
            "    |     ",
            "   top    ",
            "  bottom  ",
            "    v     ",
            "+--------+",
            "| First  |",
            "| Second |",
            "+--------+",
        ]
        .join("\n")
    );

    // Every Mermaid `<\/?br\s*\/?>` variant (case-insensitive) breaks lines in nodes and edges.
    for tag in [
        "<br>", "<BR>", "<bR>", "<br/>", "<BR/>", "<br />", "<Br   />", "</br>", "</BR>", "</br >",
        "</BR/>",
    ] {
        let node_out = draw(&format!("flowchart TD\n  A[one{tag}two]"));
        assert_eq!(
            node_out, "+-----+\n| one |\n| two |\n+-----+",
            "node {tag:?}"
        );
        let edge_out = draw(&format!("flowchart TD\n  A -- \"up{tag}down\" --> B"));
        assert!(
            edge_out.contains("up") && edge_out.contains("down"),
            "edge {tag:?}:\n{edge_out}"
        );
        assert!(!edge_out.contains(tag), "edge leaked {tag:?}:\n{edge_out}");
    }

    // Non-break tags remain literal text.
    for tag in ["<br/ >", "<br//>", "<brx>", "<b>hi</b>", "<tag>"] {
        let out = draw(&format!("flowchart TD\n  A[\"x{tag}y\"]"));
        assert!(out.contains(&format!("| x{tag}y |")), "{tag:?}:\n{out}");
    }

    // LR direction with multi-line node and edge labels, plus blank middle line (`<br><br>`).
    let lr = draw("flowchart LR\n  A[Top<br><br>Bot] -->|\"L1<br/>L2\"| B[End]");
    assert!(lr.contains("| Top |"), "{lr}");
    assert!(lr.contains("|     +-L1>| End |"), "{lr}");
    assert!(lr.contains("| Bot | L2"), "{lr}");

    // Multi-line `<br>` fits within `--max-width`.
    let fitted = mermaid_with_max_width(
        "flowchart LR\n  A[Alpha One<br/>Beta Two] -->|step one<br>step two| B[Gamma Three]",
        18,
    )
    .unwrap();
    assert_ascii(&fitted);
    assert!(fitted.width() <= 18, "width={}", fitted.width());

    // Excessive `<br>` tags are refused before layout.
    let many_node = format!("flowchart TD\n  A[{}]", "x<br>".repeat(300));
    assert_eq!(
        flowchart(&many_node).unwrap_err(),
        "Line 2: the text needs more than 256 rows"
    );
    let many_edge = format!("flowchart TD\n  A -->|{}| B", "x<br>".repeat(300));
    assert_eq!(
        flowchart(&many_edge).unwrap_err(),
        "Line 2: the text needs more than 256 rows"
    );

    // Mindmap and timeline `<br>` parity check.
    let tl = timeline("timeline\n  2026 : First <br/> Second").unwrap();
    assert_ascii(&tl);
    assert!(tl.text().contains("First") && tl.text().contains("Second"));
}

#[test]
fn whitespace_handling_trims_outer_spaces_preserves_inner_spaces_and_refuses_tabs() {
    // Outer spaces in unquoted, quoted, spaced-quote, and around `<br>` are trimmed cleanly.
    let baseline = draw("flowchart TD\n  A[hello] -->|yes| B[world]");
    for variant in [
        "flowchart TD\n  A[  hello  ] -->|  yes  | B[  world  ]",
        "flowchart TD\n  A[\"  hello  \"] -->|\"  yes  \"| B[ \"  world  \" ]",
        "flowchart TD\n  A[  \"hello\"  ] --  \"  yes  \"  --> B[\"world\"  ]",
        "flowchart TD\r\n  A[\"hello\"] -->|\"yes\"| B[\"world\"]\r\n",
        "flowchart TD\r  A[\"hello\"] -->|\"yes\"| B[\"world\"]\r",
    ] {
        assert_eq!(draw(variant), baseline, "{variant:?}");
        assert_eq!(mermaid(variant).unwrap().text(), baseline, "{variant:?}");
    }

    // Spaces around `<br>` trim cleanly per line.
    assert_eq!(
        draw("flowchart TD\n  A[Line 1 <br> Line 2]"),
        draw("flowchart TD\n  A[Line 1<br>Line 2]")
    );

    // Internal multiple spaces are preserved, and explicit `#nbsp;` padding is preserved.
    let inner_spaces = draw("flowchart TD\n  A[\"a   b\"] -->|\"c   d\"| B[\"#nbsp;hi#nbsp;\"]");
    assert!(inner_spaces.contains("| a   b |"), "{inner_spaces}");
    assert!(inner_spaces.contains("c   d"), "{inner_spaces}");
    assert!(inner_spaces.contains("|  hi  |"), "{inner_spaces}");

    // Edge label of `#nbsp;` is visible space (non-empty) and does not panic.
    let nbsp_edge = draw("flowchart TD\n  A -->|#nbsp;| B");
    assert!(nbsp_edge.contains("| A |") && nbsp_edge.contains("| B |"));

    // Empty and whitespace-only node labels render valid boxes without panicking.
    for empty in ["A[]", "A[\"\"]", "A[   ]", "A[\"   \"]", "A[\"\t\"]"] {
        let out = draw(&format!("flowchart TD\n  {empty}"));
        assert_eq!(out, "+--+\n|  |\n+--+", "{empty}");
    }

    // Tabs inside quoted node labels are refused.
    assert_eq!(
        flowchart("flowchart TD\n  A[\"a\tb\"]").unwrap_err(),
        "Line 2: text holds a tab"
    );
}

#[test]
fn flowchart_text_breaks_at_a_written_line_feed() {
    let tagged = "flowchart TD\n  A[\"API<br>Server\"] -->|yes<br>now| B";
    assert_eq!(
        mermaid(&tagged.replace("<br>", "\\n")).unwrap().text(),
        mermaid(tagged).unwrap().text()
    );
}
