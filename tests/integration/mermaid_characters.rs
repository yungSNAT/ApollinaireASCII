// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid text holding characters outside ASCII, which is drawn in ASCII.

use crate::mermaid_support;

use apollinaire_ascii::diagram::{
    mermaid, mermaid_best_effort, mermaid_families, mermaid_with_max_width,
};
use mermaid_support::assert_ascii;

fn draw(source: &str) -> String {
    let frame = mermaid(source).unwrap_or_else(|error| panic!("{source}: {error}"));
    assert_ascii(&frame);
    frame.text()
}

/// A diagram of each type, in the order they are listed, with `$` where text goes.
pub const TYPES: &str = r#"flowchart TD
A["$"] --> B

sequenceDiagram
A->>B: $

stateDiagram-v2
s1: $

classDiagram
A --> B : $

erDiagram
A ||--o{ B : "$"

gantt
dateFormat YYYY-MM-DD
$ :2026-01-01, 9d

pie
"$" : 3

gitGraph
commit id: "$"

timeline
2026 : $

journey
$: 5: Me

mindmap
root(($))

block
A["$"]

architecture-beta
service a(server)[$]

quadrantChart
"$": [0.5, 0.5]

xychart-beta
title "$"
bar [1, 2]

kanban
todo[$]
  a[Task]

treemap-beta
"$": 3

packet-beta
0-31: "$"

treeView-beta
"$"

sankey-beta
$,B,3

---
title: "$"
---
info

radar-beta
title $
axis a, b, c
curve x{1, 2, 3}

requirementDiagram
requirement a {
id: 1
text: "$"
}

ishikawa-beta
$
  Cause

venn-beta
set A["$"]

cynefin-beta
title $
clear
"Item"

wardley-beta
title $
component A [0.5, 0.5]

C4Context
System(s, "$")

usecase-beta
Pay("$")

---
title: "$"
---
eventmodeling
tf 01 ui Cart

swimlane-beta LR
subgraph Store
Ship["$"]
end

agentflow TB
flow review["Review"]
a["$"]@{ shape: task }
end

railroad-beta
title $
expr = terminal("plus") ;

zenuml
title $
Alice->Bob: Hello"#;

#[test]
fn every_type_draws_text_outside_ascii_in_ascii() {
    assert_eq!(TYPES.split("\n\n").count(), mermaid_families().count());
    for ((name, words), source) in mermaid_families().zip(TYPES.split("\n\n")) {
        assert!(words.iter().any(|word| source.contains(word)), "{name}");
        let text = draw(&source.replace('$', "\u{1f680} Caf\u{e9} \u{2265} 3\u{2026}"));
        assert!(text.contains("Cafe >= 3..."), "{name}:\n{text}");
        // It is drawn as the same text in ASCII is.
        assert_eq!(text, draw(&source.replace('$', "Cafe >= 3...")), "{name}");
    }
}

#[test]
fn marks_letters_and_pictures_are_written_in_ascii() {
    for (label, drawn) in [
        // Marks that are Mermaid syntax in ASCII stay text.
        ("\u{201c}a\u{201d} \u{2018}b\u{2019}", "\"a\" 'b'"),
        ("a \u{2014} b \u{2013}\u{2013}\u{2192} c", "a - b ---> c"),
        (
            "\u{2190} \u{2194} \u{21d2} \u{ab}y\u{bb}",
            "<- <-> => <<y>>",
        ),
        ("x\u{2022}y \u{b7} z", "x*y * z"),
        ("\u{2264}3 \u{d7} 4\u{2260}5 \u{b1}1", "<=3 x 4!=5 +/-1"),
        // Accented letters lose the accent, written as 1 character or 2.
        ("\u{c0} \u{f1} \u{17e} \u{1ec7} \u{1ef9}", "A n z e y"),
        (
            "e\u{301}t\u{e9} \u{c6}on stra\u{df}e \u{142}",
            "ete AEon strasse l",
        ),
        ("\u{1ce} \u{1eb} \u{219}", "a o s"),
        // Spaces are spaces, and what is not seen is left out.
        ("a\u{a0}b\u{202f}c", "a b c"),
        ("z\u{200b}e\u{200d}r\u{2060}o", "zero"),
        // A picture goes with 1 space beside it.
        ("\u{1f680} Ship \u{1f4e6} it \u{1f389}", "Ship it"),
        ("a\u{1f680}b", "ab"),
        ("\u{1f680}\u{2705} go", "[ok] go"),
        ("\u{1f3f4}\u{e0067}\u{e007f} Flag", "Flag"),
        ("\u{2699}\u{fe0f} Set up", "Set up"),
        ("\u{1f468}\u{200d}\u{1f4bb} \u{1f44d}\u{1f3fd} Dev", "Dev"),
        // 4 that say something are written.
        ("\u{2705} a \u{274c} b", "[ok] a [no] b"),
        ("\u{26a0}\u{fe0f} c \u{2753}", "[!] c ?"),
        ("\u{2139}\u{fe0f} d \u{2612}", "[i] d [x]"),
        // Codes for them are read too.
        ("#8220;a#8221; #233;", "\"a\" e"),
    ] {
        for source in [
            format!("graph TD\nA[\"{label}\"]"),
            format!("graph TD\nA[{label}]"),
        ] {
            assert!(
                draw(&source).contains(&format!("| {drawn} |")),
                "{source}:\n{}",
                draw(&source)
            );
        }
    }
    // Text in ASCII keeps its spaces.
    assert!(draw("graph TD\nA[\"a  b\"]").contains("| a  b |"));
}

#[test]
fn text_that_differs_only_outside_ascii_names_2_things() {
    // A type that names things by their text cannot draw both.
    for source in [
        "pie\n\"caf\u{e9}\" : 1\n\"cafe\" : 1",
        "sankey-beta\ncaf\u{e9},b,1\ncafe,b,1",
        "gitGraph\ncommit id: \"caf\u{e9}\"\ncommit id: \"cafe\"",
        "%%{init: {'gitGraph': {'mainBranchName': 'caf\u{e9}'}}}%%\ngitGraph\nbranch \"cafe\"",
        "radar-beta\naxis caf\u{e9}, cafe, c\ncurve x{1, 2, 3}",
        "requirementDiagram\nrequirement \"caf\u{e9}\" {\nid: 1\n}\nrequirement \"cafe\" {\nid: 2\n}",
        "venn-beta\nset \"caf\u{e9}\"\nset \"cafe\"",
        "wardley-beta\ncomponent caf\u{e9} [0.5, 0.5]\ncomponent cafe [0.2, 0.2]",
        "C4Context\nSystem(caf\u{e9}, \"A\")\nSystem(cafe, \"B\")",
        // Mermaid's code for the letter is the letter, and a picture is part of a name.
        "pie\n\"caf#233;\" : 1\n\"cafe\" : 1",
        "pie\n\"\u{1f680} cafe\" : 1\n\"cafe\" : 1",
        "pie\n\"\u{1f680} cafe\" : 1\n\"\u{1f389} cafe\" : 1",
        "pie\n\"caf\u{e8}\" : 1\n\"caf\u{e9}\" : 1",
        "pie\n\"cafe\u{301}\" : 1\n\"cafe\" : 1",
        "pie\n\"ca\u{200b}fe\" : 1\n\"cafe\" : 1",
    ] {
        let error = mermaid(source).unwrap_err();
        assert!(
            error.starts_with("Line ") && error.ends_with(" would both be drawn as cafe"),
            "{source}: {error}"
        );
    }
    assert_eq!(
        mermaid("pie\n\"caf\u{e9}\" : 1\n\"cafe\" : 1").unwrap_err(),
        "Line 3: caf\u{e9} and cafe would both be drawn as cafe"
    );
    // A name with other marks, codes or line breaks is another one, as it is written.
    for (first, second) in [("*e*", "#42;e#42;"), ("a<br>b", "a#lt;br#gt;b")] {
        let text = draw(&format!(
            "requirementDiagram\nrequirement \"{first}\" {{\nid: 1\n}}\nrequirement \"{second}\" {{\nid: 2\n}}"
        ));
        assert_eq!(text.matches("<<requirement>>").count(), 2, "{text}");
    }
    let text = draw("requirementDiagram\nrequirement \"\\#9;\" {\nid: 1\n}");
    assert!(text.contains(" &#9; "), "{text}");
    // A name is what is drawn, with no marks.
    for source in [
        "requirementDiagram\nrequirement \"\\*$*\" {\nid: 1\n}\nrequirement \"*e*\" {\nid: 2\n}",
        "usecase-beta\nactor A(\"`**$**`\")\nactor B(\"**e**\")",
    ] {
        let text = draw(&source.replace('$', "\u{e9}"));
        assert_eq!(text, draw(&source.replace('$', "e")), "{source}");
    }
    // Written alike, they are 1 name, as in ASCII.
    let source = "sankey-beta\ncaf\u{e9},b,1\nb,c,1\ncaf\u{e9},c,1";
    assert_eq!(draw(source), draw(&source.replace('\u{e9}', "e")));
    // Other types tell things apart by a name of their own, or draw each where it is.
    for source in [
        "graph TD\nA[caf\u{e9}] --> B[cafe]",
        "block\ncaf\u{e9} --> cafe",
        "timeline\nsection caf\u{e9}\n2001 : x\nsection cafe\n2002 : y",
    ] {
        let text = draw(source);
        assert_eq!(text.matches("cafe").count(), 2, "{source}:\n{text}");
    }
    // An accent makes no keyword: this title is not Mermaid's `end`.
    let text = draw("graph TD\nsubgraph \u{e9}nd\nA --> B\nend");
    assert!(text.contains("end"), "{text}");
    let text = draw("graph TD\nsubgraph 1. Pr\u{e9}paration\nA --> B\nend");
    assert!(text.contains("1. Preparation"), "{text}");
}

#[test]
fn what_a_character_is_drawn_as_is_not_syntax() {
    // `(c)` makes no method of a field, and `<<` no stereotype.
    for (member, neutral) in [("+owner \u{a9}", "+owner (c)"), ("\u{ab}a\u{bb}", "<<a>>")] {
        let text = draw(&format!("classDiagram\nclass A {{\n{member}\n+b: int\n}}"));
        let rows: Vec<_> = text
            .lines()
            .map(|line| line.trim_matches(['|', ' ']))
            .collect();
        assert_eq!(rows[3..5], [neutral, "+b: int"], "{text}");
    }
    // Text no entity code is read in is written in ASCII too.
    let text = draw("classDiagram\nA \"0\u{2026}*\" --> \"1\u{b7}2\" B : has");
    assert!(text.contains("0...*") && text.contains("1*2"), "{text}");
    let text = draw("gantt\naxisFormat %d\u{2013}%m\nA :2026-01-02, 1d");
    assert!(text.contains("02-01"), "{text}");
    let text = draw("block\nd\u{e9}but");
    assert!(text.contains("| debut |"), "{text}");
    let text = draw("eventmodeling\ntf 01 ui A [[Donn\u{e9}es]]");
    assert!(text.contains("data: Donnees"), "{text}");
    // `>>` alone ends no stereotype.
    let text = draw("classDiagram\nclass A {\n+next>>\n+b: int\n}");
    assert!(text.contains("| +next>> |\n| +b: int |"), "{text}");
    // The dots of an ellipsis end no namespace.
    let text = draw("eventmodeling\ntf 01 ui Cart\u{2026}");
    assert!(
        text.contains("Cart...") && !text.contains("Cart:"),
        "{text}"
    );
    let text = draw("eventmodeling\ntf 01 evt Entr\u{e9}e.Cart\u{2026}");
    assert!(text.contains("[Entree: Events]"), "{text}");
    // An apostrophe after an accented letter opens no quote, so the comment is read past.
    for source in [
        "wardley-beta\ntitle Zo$'s map %% note\ncomponent A [0.5, 0.5]",
        "zenuml\ntitle Zo$'s map\nA->B: It's Zo$'s\nB->A: ok",
        "architecture-beta\nservice a(server)[Zo$'s list] %% note",
    ] {
        let plain = draw(&source.replace('$', "e"));
        assert!(
            plain.contains("Zoe's") && !plain.contains("note"),
            "{plain}"
        );
        for accented in ["\u{e9}", "e\u{301}"] {
            assert_eq!(draw(&source.replace('$', accented)), plain, "{source}");
        }
    }
}

#[test]
fn a_picture_on_its_own_line_leaves_no_line() {
    for source in [
        "graph TD\nA[\"\u{1f464}<br/>User\"]",
        "graph TD\nA[\"User\\n\u{1f464}\"]",
    ] {
        assert_eq!(draw(source), draw("graph TD\nA[User]"), "{source}");
    }
    for (before, after) in [
        ("mindmap\n  a[\"`", "`\"]"),
        ("kanban\n  a[\"`", "`\"]"),
        ("usecase-beta\n  actor A(\"`", "`\")"),
        ("requirementDiagram\nrequirement r {\ntext: \"", "\"\n}"),
        ("block-beta\n  a[\"`", "`\"]"),
        ("graph LR\nA[\"`", "`\"]"),
    ] {
        let source = format!("{before}User<br>**\u{1f464}**{after}");
        let plain = draw(&format!("{before}User{after}"));
        assert_eq!(draw(&source), plain, "{source}");
    }
    for source in [
        "graph TD\nA[\"\u{1f464}\"]",
        "graph TD\nA[\"\u{1f464}<br/>\u{1f680}\"]",
        "graph TD\nA[\"\u{1f464}<br/>\"]",
        "graph TD\nA[\"#32;<br>\u{1f464}\"]",
        "mindmap\n  a[\"&nbsp;<br>**\u{1f464}**\"]",
        "usecase-beta\nactor A(\"`#96; #96;<br>**\u{1f464}**`\")",
        "sequenceDiagram\nA->>B: \u{1f464}",
        "pie\n\"\u{1f464}\" : 1",
        "journey\n\u{301}: 5",
        "graph TD\nA[\"\u{200b}\u{fe0f}\"]",
    ] {
        assert_eq!(
            mermaid(source).unwrap_err(),
            "Line 2: this text has nothing to draw in ASCII",
            "{source}"
        );
    }
}

#[test]
fn a_character_with_no_ascii_form_is_refused_unless_nothing_draws_it() {
    for (source, error) in [
        (
            "graph TD\nA[\u{4e2d}]",
            "Line 2: \u{4e2d} (U+4E2D) cannot be written in ASCII",
        ),
        (
            "pie\r\n\r\"\u{4e2d}\" : 1",
            "Line 3: \u{4e2d} (U+4E2D) cannot be written in ASCII",
        ),
        // A control character in the text is not one of those the parsers are given.
        (
            "graph TD\nA[a\u{1}b]",
            "Line 2: \\u{1} (U+0001) cannot be written in ASCII",
        ),
        (
            "graph TD\nA[a\u{1e}b]",
            "Line 2: \\u{1e} (U+001E) cannot be written in ASCII",
        ),
        (
            "graph TD\nA[a\u{7f}b]",
            "Line 2: \\u{7f} (U+007F) cannot be written in ASCII",
        ),
        (
            "%%{init: {\"x\": \"\u{4e2d}\"}}%%\ngraph TD\nA",
            "Line 1: \u{4e2d} (U+4E2D) cannot be written in ASCII",
        ),
    ] {
        assert_eq!(mermaid(source).unwrap_err(), error, "{source:?}");
    }
    let plain = draw("graph TD\nA --> B");
    for source in [
        "graph TD\n%% \u{4e2d}\u{1f680}\nA --> B",
        "```mermaid\ngraph TD\n  %%\u{4e2d}\nA --> B\n```",
        "---\nname: \u{4e2d}\n---\ngraph TD\nA --> B",
    ] {
        assert_eq!(draw(source), plain, "{source}");
    }
    // What can be drawn before that line still is.
    let part = mermaid_best_effort("graph TD\nA --> B\nB --> C[\u{4e2d}]", None).unwrap();
    assert_eq!(part.frame.text(), plain);
    assert_eq!(part.truncated_from_line, Some(3));
}

#[test]
fn errors_show_the_text_and_its_column_as_given() {
    for (source, error) in [
        (
            "stateDiagram-v2\nUsu\u{e1}rio -> A",
            "Line 2: 'Usu\u{e1}rio -> A' is not a state diagram statement this reads",
        ),
        (
            "graph TD\nsubgraph a \u{2192} b\nA\nend",
            "Line 2: a subgraph's title holding \u{2192} needs double quotes",
        ),
        (
            "graph TD\nsubgraph \u{1f680} b\nA\nend",
            "Line 2: a subgraph's title holding \u{1f680} needs double quotes",
        ),
        (
            "graph TD\nA --> Entit\u{e9}s",
            "Line 2: a node is named with ASCII letters, digits and _; other letters go in its text",
        ),
        (
            "graph TD\n\u{e9} --> A",
            "Line 2: a node is named with ASCII letters, digits and _; other letters go in its text",
        ),
        (
            "sequenceDiagram\nparticipant Usu\u{e1}rio\nUsuario->>B: x",
            "Line 3: Usu\u{e1}rio and Usuario would both be drawn as Usuario",
        ),
        (
            "classDiagram\nclass Cafe\nclass `Caf\u{e9}`",
            "Line 3: Cafe and Caf\u{e9} would both be drawn as Cafe",
        ),
        // The same column as for the text in ASCII, whatever is before it.
        (
            "graph TD\nA[a...b] B",
            "Line 2: expected a link such as --> at column 10",
        ),
        (
            "graph TD\nA[a\u{2026}b\u{1f680}] B",
            "Line 2: expected a link such as --> at column 9",
        ),
        (
            "usecase-beta\nactor User\nUser --> Pai\u{e9}",
            "Line 3: invalid usecase identifier \"Pai\u{e9}\"",
        ),
        (
            "wardley-beta\ncomponent A [0.5, 0.5] (\u{e9})",
            "Line 2: invalid component suffix \"(\u{e9})\"",
        ),
        (
            "graph TD\nA[a\u{200b}b] B",
            "Line 2: expected a link such as --> at column 8",
        ),
        (
            "graph TD\nA[a\u{e9}\u{e9}b] ~~ B",
            "Line 2: expected a link such as --> at column 9",
        ),
    ] {
        assert_eq!(mermaid(source).unwrap_err(), error, "{source}");
    }
}

#[test]
fn a_front_matter_title_is_written_in_ascii() {
    let source = "---\ntitle: \u{1f680} Caf\u{e9} \u{2014} menu\n---\npie\n\"a\" : 1";
    let text = draw(source);
    assert_eq!(text.lines().next().map(str::trim), Some("Cafe - menu"));
    let narrow = mermaid_with_max_width(source, 14).unwrap().text();
    assert!(narrow.starts_with("Cafe - menu"), "{narrow}");
}

#[test]
fn a_greek_diagram_has_short_greek_words_and_symbols() {
    let draw = |text: &str| draw(&format!("graph LR\nA[\"{text}\"] -->|\u{3ae}| B[\u{3b2}]"));
    // `\u{3ae}` is a word beside other words, and a symbol with none in the diagram.
    let text = draw("\u{3a0}\u{3bb}\u{3b7}\u{3c1}\u{3c9}\u{3bc}\u{3ae}<br>\u{3bc}\u{3b5}");
    for word in ["Pliromi", " me ", "-i>", " beta "] {
        assert!(text.contains(word), "{word}:\n{text}");
    }
    // A comment is not drawn, so its words count for nothing.
    // Text that starts with a `#` is drawn, but for front matter's comments.
    let text = self::draw("graph LR\nA[\"x\n#\u{3b1}\u{3b2}\u{3b3}\"] --> B[\u{3bc}\u{3b5}]");
    assert!(text.contains("| me |"), "{text}");
    let yaml = "---\n# \u{3b1}\u{3b2}\u{3b3}\n---\ngraph LR\nA[\u{3bc}\u{3b5}]";
    assert!(self::draw(yaml).contains("muepsilon"));
    let first = "%% \u{3b1}\u{3b2}\u{3b3}\ngraph LR\nA[\u{3bc}\u{3b5}]";
    assert!(self::draw(first).contains("muepsilon"));
    let text = draw("\u{3bc}\u{3b5}\"]\n  %% \u{3b1}\u{3b2}\u{3b3}\nC[\"x");
    for word in ["muepsilon", "-eta>", " beta "] {
        assert!(text.contains(word), "{word}:\n{text}");
    }
}

#[test]
fn a_mark_that_is_no_ascii_one_is_text() {
    let star = |text: &str| text.replace('*', "\u{ff0a}").replace('<', "\u{ff1c}");
    for (source, drawn) in [
        ("mindmap\n  a[*x* y #42;]", "*x* y *"),
        ("kanban\n  a[2*3*4]", "2*3*4"),
        ("block-beta\n  a[\"`*x* y #42;`\"]", "*x* y *"),
        (
            "requirementDiagram\nrequirement r {\ntext: \"2*3*4 #42;\"\n}",
            "text: 2*3*4 *",
        ),
        (
            "requirementDiagram\nrequirement \"*r* #42;\" {\nid: 1\n}",
            "*r* *",
        ),
        ("usecase-beta\n  actor A(\"`*x* y`\")", "*x* y"),
        ("zenuml\n// 2*3*4\nA->B: x", "2*3*4"),
        ("timeline\n  title a<br>b\n  2020 : c<br/>d : e", "a<br>b"),
        ("timeline\n  2020 : c<br/>d : e", "c<br/>d"),
        ("agentflow\n  a[\"x<br>y\"]", "x<br>y"),
    ] {
        let text = draw(&star(source));
        assert!(text.contains(drawn), "{source}:\n{text}");
    }
}

#[test]
fn a_mark_written_as_a_code_is_text_where_mermaid_reads_marks_first() {
    for (source, drawn) in [
        ("mindmap\n  a[\"*b #42;\"]", "*b *"),
        ("mindmap\n  a[\"`**b** #**1**; c`\"]", "b #1; c"),
        ("block-beta\n  a[\"`*b* #42;c#42;`\"]", "b *c*"),
        ("block-beta\n  a[\"`*x<br>y* z`\"]", "*x"),
        ("mindmap\n  a[\"\\&lt; \\#35;\"]", "&lt; &#35;"),
        ("zenuml\n// \\#35; \\#lt; \\&lt;\nA->B: x", "#35; #lt; &lt;"),
        (
            "requirementDiagram\nrequirement r {\ntext: \"**x*<br>y*\"\n}",
            "text: *x y*",
        ),
        (
            "requirementDiagram\nrequirement r {\ntext: \"2*3 #42; 4\"\n}",
            "2*3 * 4",
        ),
        ("usecase-beta\n  actor A(\"`*x* #42;y#42;`\")", "x y"),
        ("agentflow\n  a[\"x<br>y\"]", "| x |"),
        ("timeline\n  2020 : #lt;br#gt;", "<br>"),
    ] {
        let text = draw(source);
        assert!(text.contains(drawn), "{source}:\n{text}");
    }
}

#[test]
fn a_comment_in_another_script_adds_nothing_to_the_input_size() {
    let source = format!("graph LR\nA --> B\n%% {}", "\u{429}".repeat(4 << 20));
    assert_eq!(draw(&source), draw("graph LR\nA --> B"));
    // Nor does leaving a character out make a directive of the lines after it.
    let source = "graph LR\nA --> B\n%%\u{2192}{ x\nB --> C\n%% y }%%\nC --> D";
    assert_eq!(draw(source), draw("graph LR\nA --> B\nB --> C\nC --> D"));
}
