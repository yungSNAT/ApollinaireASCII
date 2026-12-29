// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::*;
use crate::diagram::graph::MAX_LINKS;
use crate::diagram::{mermaid, mermaid_with_max_width};

#[test]
fn class_and_metadata_suffixes_are_not_relationship_labels() {
    let text = usecase(
        r#"usecase
        A:::team --> B("Pay"):::team
        B --> C("Sign")@{ type: hollow }:::staff : confirm
    "#,
    )
    .unwrap()
    .text();
    assert!(
        text.contains("Pay") && text.contains("Sign") && text.contains("confirm"),
        "{text}"
    );
    for noise in ["team", "staff", "hollow", "::"] {
        assert!(!text.contains(noise), "{text}");
    }
}

#[test]
fn inline_labels_update_forward_references_without_losing_actor_or_boundary() {
    let text = usecase(
        r#"usecase
        A --> B
        systemBoundary Shop
        actor A("Buyer")
        end
        B("Pay invoice") --> A[Customer]
        A --> B
    "#,
    )
    .unwrap()
    .text();
    for expected in ["Pay invoice", "Customer", "<<actor>>", "[Shop]"] {
        assert!(text.contains(expected), "{text}");
    }
    assert!(!text.contains("Buyer"));
    assert!(usecase("usecase\nA --> B\nA --> B(\"\")").is_err());
}

#[test]
fn quoted_names_keep_distinct_identities_and_literal_punctuation() {
    let text = usecase(
        r#"usecase
        "Sign in" --> "Sign-in"
        Signed --> B("Pay: now") : confirm
        A("x:::y <<tag>> @{style}"):::team
        X_1 ..> : extend "Sign in"
        Sign_in --> Signed
    "#,
    )
    .unwrap()
    .text();
    for label in [
        "Sign in",
        "Signed",
        "Pay: now",
        "confirm",
        "x:::y <<tag>> @{style}",
        "<<extend>>",
        "X_1",
    ] {
        assert_eq!(text.matches(label).count(), 1, "{text}");
    }
    // Mermaid takes "Sign in", "Sign-in" and Sign_in as 1 name and keeps the first text.
    assert!(
        !text.contains("Sign-in") && !text.contains("Sign_in"),
        "{text}"
    );
    let left = r#""a \" --> b""#;
    assert_eq!(node_label(1, left).unwrap(), [r#"a \" --> b"#]);
    assert_eq!(split_top_level(r#"A\--B"#, "--"), Some((r#"A\"#, "B")));
    assert_eq!(
        split_top_level(&format!("{left} --> C"), " --> "),
        Some((left, "C"))
    );
}

#[test]
fn quoted_arrows_and_brackets_do_not_change_the_edge() {
    assert_eq!(
        split_top_level(r#"A(")" -- text) -- B"#, " -- "),
        Some((r#"A(")" -- text)"#, "B"))
    );
    for left in [r#""A --> B""#, r#"A(") --> label")"#, r#"A["("]"#] {
        let stmt = format!("{left} --> C");
        assert_eq!(split_top_level(&stmt, " --> "), Some((left, "C")));
    }
    assert_eq!(
        strip_inline_comment(r#"A("a \" %% b") %% comment"#),
        r#"A("a \" %% b")"#
    );
    assert_eq!(strip_inline_comment("A '50%%' %% gone"), "A '50%%'");
}

#[test]
fn renders_actors_boundaries_use_cases_and_include_edges() {
    let src = "\
usecase-beta
  %% storefront
  direction LR
  Customer --> Browse
  actor Customer(\"Customer\")@{ type: hollow } %% primary actor
  actor Agent(\"Support\") <<Staff>>:::team
  systemBoundary Storefront[\"Online Store\"]@{ type: package }
Browse(\"Browse catalogue\"):::team
Checkout[Place order] <<Core>>
Login(Two--step)
Verify[Multi--factor]
  end
  \"Reset--password\"
  \"Reset--password\" --> Checkout
  StepA(Start) --> StepB[Finish]
  StepB[Finish] --> StepB : retry
  Customer -- opens --> Checkout
  Checkout ..> : include Browse
  Agent <-- Checkout : assists
  classDef team stroke:#333
  note for Customer \"Main user\"
";
    let frame = mermaid(src).unwrap();
    let text = frame.text();
    assert!(text.contains("<<actor>>"));
    assert!(text.contains("Customer"));
    assert!(!text.contains("primary actor"));
    assert!(!text.contains("@{") && !text.contains("hollow"));
    assert!(!text.contains(":::"));
    assert!(text.contains("<<Staff>>") && text.contains("<<Core>>"));
    assert!(text.contains("[Online Store]"));
    assert!(text.contains("Browse catalogue"));
    assert!(text.contains("Place order"));
    assert!(text.contains("Two--step") && text.contains("Multi--factor"));
    assert_eq!(text.matches("Reset--password").count(), 1);
    assert!(text.contains("Start") && text.contains("Finish") && text.contains("retry"));
    assert!(text.contains("opens"));
    assert!(text.contains("<<include>>"));
    assert!(text.contains("assists"));
}

#[test]
fn supports_usecase_alias_direction_dashes_reverse_and_max_width() {
    let dotted = mermaid_with_max_width(
        "usecase\n  actor User\n  Login(\"Sign in\")\n  User ..> Login : auth",
        26,
    )
    .unwrap();
    let dotted_text = dotted.text();
    assert!(dotted.width() <= 26);
    assert!(dotted_text.contains("Sign in") && dotted_text.contains("auth"));
    assert!(dotted_text.contains(':'));

    let solid =
        usecase("usecase-beta\n  actor User\n  Login(\"Sign in\")\n  User --> Login").unwrap();
    let solid_text = solid.text();
    assert!(!solid_text.contains(':') && !solid_text.contains('.'));
    assert!(solid_text.contains('v'));

    let plain = usecase("usecase-beta\n  A(\"Alpha\")\n  B(\"Beta\")\n  A -- B").unwrap();
    assert!(!plain.text().contains('v'));

    let empty_lbl =
        usecase("usecase-beta\n  A(\"Alpha\")\n  B(\"Beta\")\n  A --> B : \"\"").unwrap();
    let with_lbl = usecase("usecase-beta\n  A(\"Alpha\")\n  B(\"Beta\")\n  A --> B : go").unwrap();
    assert!(empty_lbl.height() < with_lbl.height());

    let lr =
        usecase("usecase-beta\n  direction LR\n  A(\"Alpha\")\n  B(\"Beta\")\n  A --> B").unwrap();
    let td = usecase("usecase-beta\n  A(\"Alpha\")\n  B(\"Beta\")\n  A --> B").unwrap();
    assert!(lr.width() > td.width());

    for op in ["<--", "<|--"] {
        let rev = usecase(&format!(
            "usecase-beta\n  A(\"Alpha\")\n  B(\"Beta\")\n  A {op} B"
        ))
        .unwrap();
        let rev_text = rev.text();
        assert!(rev_text.find("Beta").unwrap() < rev_text.find("Alpha").unwrap());
    }
}

#[test]
fn rejects_invalid_usecase_statements_and_limits() {
    let name = "x".repeat(crate::MAX_WIDTH + 1);
    let src = format!("usecase\nsystemBoundary \"{name}\"\nA\nend");
    assert!(usecase(&src).unwrap_err().contains("boundary label"));
    for bad in [
        "flowchart LR\n  A-->B",
        "usecase-beta\n",
        "usecase-beta\n  end",
        "usecase-beta\n  systemBoundary \"\"",
        "usecase-beta\n  systemBoundary Store\n    A(\"A\")",
        "usecase-beta\n  actor \"\"",
        "usecase-beta\n  \"\"",
        "usecase-beta\n  actor A(\"\")",
        "usecase-beta\n  actor (\"Label\")",
        "usecase-beta\n  not a valid statement",
        "usecase\n  A ..> : bogus B",
        "usecase\n  A ..> : include B extra",
        "usecase\n  A ..> : include \"Pay\" \"now\"",
        "usecase\n  A --> B(\"Pay\") C(\"now\")",
        "usecase\n  A --> \"unclosed",
        "usecase\n  A ..> : extend",
        "usecase\n  A --> B extra(label)",
        "usecase\n  A --> B extra",
        "usecase\n  A --> B-2",
    ] {
        assert!(usecase(bad).is_err(), "{bad:?}");
    }
    let mut many = String::from("usecase-beta\n");
    for i in 0..=MAX_NODES {
        many.push_str(&format!("  U{i}(\"Case {i}\")\n"));
    }
    assert!(usecase(&many).unwrap_err().contains("nodes"));

    let mut links = String::from("usecase-beta\n  A(\"A\")\n  B(\"B\")\n");
    for _ in 0..=MAX_LINKS {
        links.push_str("  A --> B\n");
    }
    assert!(usecase(&links).unwrap_err().contains("links"));
    let loops = format!("usecase\n{}", "A --> A\n".repeat(MAX_LINKS));
    assert!(usecase(&loops).is_ok());
    assert!(
        usecase(&format!("{loops}A --> A"))
            .unwrap_err()
            .contains("links")
    );
}
