// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::*;
use crate::diagram::{mermaid, mermaid_with_max_width};

#[test]
fn draws_aligned_optional_and_repeated_tracks() {
    let ir = r#"railroad-beta
        title Grammar
        accTitle: IR
        accDescr {
        An expression.
        }
        expr = sequence(optional(nonterminal("n")),
            oneOrMore(terminal("0")), zeroOrMore(special("sp"))) ;
    "#;
    let text = mermaid(ir).unwrap().text();
    assert_eq!(
        text.lines().map(str::trim_end).collect::<Vec<_>>(),
        [
            "Grammar",
            "",
            "expr:",
            "     +-------+               +--------+",
            r#"  o--|--[n]--|--|--("0")--|--|--<sp>--|--o"#,
            "                `<------<-'  `<-----<-'",
        ]
    );
    assert_eq!(mermaid_with_max_width(ir, 28).unwrap().width(), 28);
}

#[test]
fn preserves_quoted_delimiters_directives_and_escapes() {
    let src = r#"railroad-beta title "Grammar"
        %% statement
        /* comments
        title Hidden
        accDescr {
        */
        title = terminal('first
        title Last');
        _ab_c ::= terminal("%%\"/*"); %% ignored
    "#;
    let text = railroad(src).unwrap().text();
    for label in ["Grammar", "title:", "first title Last", "_ab_c:", "%%\"/*"] {
        assert!(text.contains(label), "missing {label} in {text}");
    }
    assert!(!text.contains("Hidden"));
}

#[test]
fn rejects_invalid_constructors_and_rules() {
    for bad in [
        "",
        "flowchart LR\n  A-->B",
        "railroad-beta\n",
        "railroad-beta\n  accDescr {\n  open",
        "railroad-beta\n  a = \"unterminated ;",
        "railroad-beta\n  a = \"unfinished\\",
        "railroad-beta\n  a = terminal('x'); /* unfinished",
        "railroad-beta\n  \"not_id\" = terminal('x');",
        "railroad-beta\n  a terminal('x');",
        "railroad-beta\n  a = terminal('x')",
        "railroad-beta\n  a = sequence(terminal('x'),);",
        "railroad-beta\n  a = \"bad\" ;",
        "railroad-beta\n  a = terminal \"x\" ;",
        "railroad-beta\n  a = terminal(1) ;",
        "railroad-beta\n  a = bogus(\"x\") ;",
        "railroad-beta\n  a = terminal(\"x\" ;",
    ] {
        assert!(railroad(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn bounds_constructors_before_layout() {
    let exact = ",".repeat(MAX_TOKENS);
    assert_eq!(tokenize(&exact).unwrap().len(), MAX_TOKENS);
    assert!(tokenize(&format!("{exact},")).is_err());

    let rule = "a = terminal('x');\n";
    let mut src = format!("railroad\n{}", rule.repeat(MAX_RULES));
    assert!(railroad(&src).is_ok());
    src.push_str(rule);
    assert!(railroad(&src).unwrap_err().contains("rules"));

    for name in ["sequence", "optional", "zeroOrMore", "oneOrMore"] {
        let nested = |depth| {
            format!(
                "railroad\na = {}terminal('x'){};",
                format!("{name}(").repeat(depth),
                ")".repeat(depth),
            )
        };
        assert!(railroad(&nested(MAX_DEPTH - 1)).is_ok(), "{name}");
        assert!(
            railroad(&nested(MAX_DEPTH))
                .unwrap_err()
                .contains("nesting"),
            "{name}"
        );
    }

    let list = |n| {
        format!(
            "railroad\na = sequence({});",
            vec!["terminal('x')"; n].join(",")
        )
    };
    assert!(mermaid_with_max_width(&list(MAX_NODES - 1), 40).is_ok());
    assert!(railroad(&list(MAX_NODES)).unwrap_err().contains("elements"));
}

#[test]
fn bounds_constructor_area_before_padding() {
    let seq = "x".repeat(crate::MAX_CELLS - 9);
    // Three labels add 10 cells for brackets and quotes, plus 2 gaps of 2 cells.
    let three = "x".repeat(crate::MAX_CELLS - 14);
    let half = "x".repeat(crate::MAX_CELLS / 2 - 10);
    let fitted = |expr: &str| mermaid_with_max_width(&format!("railroad\na = {expr};"), 40);
    assert!(fitted(&format!("sequence(terminal('{seq}'),nonterminal('a'))")).is_ok());
    assert!(
        fitted(&format!(
            "sequence(terminal('{three}'),nonterminal('a'),nonterminal('b'))"
        ))
        .is_ok()
    );
    assert!(fitted(&format!("optional(terminal('{half}'))")).is_ok());
    for expr in [
        format!("sequence(terminal('{seq}x'),nonterminal('a'))"),
        format!("sequence(terminal('{three}x'),nonterminal('a'),nonterminal('b'))"),
        format!("optional(terminal('{half}x'))"),
        format!("oneOrMore(terminal('{half}x'))"),
        format!("zeroOrMore(terminal('{half}'))"),
        format!("sequence(terminal('{half}'),optional(nonterminal('a')))"),
        format!("sequence(terminal('{half}'),oneOrMore(nonterminal('a')))"),
    ] {
        assert!(fitted(&expr).unwrap_err().contains("area"));
    }
}

#[test]
fn bounds_input_size_in_bytes() {
    let prefix = "railroad\n  a = terminal(\"x\") ;";
    let exact = format!("{prefix}{}", " ".repeat(MAX_INPUT_BYTES - prefix.len()));
    assert!(railroad(&exact).is_ok());
    assert!(
        railroad(&format!("{exact} "))
            .unwrap_err()
            .contains("16 MiB")
    );
}

#[test]
fn keeps_rules_named_after_directives() {
    for (name, separator) in [
        ("title", "   ="),
        ("title", "   ::="),
        ("title", " /* note */ ="),
        ("title", " /* %% */ ="),
        ("title", " /* first\nsecond */ ::="),
        ("title", " %% note\n ="),
        ("accTitle", " ::="),
        ("accDescr", "::="),
    ] {
        let src =
            format!("railroad\n{name}{separator} terminal('x');\nnext = nonterminal('{name}');");
        let chart = railroad(&src).unwrap().text();
        assert!(chart.starts_with(&format!("{name}:")), "{src}");
        assert!(chart.contains("(\"x\")"));
        assert!(chart.contains("next:"));
        assert!(chart.contains(&format!("[{name}]")));
    }
    let src = "railroad title /* %% */ = terminal('x');";
    assert!(railroad(src).unwrap().text().starts_with("title:"));
    let src = "railroad-beta %% comment\ntitle \"Grammar\"\na = terminal('x');";
    assert!(railroad(src).unwrap().text().starts_with("Grammar"));
}

#[test]
fn decodes_labels_after_reading_the_string_delimiters() {
    let src = "railroad\na = sequence(terminal('#quot;#59;'), nonterminal('#65;'));";
    let text = railroad(src).unwrap().text();
    assert!(text.contains("(\"\";\")--[A]"));
    for code in ["#x3B;", "#9999999;", "#10;"] {
        let src = format!("railroad\na = terminal('{code}');");
        assert!(railroad(&src).unwrap_err().contains(code));
    }
    assert!(railroad("railroad\n/* #x3B; */ a = special('C#');").is_ok());
}

#[test]
fn ends_each_outer_track_at_its_own_entry() {
    let src = "railroad\na = optional(oneOrMore(terminal('x')));";
    let nested = railroad(src).unwrap().text();
    assert_eq!(
        nested.lines().last().unwrap().trim_end(),
        "        `<------<-'"
    );
    let src = "railroad\na = oneOrMore(optional(terminal('x')));";
    let nested = railroad(src).unwrap().text();
    assert_eq!(
        nested.lines().nth(1).unwrap().trim_end(),
        "        +---------+"
    );
    let src = "railroad\na = zeroOrMore(zeroOrMore(terminal('x')));";
    let both = railroad(src).unwrap().text();
    assert!(both.contains("|  +---------+  |"));
    assert!(both.contains("|  `<------<-'  |"));
}

#[test]
fn counts_rows_across_wrapped_rules() {
    let wide = "x".repeat(crate::MAX_CELLS / 3 - 10);
    let rule = format!("a = zeroOrMore(terminal('{wide}'));\n");
    let mut input = format!("railroad\n{}", rule.repeat(50));
    input.push_str("b = zeroOrMore(zeroOrMore(terminal('b')));");
    let exact = mermaid_with_max_width(&input, 40).unwrap();
    assert_eq!(exact.height(), crate::MAX_HEIGHT);
    assert_eq!(exact.width(), 40);
    input.push_str("c = terminal('c');");
    assert!(
        mermaid_with_max_width(&input, 40)
            .unwrap_err()
            .contains("row limit")
    );
}
