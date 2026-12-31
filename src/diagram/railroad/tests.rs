// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::*;
use crate::MAX_INPUT_BYTES;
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
    let narrow = mermaid_with_max_width(ir, 28).unwrap();
    let nt = narrow.text();
    assert!(
        narrow.width() <= 28
            && nt.contains("[n]")
            && nt.contains(r#"("0")"#)
            && nt.contains("<sp>")
    );
}

#[test]
fn stacks_unequal_alternatives_at_their_entry_rows() {
    let ir = r#"railroad
        sign = choice(optional(nonterminal("x")), special("or"), oneOrMore(terminal("0"))) ;
        word = nonterminal("sign") ;
    "#;
    let text = railroad(ir).unwrap().text();
    assert_eq!(
        text.lines().map(str::trim_end).collect::<Vec<_>>(),
        [
            "sign:",
            "        +-------+",
            "  o--+--|--[x]--|----+--o",
            "     |--<or>---------|",
            r#"     `--|--("0")--|--'"#,
            "        `<------<-'",
            "",
            "word:",
            "  o--[sign]--o",
        ]
    );

    let nested = "railroad\na = choice(oneOrMore(nonterminal('n')), optional(nonterminal('m')));";
    let text = railroad(nested).unwrap().text();
    assert!(text.contains("|  `<----<-'  |"));
    assert!(text.contains("|  +-------+  |"));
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
        "railroad-beta\n  a = choice();",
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
    assert_eq!(
        tokenize(Dialect::Ir, &exact, &mut 1).unwrap().len(),
        MAX_TOKENS
    );
    assert!(tokenize(Dialect::Ir, &format!("{exact},"), &mut 1).is_err());

    let rule = "a = terminal('x');\n";
    let mut src = format!("railroad\n{}", rule.repeat(MAX_RULES));
    assert!(railroad(&src).is_ok());
    src.push_str(rule);
    assert!(railroad(&src).unwrap_err().contains("rules"));

    for name in ["sequence", "choice", "optional", "zeroOrMore", "oneOrMore"] {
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
    for expr in [
        format!("sequence(terminal('{seq}'),nonterminal('a'))"),
        format!("sequence(terminal('{three}'),nonterminal('a'),nonterminal('b'))"),
        format!("choice(terminal('{half}'),nonterminal('a'))"),
        format!("optional(terminal('{half}'))"),
    ] {
        assert!(fitted(&expr).unwrap_err().contains("column limit"));
    }
    for expr in [
        format!("sequence(terminal('{seq}x'),nonterminal('a'))"),
        format!("sequence(terminal('{three}x'),nonterminal('a'),nonterminal('b'))"),
        format!("choice(terminal('{half}x'),nonterminal('a'))"),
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
fn fits_each_rule_and_limits_the_total_height() {
    let wide = "x".repeat(20);
    let tail = ",nonterminal('a')".repeat(7);
    let rule = format!("a = choice(terminal('{wide}'){tail});\n");
    let mut input = format!(
        "railroad\n{}b = choice(terminal('b'){});",
        rule.repeat(25),
        ",terminal('b')".repeat(4)
    );
    let exact = mermaid_with_max_width(&input, 40).unwrap();
    assert_eq!(exact.height(), crate::MAX_HEIGHT);
    assert!(exact.width() <= 40 && exact.text().contains(&wide));
    input.push_str("c = terminal('c');");
    assert!(
        mermaid_with_max_width(&input, 40)
            .unwrap_err()
            .contains("row limit")
    );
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
fn renders_ebnf_comments_and_tracks() {
    let ebnf = "\
railroad-ebnf-beta
  title \"Grammar\"
  accTitle: EBNF
  accDescr {
Syntax rules.
  }
  (* iso comment *)
  /* block comment */
  expr ::= ( \"a\\\"/*\"? | \"mid\" | \"z\"+ ) , [ ? any char ? - \"x\" ] , { digit } ; %% note
  digit = \"0\" | \"1\" ;
  sp = \"a\" ? any after ? ;
";
    let frame = mermaid(ebnf).unwrap();
    let text = frame.text();
    assert!(text.contains("Grammar"));
    assert!(text.contains("expr:"));
    assert!(text.contains("(\"a\"/*\")"));
    assert!(text.contains("<any char>"));
    assert!(text.contains("<except>--(\"x\")"));
    assert!(text.contains("<any after>"));
    assert!(text.contains("[digit]"));
    assert!(text.contains("`<-"));

    let narrow = mermaid_with_max_width(ebnf, 28).unwrap();
    let nt = narrow.text();
    let want = "(\"a\"/*\")|(\"mid\")|(\"z\")|<any char>|<except>|(\"x\")|[digit]|<any after>";
    assert!(narrow.width() <= 28 && want.split('|').all(|l| nt.contains(l)));

    let nested = mermaid_with_max_width(
        "railroad\na = optional(sequence(terminal('alpha'), terminal('b')));",
        26,
    )
    .unwrap();
    let nested_text = nested.text();
    assert!(nested.width() <= 26, "{nested_text}");
    assert!(nested_text.contains("|--(\"alpha\")->--|"), "{nested_text}");
    assert!(nested_text.contains(">-(\"b\")"), "{nested_text}");
}

#[test]
fn comments_do_not_merge_tokens_or_consume_quoted_punctuation() {
    let src = "railroad-ebnf-beta title \"Grammar\"\n\
               title = a(* 50%% *)b | '/*'\t? test %%\ntext ? | 'z'+? ;\n\
               item = \"a\" | [\"b\"] | \"c\" ;";
    let text = mermaid(src).unwrap().text();
    for label in [
        "Grammar",
        "title:",
        "[a]--[b]",
        "(\"/*\")",
        "<test %% text>",
        "(\"z\")",
    ] {
        assert!(text.contains(label), "missing {label} in {text}");
    }
    let title = railroad("railroad-ebnf-beta\ntitle (* info *) = 'x';").unwrap();
    assert!(title.text().starts_with("title:"));
}

#[test]
fn does_not_turn_an_ebnf_repetition_count_into_a_rule_name() {
    for rhs in ["3 * \"x\"", "3*digit", "12 * (a | b)"] {
        let src = format!("railroad-ebnf-beta\na = {rhs};");
        assert!(railroad(&src).unwrap_err().contains("Counted EBNF"));
    }
    let text = railroad("railroad-ebnf-beta\na = \"3\"*;").unwrap().text();
    assert!(text.contains("(\"3\")"));
}

#[test]
fn comments_separate_special_sequences_from_postfix_operators() {
    let expected = railroad("railroad-ebnf-beta\na = \"x\" ?any?;")
        .unwrap()
        .text();
    assert!(expected.contains("<any>"));
    for sep in [" (* note *)", "/* note */", " %% note\n"] {
        let src = format!("railroad-ebnf-beta\na = \"x\"{sep}?any?;");
        assert_eq!(railroad(&src).unwrap().text(), expected);
    }
}

#[test]
fn ignores_directives_inside_multiline_comments_and_preserves_literal_lines() {
    let src = "railroad-ebnf-beta\n/*\ntitle Hidden\naccDescr {\n*/\na = 'first\ntitle Last';";
    let text = railroad(src).unwrap().text();
    assert!(!text.contains("Hidden"));
    assert!(text.contains("first title Last"));
}

#[test]
fn repeated_postfix_operators_count_towards_nesting() {
    let prefix = "railroad-ebnf-beta\n  a = \"x\"";
    let exact = format!("{prefix}{};", "?".repeat(MAX_DEPTH - 1));
    assert!(railroad(&exact).is_ok());
    let over = format!("{prefix}{};", "+".repeat(MAX_DEPTH));
    assert!(railroad(&over).unwrap_err().contains("nesting"));
    let half = "?".repeat(MAX_DEPTH / 2);
    let nested = format!("railroad-ebnf-beta\na = (\"x\"{half}){half};");
    assert!(railroad(&nested).unwrap_err().contains("nesting"));
    let sequence = format!(
        "railroad-ebnf-beta\na = b \"x\"{};",
        "?".repeat(MAX_DEPTH - 1)
    );
    assert!(railroad(&sequence).unwrap_err().contains("nesting"));
}

#[test]
fn rejects_invalid_railroad_inputs() {
    for bad in [
        "railroad-ebnf-beta\n",
        "railroad-ebnf-beta\n  accDescr {\n  open",
        "railroad-ebnf-beta\n  a = \"unterminated ;",
        "railroad-ebnf-beta\n  a = \"unfinished\\",
        "railroad-ebnf-beta\n  a = ? unclosed ;",
        "railroad-ebnf-beta\n  \"not_id\" = \"a\" ;",
        "railroad-ebnf-beta\n  a \"no_eq\" ;",
        "railroad-ebnf-beta\n  a = \"x\"",
        "railroad-ebnf-beta\n  a = ;",
        "railroad-ebnf-beta\n  a = @ ;",
        "railroad-ebnf-beta\n  a = , x;",
        "railroad-ebnf-beta\n  a = x ,, y;",
        "railroad-ebnf-beta\n  a = x , ;",
        "railroad-ebnf-beta\n  a = .;",
        "railroad-ebnf-beta\n  a = a / b;",
        "railroad-ebnf-beta\n  a = b ; (* unfinished",
        "railroad-ebnf-beta\n  a = b ; /* unfinished",
        "railroad-ebnf-beta\n  a = - b ;",
        "railroad-ebnf-beta\n  a = (\"x\" ;",
        "railroad-ebnf-beta\n  a = [\"x\" ;",
        "railroad-ebnf-beta\n  a = {\"x\" ;",
        "railroad-ebnf-beta\n  a = ) ;",
    ] {
        assert!(railroad(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn bounds_track_area_before_padding_or_wrapping() {
    let seq = "x".repeat(crate::MAX_CELLS - 9);
    let exact = "x".repeat(crate::MAX_CELLS / 2 - 10);
    for expr in [format!("\"{seq}\" a"), format!("\"{exact}\" | a")] {
        let src = format!("railroad-ebnf-beta\na = {expr} ;");
        assert!(
            mermaid_with_max_width(&src, 40)
                .unwrap_err()
                .contains("column limit")
        );
    }
    for expr in [
        format!("\"{seq}x\" a"),
        format!("\"{exact}x\" | a"),
        format!("[\"{exact}x\"]"),
        format!("\"{exact}x\"+"),
        format!("{{ \"{exact}\" }}"),
        format!("\"{exact}\" [a] [a] [a]"),
    ] {
        let src = format!("railroad-ebnf-beta\na = {expr} ;");
        assert!(
            mermaid_with_max_width(&src, 40)
                .unwrap_err()
                .contains("area")
        );
    }
}

#[test]
fn fits_rules_individually_and_limits_total_rows() {
    let wide = "x".repeat(20);
    let rule = format!("a = \"{wide}\" | a | a | a | a | a | a | a ;\n");
    let mut input = format!("railroad-ebnf-beta\n{}", rule.repeat(25));
    input.push_str("b = b | b | b | b | b ;");
    let exact = mermaid_with_max_width(&input, 40).unwrap();
    assert!(
        exact.height() == crate::MAX_HEIGHT && exact.width() <= 40 && exact.text().contains(&wide)
    );
    input.pop();
    input.push_str(" | b ;");
    assert!(
        mermaid_with_max_width(&input, 40)
            .unwrap_err()
            .contains("row limit")
    );
}

#[test]
fn bounds_grammar_rules_and_recursion() {
    let mut many = String::from("railroad-ebnf-beta\n");
    for i in 0..=MAX_RULES {
        many.push_str(&format!("  r{i} = \"a\" ;\n"));
    }
    assert!(railroad(&many).unwrap_err().contains("rules"));

    for open in ["(", "[", "{"] {
        let src = format!("railroad-ebnf-beta\na = {}x;", open.repeat(MAX_DEPTH));
        assert!(railroad(&src).unwrap_err().contains("nesting"), "{open}");
    }
    let deep = format!(
        "railroad-ebnf-beta\n  a = {}\"x\"{} ;\n",
        "(".repeat(MAX_DEPTH + 2),
        ")".repeat(MAX_DEPTH + 2)
    );
    assert!(railroad(&deep).unwrap_err().contains("nesting"));

    let mut wide = String::from("railroad-ebnf-beta\n  a =");
    for _ in 0..=MAX_NODES {
        wide.push_str(" \"x\"");
    }
    wide.push_str(" ;\n");
    assert!(railroad(&wide).unwrap_err().contains("elements"));
}

#[test]
fn draws_distinct_postfix_operators() {
    let rule = |op| {
        railroad(&format!("railroad-ebnf-beta\nx = a{op};"))
            .unwrap()
            .text()
    };
    assert!(rule('?').contains("+-------+"));
    assert!(!rule('?').contains("<-"));
    assert!(rule('*').contains("+-------+"));
    assert!(rule('*').contains("<-"));
    assert!(!rule('+').contains("+-------+"));
    assert!(rule('+').contains("<-"));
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
    let wide = "x".repeat(20);
    let rule = format!("a = zeroOrMore(terminal('{wide}'));\n");
    let mut input = format!("railroad\n{}", rule.repeat(50));
    input.push_str("b = zeroOrMore(zeroOrMore(terminal('b')));");
    let exact = mermaid_with_max_width(&input, 40).unwrap();
    assert!(
        exact.height() == crate::MAX_HEIGHT && exact.width() <= 40 && exact.text().contains(&wide)
    );
    input.push_str("c = terminal('c');");
    assert!(
        mermaid_with_max_width(&input, 40)
            .unwrap_err()
            .contains("row limit")
    );
}

#[test]
fn reads_special_sequence_entities_without_changing_the_grammar() {
    let src = "railroad-ebnf-beta\na = ? #59; ? , '#124;' ;";
    assert!(railroad(src).unwrap().text().contains("<;>--(\"|\")"));
    let bad = "railroad-ebnf-beta\na = ? #x3B; ? ;";
    assert!(railroad(bad).unwrap_err().contains("#x3B;"));
}

#[test]
fn preserves_titles_and_marks_exception_boundaries() {
    let src = "railroad-beta\ntitle (*draft*) Grammar\na = terminal('x');";
    assert!(
        railroad(src)
            .unwrap()
            .text()
            .starts_with("(*draft*) Grammar")
    );

    for (rhs, expected) in [
        ("a - (b c)", "<match>--[a]--<except>--[b]--[c]--<end>"),
        ("(a - b) c", "<match>--[a]--<except>--[b]--<end>--[c]"),
        ("(a b) - c", "<match>--[a]--[b]--<except>--[c]--<end>"),
        ("a (b - c)", "[a]--<match>--[b]--<except>--[c]--<end>"),
    ] {
        let src = format!("railroad-ebnf-beta\nr = {rhs};");
        assert!(railroad(&src).unwrap().text().contains(expected), "{rhs}");
    }
}
