// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! HTML tags in Mermaid text, each left out or drawn as Mermaid 13 does.

use crate::mermaid_characters::TYPES;
use crate::mermaid_support;

use apollinaire_ascii::diagram::{mermaid, mermaid_families};
use mermaid_support::rows;

fn draw(source: &str) -> Vec<String> {
    rows(mermaid(source).unwrap_or_else(|error| panic!("{source}: {error}")))
}

/// The rows of text in a flowchart's only box.
fn label(text: &str) -> Vec<String> {
    let drawn = draw(&format!("graph LR\nA[\"{text}\"]"));
    let rows = drawn[1..drawn.len() - 1].iter();
    rows.map(|row| row.trim_matches('|').trim().to_owned())
        .collect()
}

#[test]
fn every_type_leaves_out_the_tags_mermaid_does() {
    for ((name, _), source) in mermaid_families().zip(TYPES.split("\n\n")) {
        // One type has no text, and its data is tested below.
        if !source.contains('$') {
            continue;
        }
        let with = |text: &str| draw(&source.replace('$', text));
        for tag in ["b", "/i", "BR class=x", "/br", "a href=u"] {
            let tagged = format!("p <{tag}>q r");
            if ["gitgraph", "treeview"].contains(&name)
                || (name == "eventmodeling" && tag == "a href=u")
            {
                let text = with(&tagged).join("\n");
                assert!(text.contains(&tagged), "{name}:\n{text}");
            } else {
                assert_eq!(with(&tagged), with("p q r"), "{name}: {tag}");
            }
        }
    }
}

#[test]
fn tags_are_left_out_as_mermaid_reads_them() {
    for (text, drawn) in [
        ("<b>a</b> <strong>b</strong> <i>c</i> <em>d</em>", "a b c d"),
        (
            "x<sup>2</sup>y<sub>i</sub> <u>e</u> <ins>f</ins>",
            "x2yi e f",
        ),
        ("<s>g</s> <strike>h</strike> <del>i</del>", "g h i"),
        (
            "<B CLASS='x'>a</B > b<i/> c<b/ d> e<b x/>f",
            "a b c<b/ d> ef",
        ),
        ("un <b>closed</i> </u>", "un closed"),
        // Only these are left out.
        (
            "<code>a</code> <img src=x> <big> <bx> <b1>",
            "<code>a</code> <img src=x> <big> <bx> <b1>",
        ),
        (
            "a <b c <b<i> < b> </ b> <//b> <b",
            "a <b c <b < b> </ b> <//b> <b",
        ),
        ("<<b>x</b>> <<<i>i> List<<b>b>", "<x> <<i> List<b>"),
        // The space on 1 side of a tag goes with it.
        ("a <b> b</b> c <i> </i> d", "a b c d"),
        (" <b> a </b> ", "a"),
        ("a<b> b </b>c", "a b c"),
        // No code starts on 1 side of a tag and ends on the other, or makes a tag.
        (
            "&am<b></b>p; #3<b>5; #lt;b#gt; &lt;/b&gt;",
            "&amp; #35; <b> </b>",
        ),
        // An `</a>` closes only an `<a>` before it, and 1 may not open within another.
        ("<a>x</a> <A href='u'>y</A > z</a>", "x y z</a>"),
        ("<a href=u><a href=v>x</a></a>", "<a href=v>x</a>"),
        (
            "<a title='x>y' href=\u{201c}z\u{201d}>q</a> <abbr>",
            "q <abbr>",
        ),
        ("<a title='x<y'>q</a> <a b<c> <a 'x>", "q <a b<c> <a 'x>"),
        ("<ab> <a/> <a", "<ab> <a/> <a"),
    ] {
        assert_eq!(label(text), [drawn], "{text}");
    }
    assert_eq!(
        label("x <a href=u>a<br>b</a> c<br></a>d"),
        ["x a", "b c", "</a>d"]
    );
    assert_eq!(label("a<br><b></b><br>b"), ["a", "", "b"]);
    assert_eq!(label("<b><br>\u{1f680}</b><br>b"), ["", "b"]);
    assert_eq!(label("<i class='fa fa-ban'></i>"), [""]);
    assert_eq!(label("`**<i class='fa fa-ban'></i>**`"), [""]);
}

#[test]
fn markdown_keeps_tags_in_code_and_after_a_backslash() {
    for (text, drawn) in [
        ("**<b>x</b>** a<i>*b*</i> *<u>c</u>*", "x ab c"),
        ("<b title='*x*'>*y*</b> _<i>z</i>_", "y z"),
        ("\\<b>x \\\\<b>y \\*<i>z", "<b>x \\y *z"),
        ("<a href=u><a href=v>x</a>", "<a href=v>x"),
    ] {
        assert_eq!(label(&format!("`{text}`")), [drawn], "{text}");
    }
    let list = label("`- <b>x</b>\n- <i>y</i>\n<b>- z</b>`");
    assert_eq!(list, ["* x", "* y", "- z"]);
    for (text, drawn) in [
        ("x `<b>y</b>` <b>z</b>", "x <b>y</b> z"),
        ("x `` <b>y", "x `` y"),
        ("x ` <b>y", "x ` y"),
        ("\\`<b>x</b>`", "`x`"),
    ] {
        assert_eq!(draw(&format!("mindmap\n  {text}")), [drawn], "{text}");
    }
}

#[test]
fn a_link_stays_open_on_the_next_line_of_its_text() {
    for source in [
        "graph LR\nA[\"$\"]",
        "graph LR\nA[\"`$`\"]",
        "mindmap\n  root[\"$\"]",
        "kanban\n  c1[col]\n    t1[\"$\"]",
        "usecase-beta\nactor A(\"`$`\")",
        "stateDiagram-v2\nnote right of s1\n$\nend note\ns1 --> s2",
        "zenuml\n// $\nA->B: m",
    ] {
        let next = if source.contains("//") { "\n// " } else { "\n" };
        let with = |first: &str, last: &str| {
            draw(&source.replace('$', &format!("{first}{next}{last}"))).join("\n")
        };
        let drawn = with("p <a href=u>q", "r</a> s");
        assert_eq!(drawn, with("p q", "r s"), "{source}");
        // An `<a>` in a link is text.
        assert!(with("<a>p", "<a>q").contains("<a>q"), "{source}");
    }
}

#[test]
fn names_that_only_a_tag_tells_apart_are_drawn_apart() {
    let pie = "pie title <b>a</b>\n\"<b>a</b>\" : 1\n\"<i>a</i>\" : 2\n\"a\" : 5\n\"<b>a</b>\" : 9";
    let pie = draw(pie).join("\n");
    for share in [" 13%", " 25%", " 63%"] {
        assert!(pie.contains(share), "{share}:\n{pie}");
    }
    let sankey = draw("sankey-beta\n<b>a</b>,b,1\n<i>a</i>,<b>a</b>,2\n<i>a</i>,b,4").join("\n");
    for text in ["a (6) ", "a (2) ", "[Stage 2 -> 3]"] {
        assert!(sankey.contains(text), "{text}:\n{sankey}");
    }
    let venn =
        "venn-beta\nset \"<b>a</b>\"\nset \"a\"\nunion \"<b>a</b>\",\"a\"\ntext \"<i>a</i>\"";
    assert!(draw(venn).join("\n").contains("| a & a |"));
    assert_eq!(
        mermaid("venn-beta\nset \"<b>a</b>\"\nset b\nunion \"a\",b").unwrap_err(),
        "Line 4: union references undefined set `a`"
    );
    let wardley = "wardley-beta\ntitle <b>a</b>\ncomponent \"<b>a</b>\" [0.5, 0.5]
component a [0.3, 0.3]\na -> \"<b>a</b>\"\nevolve \"<b>a</b>\" 0.8\nnote \"<i>a</i>\" [0.1, 0.1]
pipeline a {\n  component \"<i>a</i>\" [0.4]\n}";
    let wardley = draw(wardley).join("\n");
    for text in [
        "A: a (0.50, 0.50) -> 0.80",
        "B: a (0.30, 0.30)\n",
        "Pipeline B a: C a",
        "  a -> a",
    ] {
        assert!(wardley.contains(text), "{text}:\n{wardley}");
    }
    let radar =
        "radar-beta\ntitle <b>S</b>\naxis a[\"<i>S</i>\"], b[\"S\"], c\ncurve x[\"S\"]{1,2,3}";
    assert_eq!(draw(radar)[0], "S");
    let journey = "journey\nsection <b>A</b>\nx: 5: Me\nsection A\ny: 5: Me\nsection A\nz: 5: Me";
    assert_eq!(draw(journey).iter().filter(|row| *row == "A").count(), 2);
    // These have names of their own.
    let source = "requirementDiagram\nrequirement a {\ntext: \"<b>x</b>\"\nrisk: low\n}
requirement b {\ntext: \"x\"\n}";
    assert_eq!(draw(source).join("\n").matches("text: x").count(), 2);
    for text in ["<b>x</b>", "<i class='fa'></i> x", "x <b></b> "] {
        let source = format!("C4Context\nPerson(a, \"{text}\")\nPerson(b, \"x\")");
        assert_eq!(draw(&source).join("\n").matches(" x ").count(), 2);
    }
}

#[test]
fn a_journey_whose_names_are_only_tags_is_drawn() {
    for name in ["<b></b>", "<i class='fa'></i>", "<br>"] {
        assert_eq!(
            draw(&format!("journey\n{name}: 5: Me"))[0].trim_start(),
            "[#####] 5 :)  Me"
        );
    }
}

#[test]
fn a_front_matter_title_loses_its_tags_and_breaks() {
    let source = "---\ntitle: <b>Caf\u{e9}</b> <i> menu</i><br>x\n---\npie\n\"a\" : 1";
    assert_eq!(draw(source)[..2], ["Cafe menu", "x"]);
}

#[test]
fn use_cases_read_mermaids_codes_before_tags_and_html_names_after() {
    for (text, drawn) in [
        ("p #lt;b#gt;q &lt;b&gt;r", "p q <b>r"),
        ("`p #lt;b#gt;q *&lt;b&gt;r*`", "p q <b>r"),
        ("`p `<b>q</b>` \\<b>r`", "p <b>q</b> <b>r"),
    ] {
        let rows = draw(&format!("usecase-beta\nactor A(\"{text}\")")).join("\n");
        assert!(rows.contains(&format!("| {drawn} ")), "{text}:\n{rows}");
    }
    assert_eq!(
        mermaid("usecase-beta\nactor A(\"\u{1f680}\")").unwrap_err(),
        "Line 2: this text has nothing to draw in ASCII"
    );
}

#[test]
fn zenuml_text_breaks_at_br_tags() {
    let source = "zenuml
title T<br>U
group \"g<br>h\" {
  A
}
B as \"x<br>y\"
// c <b>*d*</b><br>e
A->B: m<br>n
if(o<br>p) {
  A->B: q
}";
    let drawn = draw(source).join("\n");
    for (upper, lower) in [("T", "U"), ("| x |", "| y |"), ("c d", "e"), ("m", "n")] {
        let column = |text: &str| {
            let row = drawn.lines().position(|row| row.contains(text));
            row.unwrap_or_else(|| panic!("{text}:\n{drawn}"))
        };
        assert_eq!(column(upper) + 1, column(lower), "{upper}:\n{drawn}");
    }
    assert!(
        drawn.contains("g h") && drawn.contains("[alt o p]"),
        "{drawn}"
    );
}

#[test]
fn class_relations_lose_the_tags_in_their_numbers() {
    let drawn = draw("classDiagram\nA \"<b>1</b> #35;\" --> \"0..*<br>x\" B : <i>y</i>").join("\n");
    assert!(drawn.contains("1 # to 0..* x y"), "{drawn}");
}

#[test]
fn a_tag_in_backticks_is_text_in_markdown_alone() {
    let message = draw("sequenceDiagram\nA->>B: `<b>x</b>` y").join("\n");
    assert!(message.contains(" `x` y "), "{message}");
    for (text, drawn) in [
        ("a `<b>x</b>` y", "a <b>x</b> y"),
        ("a ``<b>x</b>`` y", "a `<b>x</b>` y"),
        ("a `` <b>x</b> y", "a `` x y"),
    ] {
        let rows = draw(&format!("mindmap\n  root\n    {text}"));
        assert!(rows[1].ends_with(&format!("- {drawn}")), "{rows:?}");
    }
    // A `\` before anything else is drawn, whatever it is before.
    assert_eq!(label("`\\é<b>x</b> y`"), ["\\ex y"]);
    assert_eq!(label("`<b>x</b> y\\`"), ["x y\\"]);
}

#[test]
fn a_class_keeps_a_stereotype_that_looks_like_a_tag() {
    let drawn =
        draw("classDiagram\nclass A {\n<<b>>\n<<c <i>d</i>>>\n<<e<br>f>>\n+x<b>\n}\n<<i>> B")
            .join("\n");
    for text in ["<<b>>", "<<c d>>", " <<e ", " f>> ", "<<i>>", "| +x"] {
        assert!(drawn.contains(text), "{text}:\n{drawn}");
    }
    assert!(!drawn.contains("+x<"), "{drawn}");
}

#[test]
fn a_gantt_section_breaks_at_a_closing_br_tag_too() {
    let source = "gantt\ndateFormat YYYY-MM-DD\nsection a</br>b</BR />c</br x>d</b>e</ br></p >
x</br>y :2026-01-01, 9d";
    let drawn = draw(source);
    assert!(drawn[0].starts_with("a b cde</ br></p >"), "{drawn:?}");
    assert!(drawn[1].trim_start().starts_with("xy "), "{drawn:?}");
}

#[test]
fn event_data_is_drawn_as_it_is_written() {
    let source = "eventmodeling\ntf 01 ui A { a<br><b>b</b> &lt; #lt; }";
    let drawn = draw(source).join("\n");
    assert!(drawn.contains("a<br><b>b</b> &lt; <"), "{drawn}");
}

#[test]
fn node_data_may_hold_tags() {
    let drawn = draw("graph LR\nA@{ shape: rect, label: \"<b>a</b><br/>b <x>\" }");
    assert_eq!(drawn[1..3], ["|   a   |", "| b <x> |"]);
}

#[test]
fn front_matter_titles_decode_html_entities() {
    let source = "---\ntitle: \"a &lt; b &gt; c &amp; d &quot;e&quot; &mdash; &copy; &bogus; #lt; #35;\"\n---\npie\n\"x\" : 1";
    assert_eq!(
        draw(source)[0],
        "a < b > c & d \"e\" - (c) &bogus; #lt; #35;"
    );
    // Tags are stripped before decoding HTML entities so `&lt;b&gt;` draws literally.
    let entity_tag =
        "---\ntitle: \"&lt;b&gt;x&lt;/b&gt; <b>y</b> &am<b></b>p;\"\n---\npie\n\"x\" : 1";
    assert_eq!(draw(entity_tag)[0], "<b>x</b> y &amp;");
}

#[test]
fn style_tags_inside_dropped_tags_are_not_refused_as_dropped_semicolons() {
    for source in [
        "graph LR\nA[\"<b style='color:#fff;'>hi</b>\"]",
        "graph LR\nA[\"prefix text <b style='color:#fff;'>hi</b>\"]",
        "graph LR\nA[\"`<b style='color:#fff;'>hi</b>`\"]",
        "graph LR\nA@{ label: \"<b style=color:#fff;>hi</b>\" }",
        "graph LR\nA[\"<a>x\"] --> B@{ label: \"<a style=color:#fff;>hi</a>\" }",
        "block-beta\n  a[\"`<b style='color:#35;'>hi</b>`\"]",
        "pie\n\"<b style='color:#fff;'>hi</b>\" : 1",
        "mindmap\n  A[<b style='color:#fff;'>hi</b>]",
        "timeline\n  2026 : <b style='color:#fff;'>hi</b>",
        "timeline\n  2026 : prefix text <b style='color:#fff;'>hi</b>",
        "requirementDiagram\n  requirement a {\n    text: \"<b style='color:#fff;'>hi</b>\"\n  }",
        "usecase-beta\n  actor A(\"<b style='color:#fff;'>hi</b>\")",
        "agentflow TB\n  a[\"<b style='color:#fff;'>hi</b>\"]",
        "agentflow TB\n  a[\"`<b style='color:#fff;'>hi</b>`\"]",
    ] {
        let drawn = draw(source).join("\n");
        assert!(
            drawn.contains("hi") && !drawn.contains("style"),
            "{source}:\n{drawn}"
        );
    }
    // Two pie slices differing only by stripped style tags remain distinct, matching Mermaid 13.0.0.
    let pie_two =
        draw("pie\n\"<b style='color:#fff;'>hi</b>\" : 1\n\"<b style='color:#000;'>hi</b>\" : 1")
            .join("\n");
    assert_eq!(pie_two.matches("50%").count(), 2, "{pie_two}");
    // Dropped semicolons outside stripped tags, inside kept tags or inside Markdown escapes stay refused.
    for refused in [
        "graph LR\nA[\"<b style='color:#fff;'>a;b</b>\"]",
        "graph LR\nA[\"<b style='color:#fff;'>hi</b>\"]; B[ok]",
        "graph LR\nA[\"<x style='color:#fff;'>hi</x>\"]",
        "graph LR\nA[\"`\\<b style='color:#fff;'>hi</b>`\"]",
        "graph LR\nA[\"<a href=u>\n<a style='color:#35;'>hi</a></a>\"]",
        "block-beta\n  a[\"`\\<b style='color:#35;'>hi</b>`\"]",
        "block-beta\n  a[\"`p `<b style='color:#35;'>hi</b>` q`\"]",
        "stateDiagram-v2\n  note right of s1\n    <a href=u>open\n    <a style='color:#35;'>hi</a></a>\n  end note\n  s1 --> s2",
        "agentflow TB\n  a[\"`\\<b style='color:#fff;'>hi</b>`\"]",
        "pie\n\"<b style='color:#fff;'>a;b</b>\" : 1",
        "pie\n\"<x style='color:#fff;'>hi</x>\" : 1",
        "pie\n\"<a href=u><a style='color:#fff;'>hi</a></a>\" : 1",
        "mindmap\n  A[`<b style='color:#fff;'>hi</b>`]",
        "mindmap\n  A[\\<b style='color:#fff;'>hi</b>]",
        "treeView-beta\n  \"<b style='color:#fff;'>hi</b>\"",
    ] {
        assert!(
            mermaid(refused)
                .unwrap_err()
                .contains("style or classDef rewrite drops"),
            "{refused}"
        );
    }
    // Metadata non-label fields stay refused for dropped semicolons even inside tag-shaped text.
    for refused in [
        "graph LR\nA@{ icon: \"<b style=color:#fff;>hi</b>\" }",
        "graph LR\nA@{ label: \"ok\", icon: \"<b style=color:#fff;>hi</b>\" }",
        "graph LR\nA@{ icon: \"<b style=color:#fff;>hi</b>\", label: \"ok\" }",
    ] {
        assert!(
            mermaid(refused)
                .unwrap_err()
                .contains("is on a line holding style or classDef before a #"),
            "{refused}"
        );
    }
    // Non-tag-stripping contexts still refuse `#fff;` inside literal tags.
    for refused in [
        "eventmodeling\n  tf 01 ui A { <b style='color:#fff;'>hi</b> }",
        "gitGraph\n  commit id: \"<b style='color:#fff;'>hi</b>\"",
        "usecase-beta\n  actor A(\"`p `<b x='#fff;'>hi</b>` q`\")",
        "usecase-beta\n  actor A(\"`\\<b x='#fff;'>hi</b>`\")",
        "usecase-beta\n  actor A(\"`p <a href=u>q\n<a x='#fff;'>r</a></a>`\")",
    ] {
        assert!(
            mermaid(refused)
                .unwrap_err()
                .contains("#fff; is not an entity"),
            "{refused}"
        );
    }
    // Plain non-Markdown labels treat backticks as text so tags inside backticks still drop.
    assert!(
        draw("pie\n\"`<b style='color:#fff;'>hi</b>`\" : 1")
            .join("\n")
            .contains("`hi`")
    );
}

#[test]
fn front_matter_titles_keep_links_in_the_types_mermaid_shows_them() {
    let front = "---\ntitle: \"p <a href=u>q</a> <b>r</b> &lt; x\"\n---\n";
    type DirectRender = fn(&str) -> apollinaire_ascii::Result<apollinaire_ascii::Frame>;
    let keep_cases: &[(&str, DirectRender)] = &[
        (
            "flowchart TD\nA --> B",
            apollinaire_ascii::diagram::flowchart,
        ),
        (
            "stateDiagram-v2\ns1 --> s2",
            apollinaire_ascii::diagram::state_diagram,
        ),
        (
            "classDiagram\nA --> B",
            apollinaire_ascii::diagram::class_diagram,
        ),
        (
            "erDiagram\nA ||--o{ B : has",
            apollinaire_ascii::diagram::er_diagram,
        ),
        ("gitGraph\ncommit", apollinaire_ascii::diagram::git_graph),
        ("mindmap\n  root", apollinaire_ascii::diagram::mindmap),
        (
            "requirementDiagram\nrequirement a {\nid: 1\n}",
            apollinaire_ascii::diagram::requirement_diagram,
        ),
        (
            "usecase-beta\nPay(\"A\")",
            apollinaire_ascii::diagram::usecase,
        ),
        (
            "eventmodeling\ntf 01 ui Cart",
            apollinaire_ascii::diagram::eventmodeling,
        ),
        (
            "swimlane-beta LR\nsubgraph Store\nShip\nend",
            apollinaire_ascii::diagram::swimlane,
        ),
        ("agentflow TB\na[A]", apollinaire_ascii::diagram::agentflow),
    ];
    for (body, direct) in keep_cases {
        let source = format!("{front}{body}");
        assert_eq!(draw(&source)[0], "p <a href=u>q</a> r < x", "{body}");
        assert_eq!(
            rows(direct(&source).unwrap())[0],
            "p <a href=u>q</a> r < x",
            "direct: {body}"
        );
    }
    let strip_cases: &[(&str, Option<DirectRender>)] = &[
        (
            "sequenceDiagram\nA->>B: hi",
            Some(apollinaire_ascii::diagram::sequence),
        ),
        (
            "gantt\ndateFormat YYYY-MM-DD\nt :2026-01-01, 9d",
            Some(apollinaire_ascii::diagram::gantt),
        ),
        ("pie\n\"a\" : 3", Some(apollinaire_ascii::diagram::pie)),
        (
            "timeline\n2026 : x",
            Some(apollinaire_ascii::diagram::timeline),
        ),
        ("x%% comment\ntimeline\n2026 : x", None),
        ("timeline#note\n2026 : x", None),
        (
            "journey\na: 5: Me",
            Some(apollinaire_ascii::diagram::journey),
        ),
    ];
    for &(body, direct) in strip_cases {
        let source = format!("{front}{body}");
        assert_eq!(draw(&source)[0], "p q r < x", "{body}");
        if let Some(direct) = direct {
            assert_eq!(
                rows(direct(&source).unwrap())[0],
                "p q r < x",
                "direct: {body}"
            );
        }
    }
}
