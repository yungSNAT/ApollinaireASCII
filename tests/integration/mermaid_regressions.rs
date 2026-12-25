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
