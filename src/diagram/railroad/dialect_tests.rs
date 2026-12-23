// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::{MAX_DEPTH, railroad};
use crate::diagram::mermaid;

#[test]
fn renders_abnf_and_peg_dialects() {
    let abnf = "\
railroad-abnf-beta
  tok = *2ALPHA 0*2DIGIT 1*3( %x41-5A / my-rule ) ;
";
    let abnf_text = mermaid(abnf).unwrap().text();
    assert!(abnf_text.contains("\"%x41-5A\""));
    assert!(abnf_text.contains("[my-rule]"));
    assert!(abnf_text.contains("<repeat *2>--[ALPHA]"));
    assert!(abnf_text.contains("<repeat 0*2>--[DIGIT]"));
    assert!(abnf_text.contains("<repeat 1*3>"));

    let peg = "\
railroad-peg-beta
  # peg comment
  item <- !\"end\" &\"a\" . / \"#keep\"* ;
";
    let peg_text = mermaid(peg).unwrap().text();
    assert!(peg_text.contains("<any>"));
    assert!(peg_text.contains("\"#keep\""));
}

#[test]
fn reads_comments_and_repeat_counts() {
    let peg = railroad("railroad-peg-beta\na <- 'x' /* # */ 'y' ; # ignored").unwrap();
    assert!(peg.text().contains("(\"x\")--(\"y\")"));
    let abnf = railroad("railroad-abnf-beta\na = *ALPHA 1*DIGIT 0*ab 2cd ;").unwrap();
    assert!(abnf.text().contains("<repeat 2>--[cd]"));
    assert!(abnf.text().contains("[ALPHA]"));
    assert!(abnf.text().contains("[DIGIT]"));
    let group = railroad("railroad-abnf-beta\na = (*ALPHA) ;").unwrap();
    assert!(group.text().contains("[ALPHA]"));
    let text = railroad("railroad-abnf-beta\na = 3DIGIT;").unwrap().text();
    assert!(text.contains("<repeat 3>--[DIGIT]"));
}

#[test]
fn distinguishes_prefix_repetitions() {
    let rule = |spec| {
        railroad(&format!("railroad-abnf-beta\nv = {spec}x;"))
            .unwrap()
            .text()
    };
    assert_eq!(rule("*"), rule("0*"));
    assert!(rule("*").contains("+-------+"));
    assert!(rule("*").contains("<-"));
    assert!(rule("1*").contains("<-"));
    assert!(!rule("1*").contains("+-------+"));
    assert!(rule("3*7").contains("<repeat 3*7>--[x]"));
}

#[test]
fn keeps_the_rule_name_when_peg_comments_precede_assignment() {
    let src = "railroad-peg-beta\ntitle # grammar\n <- name;";
    let text = railroad(src).unwrap().text();
    assert!(text.starts_with("title:"));
    assert!(text.contains("[name]"));
    assert_eq!(
        railroad("railroad-peg-beta\ntitle <- name;")
            .unwrap()
            .text(),
        text
    );
    let src = "railroad-abnf-beta\ntitle #1\nname = [my-rule];";
    let text = railroad(src).unwrap().text();
    assert!(text.starts_with("#1"));
    assert!(text.contains("[my-rule]"));
}

#[test]
fn respects_dialect_specific_tokens() {
    for bad in [
        "railroad-peg-beta\n  a <- [abc];",
        "railroad-peg-beta\n  a <- {abc};",
        "railroad-peg-beta\n  a <- a, b;",
        "railroad-peg-beta\n  a <- a - b;",
        "railroad-abnf-beta\n  a = !b;",
        "railroad-abnf-beta\n  a = b / .;",
        "railroad-abnf-beta\n  a = {b};",
        "railroad-abnf-beta\n  a <- 'x';",
    ] {
        assert!(railroad(bad).is_err(), "{bad:?}");
    }
    let src = format!("railroad-peg-beta\na <- {}x;", "!".repeat(MAX_DEPTH));
    assert!(railroad(&src).unwrap_err().contains("nesting"));
}

#[test]
fn peg_lookahead_and_groups_share_the_parser_depth_limit() {
    // Parentheses count during parsing but disappear from the finished expression.
    let rule = |n| {
        format!(
            "railroad-peg-beta\na <- &{}x{};",
            "(".repeat(n),
            ")".repeat(n)
        )
    };
    assert!(railroad(&rule(MAX_DEPTH - 2)).is_ok());
    assert!(
        railroad(&rule(MAX_DEPTH - 1))
            .unwrap_err()
            .contains("nesting")
    );
}

#[test]
fn abnf_percent_values_only_support_numeric_codes() {
    for code in [
        "%s\"GET\"",
        "%i\"ok\"",
        "%S\"GET\"",
        "%I\"ok\"",
        "%",
        "%x",
        "%b2",
        "%dA",
        "%x5G",
        "%x-AF",
        "%x01-",
        "%d1..2",
        "%b0-1-0",
        "%d1-2.3",
    ] {
        let input = format!("railroad-abnf-beta\nverb = {code};");
        assert!(railroad(&input).unwrap_err().contains("ABNF"));
    }
    for code in ["%b01", "%B01", "%d32.33", "%D10", "%x41-5A", "%X5A"] {
        let input = format!("railroad-abnf-beta\nverb = {code};");
        assert!(
            railroad(&input)
                .unwrap()
                .text()
                .contains(&format!("(\"{code}\")"))
        );
    }
}

#[test]
fn delimits_counted_sequences_and_lookahead() {
    for (header, op) in [
        ("railroad-abnf-beta", "3"),
        ("railroad-peg-beta", "&"),
        ("railroad-peg-beta", "!"),
    ] {
        let src = format!("{header}\na = {op}(x y);");
        assert!(railroad(&src).unwrap().text().contains("[x]--[y]--<end>"));
        let src = format!("{header}\na = {op}x y;");
        assert!(railroad(&src).unwrap().text().contains("[x]--<end>--[y]"));
    }
}
