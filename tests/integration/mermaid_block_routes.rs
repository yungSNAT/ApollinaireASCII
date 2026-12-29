// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Block router endpoint-protection, opposing-arrow and ordering regressions.

use crate::mermaid_support;
use apollinaire_ascii::diagram::{mermaid, mermaid_with_max_width};

fn rows(source: &str) -> Vec<String> {
    mermaid_support::rows(mermaid(source).unwrap_or_else(|error| panic!("{error}: {source}")))
}

fn assert_arrows_clear(chart: &[String], expected_arrows: usize) {
    let drawing = chart.join("\n");
    assert_eq!(
        drawing.matches(['<', '>', '^', 'v']).count(),
        expected_arrows,
        "{drawing}"
    );
    for band in chart.windows(3) {
        for (x, _) in band[1].match_indices(['<', '>']) {
            let wire = |line: &str| line.as_bytes().get(x) == Some(&b'|');
            assert!(!wire(&band[0]) || !wire(&band[2]), "{drawing}");
        }
    }
    for row in chart {
        let bytes = row.as_bytes();
        for (x, _) in row.match_indices(['^', 'v']) {
            let left = x.checked_sub(1).and_then(|i| bytes.get(i)) == Some(&b'-');
            let right = bytes.get(x + 1) == Some(&b'-');
            assert!(!left || !right, "{drawing}");
        }
    }
}

#[test]
fn a_block_arrow_does_not_hide_another_link() {
    let links = [
        r#"Post -- "reads" --> Shop"#,
        r#"Bank -- "writes" --> Till"#,
        r#"Shop -- "pays" --> Till"#,
        r#"Shop -- "asks" --> Bank"#,
        r#"Till -- "ships sends" --> Post"#,
        r#"Bank -- "signs checks" --> Post"#,
        r#"Post -- "writes" --> Till"#,
        r#"Till -- "ships writes" --> Bank"#,
    ];
    for reversed in [false, true] {
        let mut ordered = links;
        if reversed {
            ordered.reverse();
        }
        let source = format!(
            "block\ncolumns 3\nShop Bank Till\nPost\n{}",
            ordered.join("\n")
        );
        let chart = rows(&source);
        assert_arrows_clear(&chart, 8);
        let drawing = chart.join("\n");
        for label in [
            "reads",
            "writes",
            "pays",
            "asks",
            "ships sends",
            "signs checks",
            "ships writes",
        ] {
            assert!(drawing.contains(label), "{label}\n{drawing}");
        }
    }
}

#[test]
fn block_opposing_arrows_and_crossings_stay_unambiguous() {
    let source = "block
columns 2
Alpha Beta
Gamma Delta
Alpha -- \"send\" --> Beta
Beta -- \"reply\" --> Alpha
Alpha -- \"down\" --> Gamma
Gamma -- \"up\" --> Alpha
Alpha -- \"diag1\" --> Delta
Beta -- \"diag2\" --> Gamma";
    let opposing = rows(source);
    assert_arrows_clear(&opposing, 6);
    let drawing = opposing.join("\n");
    for label in ["send", "reply", "down", "up", "diag1", "diag2"] {
        assert!(drawing.contains(label), "{label}\n{drawing}");
    }
    let narrow = mermaid_with_max_width(source, 40).expect("fits within 40 columns");
    assert!(narrow.width() <= 40);
    assert_arrows_clear(&mermaid_support::rows(narrow), 6);
}
