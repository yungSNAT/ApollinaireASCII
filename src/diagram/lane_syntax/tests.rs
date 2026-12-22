// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn limits_long_labelled_chains_before_layout() {
    let chain = format!("A{}", " -- yes --> A".repeat(MAX_LINKS));
    assert_eq!(
        parse_edge_chain(1, &chain).unwrap().unwrap().len(),
        MAX_LINKS
    );
    let over = format!("{chain} --> B");
    assert!(parse_edge_chain(1, &over).err().unwrap().contains("links"));
}

#[test]
fn parses_node_shapes_semicolons_and_braces() {
    assert_eq!(
        parse_node_expr(1, "ab[hi]").unwrap(),
        ("ab".to_string(), Some(vec!["hi".to_string()]))
    );
    assert_eq!(
        parse_node_expr(1, "a([hi])").unwrap(),
        ("a".to_string(), Some(vec!["hi".to_string()]))
    );
    assert_eq!(
        parse_node_expr(1, "f>Flag]").unwrap(),
        ("f".to_string(), Some(vec!["Flag".to_string()]))
    );
    assert_eq!(
        parse_node_expr(1, "e[\"\"]").unwrap(),
        ("e".to_string(), Some(vec![String::new()]))
    );
    assert!(parse_node_expr(1, "bad id[x]").is_err());
    assert_eq!(
        split_top_level("A(\"x;y\"); B(a;b); C[\"d\\\";e\"]; D[Don't]", b";"),
        vec!["A(\"x;y\")", " B(a;b)", " C[\"d\\\";e\"]", " D[Don't]"]
    );
    assert_eq!(split_top_level("{a, b}, c", b","), vec!["{a, b}", " c"]);
    let inside = " \"a\\\"}\" user's }";
    assert_eq!(find_data_end(inside, &mut 1), Some(inside.len() - 1));
}

#[test]
fn quoted_text_keeps_class_markers_pipes_and_arrows() {
    let (_, lines) = parse_node_expr(1, r#"B["Done] -> C[Lost"]"#).unwrap();
    assert_eq!(lines.unwrap(), ["Done] -> C[Lost"]);
    let (_, lines) = parse_node_expr(1, "B[Read [id] (or {key})]").unwrap();
    assert_eq!(lines.unwrap(), ["Read [id] (or {key})"]);
    for bad in ["B[Read (id]", "B[Read (id}]", "B[\"missing quote]"] {
        assert!(parse_node_expr(1, bad).is_err());
    }
    let (_, lines) = parse_node_expr(1, r#"A["x:::y"]:::some"#).unwrap();
    assert_eq!(lines.unwrap(), ["x:::y"]);
    let hops = parse_edge_chain(1, r#"A -->|"x|y"| B -- "a --> b" --> C"#)
        .unwrap()
        .unwrap();
    assert_eq!(hops.len(), 2);
    assert_eq!(hops[0].label.as_deref(), Some("x|y"));
    assert_eq!(hops[1].label.as_deref(), Some("a --> b"));
    assert_eq!(hops[1].rhs, "C");
}

#[test]
fn parses_chained_edge_variants() {
    let hops = parse_edge_chain(1, "A[\"a-->b\"] -- Yes --- B[c--d] --> C")
        .unwrap()
        .unwrap();
    assert_eq!(hops.len(), 2);
    assert_eq!(hops[0].lhs, "A[\"a-->b\"]");
    assert_eq!(hops[0].label.as_deref(), Some("Yes"));
    assert!(!hops[0].spec.arrow);
    assert_eq!(hops[1].lhs, "B[c--d]");
    assert_eq!(hops[1].rhs, "C");
    assert!(hops[1].spec.arrow);

    let extra = parse_edge_chain(1, "A -. dot .-> B == hi ==> C <--> D ----> E --o F")
        .unwrap()
        .unwrap();
    assert_eq!(extra.len(), 5);
    assert!(extra[0].spec.dotted);
    assert!(extra[0].spec.arrow);
    assert_eq!(extra[0].label.as_deref(), Some("dot"));
    assert!(extra[1].spec.arrow);
    assert_eq!(extra[1].label.as_deref(), Some("hi"));
    assert!(extra[2].spec.bidir);
    assert!(extra[3].spec.arrow);
    assert!(extra[4].spec.arrow);

    for bad in ["A -- unclosed", "A -->|open B", "--> B", "A -->"] {
        assert!(parse_edge_chain(1, bad).is_err());
    }
    let labelled = parse_edge_chain(1, "a-b == Ready ==> x -. why .- y -->|then| z")
        .unwrap()
        .unwrap();
    assert_eq!(labelled[0].lhs, "a-b");
    assert!(labelled[0].spec.arrow);
    assert_eq!(labelled[0].label.as_deref(), Some("Ready"));
    assert!(labelled[1].spec.dotted && !labelled[1].spec.arrow);
    assert_eq!(labelled[2].label.as_deref(), Some("then"));
}

#[test]
fn enforces_flow_header_size_limit_empty_and_semicolon_forms() {
    let mut stmts = Vec::new();
    let flow = parse_flow_header_lines(
        "swimlane-beta LR; A --> B",
        "swimlane diagram",
        &["swimlane-beta"],
        |_, s| {
            stmts.push(s.to_string());
            Ok(())
        },
    )
    .unwrap();
    assert!(matches!(flow, Flow::Right));
    assert_eq!(stmts, vec!["A --> B"]);

    assert!(
        parse_flow_header_lines("", "swimlane diagram", &["swimlane-beta"], |_, _| Ok(())).is_err()
    );
    let prefix = "swimlane-beta\n  A --> B";
    let exact = format!(
        "{prefix}{}",
        " ".repeat(crate::MAX_INPUT_BYTES - prefix.len())
    );
    assert_eq!(exact.len(), crate::MAX_INPUT_BYTES);
    assert!(
        parse_flow_header_lines(&exact, "swimlane diagram", &["swimlane-beta"], |_, _| {
            Ok(())
        })
        .is_ok()
    );
    let over = format!("{exact} ");
    assert!(
        parse_flow_header_lines(&over, "swimlane diagram", &["swimlane-beta"], |_, _| Ok(()))
            .err()
            .is_some_and(|e| e.contains("16 MiB"))
    );
}
