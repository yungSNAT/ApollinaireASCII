// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::*;
use crate::diagram::graph::MAX_LINKS;
use crate::diagram::{mermaid, mermaid_with_max_width};

#[test]
fn bounds_data_fields_before_copying_them_into_each_frame() {
    use crate::diagram::graph::MAX_COMPARTMENT_ENTRIES;
    let field = "a".repeat(crate::MAX_WIDTH);
    let input = format!("eventmodeling\ntf 01 ui A\ndata Block {{ {field} }}");
    assert!(eventmodeling(&input).is_ok());
    let over = format!("eventmodeling\ntf 01 ui A\ndata Block {{ {field}a }}");
    assert!(eventmodeling(&over).unwrap_err().contains("canvas width"));
    let rows = "id: 1\n".repeat(MAX_COMPARTMENT_ENTRIES);
    let repeated = format!(
        "eventmodeling\ntf 01 ui A [[Block]]\ntf 02 evt B [[Block]]\ndata Block {{\n{rows}}}"
    );
    assert!(
        eventmodeling(&repeated)
            .unwrap_err()
            .contains("referenced fields")
    );
    assert!(
        eventmodeling(&format!("{repeated}\ndata More {{ x }}"))
            .unwrap_err()
            .contains("data fields")
    );
}

#[test]
fn renders_compact_relaxed_namespaced_data_and_explicit_relations() {
    let src = "\
eventmodeling
  %% order flow
  tf\t01\tui\tCartScreen
  timeframe  02  command  Inventory.AddItem { description: string } ->> 01
  tf 03 evt Inventory.ItemAdded [[ItemAdded01]]
  rf 04 rmo CartItems ->> 03 ->> 01
  tf 05 pcr Notifier [[InlineData]]
  tf 06 evt NestedEvt [[Nested]]
  data ItemAdded01
  {
f1: 'tea',
f2: 12.5,
f3: \"a\\\"}\",
f4: ok,
f5: kept
  }
  data InlineData { id: 1 }
  data Nested { head: { a: 1 },
sub: {
  k: 2
}
  }
";
    let frame = mermaid(src).unwrap();
    let text = frame.text();
    assert!(text.contains("[UI/Automation]"));
    assert!(text.contains("<<UI>> #01"));
    assert!(text.contains("CartScreen"));
    assert!(text.contains("[Inventory: Command/Read Model]"));
    assert!(text.contains("<<Command>> #02"));
    assert!(text.contains("description: string"));
    assert!(text.contains("[Inventory: Events]"));
    assert!(text.contains("<<Event>> #03"));
    assert!(text.contains("f1: 'tea'"));
    assert!(text.contains("f4: ok"));
    assert!(text.contains("f5: kept"));
    assert!(text.contains("<<ReadModel>> #04"));
    assert!(text.contains("<<Processor>> #05"));
    assert!(text.contains("id: 1"));
    assert!(text.contains("k: 2"));
    assert!(text.contains("->"));
}

#[test]
fn preserves_nested_fields_and_stops_at_the_outer_closing_brace() {
    let input = r#"eventmodeling
tf 01 ui A [[D]]
tf 02 evt B { data: { tag: "a\"}b" } } ->> 01
tf 03 cmd C [[More]]
data D { item: { id: 1 }}
data More {
  sub: { value: 2 }}
"#;
    let text = eventmodeling(input).unwrap().text();
    assert!(text.contains("item: { id: 1 }"));
    assert!(text.contains(r#"data: { tag: "a\"}b" }"#));
    assert!(text.contains("sub: { value: 2 }"));
}

#[test]
fn handles_reset_frames_self_ref_unresolved_data_and_max_width() {
    let connected = eventmodeling("eventmodeling\n  tf 01 ui A\n  tf 02 cmd B").unwrap();
    let reset = eventmodeling("eventmodeling\n  tf 01 ui A\n  rf 02 cmd B").unwrap();
    let self_ref = eventmodeling("eventmodeling\n  tf 01 ui A\n  tf 02 cmd B ->> 02").unwrap();
    let explicit = eventmodeling("eventmodeling\n  tf 01 ui A\n  rf 02 cmd B ->> 01").unwrap();
    assert_ne!(connected.text(), reset.text());
    assert_eq!(explicit.text(), connected.text());
    let looped = self_ref.text();
    assert!(looped.ends_with("|          B           |\n++---------------------+\n | ^                    \n +-+                    "));

    let src = "\
eventmodeling
  tf 01 ui Screen
  rf 02 evt External [[MissingBlock]]
  tf 03 rmo View ->> 02
";
    let full = eventmodeling(src).unwrap();
    assert!(full.text().contains("data: MissingBlock"));
    let narrow = mermaid_with_max_width(src, 36).unwrap();
    assert!(narrow.width() <= 36);
    assert!(narrow.text().contains("Screen"));
    assert!(narrow.text().contains("View"));
}

#[test]
fn rejects_invalid_eventmodeling_inputs_and_limits() {
    for bad in [
        "flowchart LR\n  A-->B",
        "eventmodeling\n",
        "eventmodeling\n  bogus line",
        "eventmodeling\n  tf",
        "eventmodeling\n  tf 01",
        "eventmodeling\n  tf 01 unknown Foo",
        "eventmodeling\n  tf 01 ui",
        "eventmodeling\n  tf XX ui A",
        "eventmodeling\n  tf 01 ui A B",
        "eventmodeling\n  tf 01 ui A ->> 01 extra",
        "eventmodeling\n  tf 01 ui A [[broken",
        "eventmodeling\n  tf 01 ui A { open",
        "eventmodeling\n  tf 01 ui A { x: 1 } ->> 99 { y: 2 }",
        "eventmodeling\n  tf 01 ui A { item: { id: 1 }",
        "eventmodeling\n  tf 01 ui A { id: 1 }}",
        "eventmodeling\n  tf 01 ui A { id: 1 } ->> 99",
        "eventmodeling\n  tf 01 ui A\n  data D { id: 1 } { x: 2 }",
        "eventmodeling\n  tf 01 ui A\n  data B C { x: 1 }",
        "eventmodeling\n  tf 01 ui A\n  data B { x: 1 }}",
        "eventmodeling\n  tf 01 ui A\n  data B {\n  x: 1 }}",
        "eventmodeling\n  tf 01 ui A\n  tf 01 cmd B",
        "eventmodeling\n  tf 01 ui A ->>",
        "eventmodeling\n  tf 01 ui A ->> 99",
        "eventmodeling\n  data",
        "eventmodeling\n  data {",
        "eventmodeling\n  data Block\n  not_brace",
        "eventmodeling\n  tf 01 ui A\n  data Open {\n  x: 1",
        "eventmodeling\n  tf 01 ui A\n  data Pending",
        "eventmodeling\n  tf 01 ui #x3B;",
        "eventmodeling\n  tf 01 ui A\n  data Broken { #x3B; }",
    ] {
        assert!(eventmodeling(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn enforces_limits_on_frames_and_links() {
    let mut many = String::from("eventmodeling\n");
    for i in 0..=MAX_NODES {
        many.push_str(&format!("  tf {i} ui U{i}\n"));
    }
    assert!(eventmodeling(&many).unwrap_err().contains("frames"));

    let exact = format!("eventmodeling\ntf 01 ui A{}", " ->> 01".repeat(MAX_LINKS));
    assert!(eventmodeling(&exact).is_ok());
    assert!(
        eventmodeling(&format!("{exact}\ntf 02 cmd B"))
            .unwrap_err()
            .contains("links")
    );
    let mut links = String::from("eventmodeling\n  tf 01 ui A\n  tf 02 cmd B");
    for _ in 0..=MAX_LINKS {
        links.push_str(" ->> 01");
    }
    assert!(eventmodeling(&links).unwrap_err().contains("links"));
    let loops = format!(
        "eventmodeling\ntf 01 ui A{}",
        " ->> 01".repeat(MAX_LINKS + 1)
    );
    assert!(eventmodeling(&loops).unwrap_err().contains("links"));
}
