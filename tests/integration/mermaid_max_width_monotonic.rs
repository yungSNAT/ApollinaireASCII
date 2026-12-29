// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! `--max-width` binary search must stay monotonic when wider limits are requested.

use apollinaire_ascii::diagram::mermaid_with_max_width;

fn repeated_words(count: usize) -> String {
    let mut out = String::with_capacity(count * 5);
    for i in 0..count {
        if i > 0 {
            out.push(' ');
        }
        out.push_str("word");
    }
    out
}

#[test]
fn graph_and_sequence_fit_at_every_wider_max_width() {
    let seq_msg = repeated_words(60);
    let mut sequence = String::from("sequenceDiagram\n");
    for i in 0..5 {
        sequence.push_str(&format!("P{i}->>P{}: {seq_msg}\n", i + 1));
    }

    let node_text = repeated_words(750);
    let mut graph = String::from("graph TD\n");
    for name in ['A', 'B', 'C', 'D'] {
        graph.push_str(&format!("{name}[\"{node_text}\"]\n"));
    }
    graph.push_str("A --> C\nA --> D\nB --> C\nB --> D\n");

    for limit in [100, 120, 200, 400, 512] {
        let seq_frame = mermaid_with_max_width(&sequence, limit)
            .unwrap_or_else(|err| panic!("sequence failed at max-width {limit}: {err}"));
        assert!(seq_frame.width() <= limit);

        let graph_frame = mermaid_with_max_width(&graph, limit)
            .unwrap_or_else(|err| panic!("graph failed at max-width {limit}: {err}"));
        assert!(graph_frame.width() <= limit);
    }
}

#[test]
fn genuinely_overflowing_graph_and_sequence_still_refuse_at_max_width() {
    let mut tall_graph = String::from("graph TD\n");
    for i in 0..130 {
        tall_graph.push_str(&format!("N{i} --> N{}\n", i + 1));
    }
    assert_eq!(
        mermaid_with_max_width(&tall_graph, 80).unwrap_err(),
        "The flowchart cannot fit within 80 columns"
    );

    let tall_sequence = format!("sequenceDiagram\n{}", "A->>B: hi\n".repeat(251));
    assert_eq!(
        mermaid_with_max_width(&tall_sequence, 80).unwrap_err(),
        "The sequence diagram cannot fit within 80 columns"
    );

    let tall_fits = format!(
        "sequenceDiagram\n{}",
        format!("A->>B: {}\n", repeated_words(20)).repeat(100)
    );
    let frame = mermaid_with_max_width(&tall_fits, 200).expect("tall sequence fits at 200");
    assert!(frame.width() <= 200);
}
