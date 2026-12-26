// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid text that once took far more work than its size, was refused at a width it fits, or
//! lost part of a label.

use apollinaire_ascii::diagram::{mermaid, mermaid_with_max_width};
use std::time::Instant;

fn draw(source: &str) -> String {
    mermaid(source).unwrap().text()
}

#[test]
fn link_text_is_limited_over_every_link_it_labels() {
    let refusal = "Line 2: a flowchart's link text holds at most 131072 characters, counted for each link it labels";
    let chart = |characters: usize, targets: &str| {
        let text = "x".repeat(characters);
        mermaid(&format!("graph TD\nA -->|{text}| {targets}")).unwrap_err()
    };
    assert_eq!(
        chart(131_072, "B"),
        "The flowchart needs at least 131072 columns; the limit is 512"
    );
    assert_eq!(chart(131_073, "B"), refusal);
    // 2 links draw the text twice, and links on earlier lines count too.
    assert_eq!(
        chart(65_536, "B & C"),
        "The flowchart needs at least 131074 columns; the limit is 512"
    );
    assert_eq!(chart(65_537, "B & C"), refusal);
    let text = "x".repeat(65_537);
    let chained = format!("graph TD\nA -->|{text}| B -->|{text}| C");
    assert_eq!(mermaid(&chained).unwrap_err(), refusal);
    // 4,096 links would hold 5 GiB of this 64 KB text once wrapped.
    let names = |side: &str| {
        let names: Vec<String> = (0..64).map(|n| format!("{side}{n}")).collect();
        names.join(" & ")
    };
    let text = "x y ".repeat(16_000);
    let grid = format!("graph TD\n{} -->|{text}| {}", names("a"), names("b"));
    assert_eq!(mermaid_with_max_width(&grid, 80).unwrap_err(), refusal);
}

#[test]
fn a_megabyte_of_tags_or_front_matter_keys_is_read_in_seconds() {
    let started = Instant::now();
    // Taking each tag off the front moved all the later ones: 22 s.
    let tags = format!("gantt\n  T :{}2026-01-01, 1d", "done,".repeat(190_000));
    assert!(draw(&tags).contains('T'));
    // Each key was compared with every earlier one: 12 s.
    let keys: String = (0..100_000).map(|n| format!("k{n}: 1\n")).collect();
    let chart = format!("---\n{keys}---\ngraph TD\nA");
    assert_eq!(draw(&chart), draw("graph TD\nA"));
    let spent = started.elapsed();
    assert!(spent.as_secs() < 10, "{spent:?}");
    let repeated = format!("---\n{keys}k7: 1\n---\ngraph TD\nA");
    assert_eq!(
        mermaid(&repeated).unwrap_err(),
        "Line 100002: a key repeated in front matter is not YAML"
    );
}

#[test]
fn an_xy_chart_with_more_values_than_rows_is_refused_before_it_is_drawn() {
    let chart = |values: usize| format!("xychart-beta\nbar [{}]", vec!["1"; values].join(","));
    assert_eq!(mermaid(&chart(256)).unwrap().height(), 256);
    assert_eq!(
        mermaid(&chart(257)).unwrap_err(),
        "An XY chart has at most 256 values in a series"
    );
}

#[test]
fn a_diagram_that_fits_a_width_also_fits_every_wider_one() {
    // Text wrapped wider needs too many columns, not too few.
    let messages: String = (0..5)
        .map(|n| format!("P{n}->>P{}: {}\n", n + 1, vec!["word"; 60].join(" ")))
        .collect();
    let sequence = format!("sequenceDiagram\n{messages}");
    // Text wrapped narrower needs too many rows, which wider text puts right.
    let node = |name: char| format!("{name}[\"{}\"]\n", vec!["word"; 750].join(" "));
    let nodes: String = "ABCD".chars().map(node).collect();
    let graph = format!("graph TD\n{nodes}A --> C\nA --> D\nB --> C\nB --> D");
    for source in [sequence, graph] {
        for width in [100, 120, 200, 400, 512] {
            let frame = mermaid_with_max_width(&source, width).unwrap();
            assert!(frame.width() <= width, "{} > {width}", frame.width());
        }
    }
    // 100 messages of 99 characters fit only on a line each.
    let messages = format!("A->>B: {}\n", ["word"; 20].join(" ")).repeat(100);
    let tall = format!("sequenceDiagram\n{messages}");
    assert!(mermaid_with_max_width(&tall, 200).is_ok());
    // One too tall at every width is refused.
    let chain: String = (0..130).map(|n| format!("N{n} --> N{}\n", n + 1)).collect();
    for (source, kind) in [
        (format!("graph TD\n{chain}"), "flowchart"),
        (
            format!("sequenceDiagram\n{}", "A->>B: hi\n".repeat(251)),
            "sequence diagram",
        ),
    ] {
        assert_eq!(
            mermaid_with_max_width(&source, 80).unwrap_err(),
            format!("The {kind} cannot fit within 80 columns")
        );
    }
}

#[test]
fn a_use_case_named_again_keeps_its_label() {
    let labelled = "usecase\nCheckout(\"Place order\") <<main>>\n";
    let shop = "systemBoundary Shop\nCheckout\nend\n";
    let bounded = draw(&format!("{labelled}{shop}"));
    for text in ["<<main>>", "Place order", "[Shop]"] {
        assert!(bounded.contains(text), "{bounded}");
    }
    // Named once more outside a boundary, nothing changes.
    assert_eq!(draw(&format!("{labelled}Checkout")), draw(labelled));
    assert_eq!(draw(&format!("{labelled}{shop}Checkout")), bounded);
    // A stereotype given later is added, or replaces the old one.
    let tagged = draw("usecase\nCheckout(\"Place order\") <<core>>");
    assert_eq!(draw(&format!("{labelled}Checkout <<core>>")), tagged);
    let untagged = "usecase\nCheckout(\"Place order\")\nCheckout <<core>>";
    assert_eq!(draw(untagged), tagged);
    let later = "usecase\nCheckout(\"Place order\")\nCheckout <<main>>\n";
    assert_eq!(draw(&format!("{later}{shop}")), bounded);
    let actor = "usecase\nactor C(\"Big customer\")\n";
    assert_eq!(draw(&format!("{actor}actor C")), draw(actor));
    // A new label still replaces the old one, even when it is the name itself.
    for label in ["Pay", "Checkout"] {
        let renamed = draw(&format!("{labelled}Checkout(\"{label}\")"));
        assert!(renamed.contains(label) && !renamed.contains("Place order"));
    }
}

#[test]
fn packet_fields_that_share_a_bit_are_refused() {
    let packet = |fields: &str| mermaid(&format!("packet\n{fields}"));
    for (fields, ranges) in [
        ("0-7: a\n4-11: b", "0-7 and 4-11"),
        ("0-7: a\n7: b", "0-7 and 7-7"),
        ("8-15: a\n0-8: b", "0-8 and 8-15"),
        ("3: a\n3: b", "3-3 and 3-3"),
    ] {
        assert_eq!(
            packet(fields).unwrap_err(),
            format!("The packet fields at bits {ranges} overlap")
        );
    }
    // Fields may still leave a gap or come in any order.
    assert_eq!(packet("0-7: a\n8: b"), packet("8: b\n0-7: a"));
    assert!(packet("0-7: a\n12-15: b").is_ok());
}

#[test]
fn a_treemap_value_may_follow_a_comma() {
    assert_eq!(
        draw("treemap\n\"Eng\", 60\n\"Ops\": 40"),
        draw("treemap\n\"Eng\": 60\n\"Ops\": 40")
    );
}

#[test]
fn dots_before_a_dotted_links_end_belong_to_the_link() {
    assert_eq!(
        draw("graph LR\nA -. text ..-> B"),
        draw("graph LR\nA -..->|text| B")
    );
    assert_eq!(
        draw("graph LR\nA -. wait... .-> B"),
        draw("graph LR\nA -.->|wait...| B")
    );
    assert_eq!(
        draw("graph LR\nA -. \"wait...\".-> B"),
        draw("graph LR\nA -.->|wait...| B")
    );
}
