// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Composite states (`state Name { ... }`), drawn as Mermaid lays out a composite with no
//! transition across its border: its states laid out on their own, top to bottom unless its
//! own `direction` says otherwise, inside a frame titled with its name.

use apollinaire_ascii::diagram::{mermaid_with_max_width, state_diagram};

/// Checks that `inner`'s rows sit, centred, under a ruled-off title in a box in `outer`, and returns
/// the box's top and bottom rows and its left and right columns.
fn framed(outer: &str, title: &str, inner: &str) -> (usize, usize, usize, usize) {
    let rows: Vec<&str> = outer.lines().collect();
    let body: Vec<&str> = inner.lines().collect();
    let width = body[0].len();
    let inside = title.len().max(width) + 2;
    let rule = format!("+{}+", "-".repeat(inside));
    for (r, row) in rows.iter().enumerate().skip(3) {
        for (c, _) in row.match_indices(body[0]) {
            let Some(left) = c.checked_sub(1 + (inside - width) / 2) else {
                continue;
            };
            let right = left + inside + 1;
            let cut = |i: usize| rows.get(i).and_then(|row| row.get(left..=right));
            let held = body
                .iter()
                .enumerate()
                .all(|(i, line)| cut(r + i) == Some(format!("|{line:^inside$}|").as_str()));
            if held
                && cut(r - 3) == Some(rule.as_str())
                && cut(r - 2) == Some(format!("|{title:^inside$}|").as_str())
                && cut(r - 1) == Some(rule.as_str())
                // A transition leaving the box marks its port on the bottom edge with `+`.
                && cut(r + body.len()).map(|edge| edge.replace('+', "-"))
                    == Some("-".repeat(inside + 2))
            {
                return (r - 3, r + body.len(), left, right);
            }
        }
    }
    panic!("no box titled {title:?} holding\n{inner}\nin\n{outer}");
}

fn drawn(source: &str) -> String {
    state_diagram(source).unwrap().text()
}

#[test]
fn a_composite_state_holds_its_own_states_and_start_and_end_inside_a_titled_box() {
    let outer = drawn(
        "stateDiagram-v2\n  [*] --> First\n  state First {\n    [*] --> second\n    second --> [*]\n  }\n  First --> [*]\n",
    );
    let inner = drawn("stateDiagram-v2\n[*] --> second\nsecond --> [*]");
    let (top, bottom, left, right) = framed(&outer, "First", &inner);
    // `[*]` is local to the composite: 2 start and end states inside and 2 outside.
    assert_eq!(outer.matches("| (*) |").count(), 4, "{outer}");
    // The transitions into and out of the composite meet its box.
    let rows: Vec<&str> = outer.lines().collect();
    assert!(rows[top - 1][left..=right].contains('v'), "{outer}");
    assert!(rows[bottom + 1][left..=right].contains('|'), "{outer}");
}

#[test]
fn a_title_wider_than_the_states_centres_them_and_a_quoted_name_titles_the_box() {
    let outer = drawn(
        "stateDiagram-v2\n  state \"Waiting for the payment provider\" as Pay {\n    A --> B\n  }\n  Pay --> Done\n",
    );
    framed(
        &outer,
        "Waiting for the payment provider",
        &drawn("stateDiagram-v2\nA --> B"),
    );
}

#[test]
fn a_composite_flows_top_to_bottom_unless_its_own_direction_says_otherwise() {
    // Mermaid gives a composite state its own direction, top to bottom by default, whatever
    // the diagram's direction.
    let outer =
        drawn("stateDiagram-v2\n  direction LR\n  state C {\n    A --> B\n  }\n  X --> C\n");
    framed(&outer, "C", &drawn("stateDiagram-v2\nA --> B"));
    let outer =
        drawn("stateDiagram-v2\n  state C {\n    direction LR\n    A --> B\n  }\n  C --> Y\n");
    framed(
        &outer,
        "C",
        &drawn("stateDiagram-v2\ndirection LR\nA --> B"),
    );
}

#[test]
fn composite_states_nest() {
    let outer = drawn(
        "stateDiagram-v2\n  state Outer {\n    [*] --> Inner\n    state Inner {\n      A --> B\n    }\n    Inner --> Done\n  }\n",
    );
    let middle = drawn("stateDiagram-v2\n[*] --> Inner\nstate Inner {\nA --> B\n}\nInner --> Done");
    framed(&outer, "Outer", &middle);
    framed(&outer, "Inner", &drawn("stateDiagram-v2\nA --> B"));
}

#[test]
fn max_width_fits_a_composite_inside_its_border() {
    let body = "direction LR\nAlpha --> Bravo\nBravo --> Charlie\nCharlie --> Delta\n";
    let source = format!("stateDiagram-v2\nstate C {{\n{body}}}\n[*] --> C\n");
    assert!(drawn(&source).lines().next().unwrap().len() > 40);
    let fitted = mermaid_with_max_width(&source, 40).unwrap().text();
    assert!(fitted.lines().all(|row| row.len() <= 40), "{fitted}");
    let inner = mermaid_with_max_width(&format!("stateDiagram-v2\n{body}"), 36)
        .unwrap()
        .text();
    framed(&fitted, "C", &inner);
    assert_eq!(
        mermaid_with_max_width("stateDiagram-v2\nstate C {\nA --> B\n}\n", 8).unwrap_err(),
        "Line 2: composite state C: The state diagram cannot fit within 4 columns"
    );
}

#[test]
fn composite_states_refuse_what_they_cannot_draw_as_mermaid_does() {
    const CROSSING: &str = "transitions across a composite state's border are not supported";
    for (source, expected) in [
        (
            "stateDiagram-v2\n  state C {\n    A --> B\n  }\n  A --> D",
            format!("Line 5: A belongs to composite state C, not the top level; {CROSSING}"),
        ),
        (
            "stateDiagram-v2\n  A --> B\n  state C {\n    A --> D\n  }",
            format!("Line 4: A belongs to the top level, not composite state C; {CROSSING}"),
        ),
        (
            "stateDiagram-v2\n  state C {\n    state D {\n      A\n    }\n    A --> B\n  }",
            format!("Line 6: A belongs to composite state D, not composite state C; {CROSSING}"),
        ),
        (
            "stateDiagram-v2\n  state C {\n    C --> A\n  }",
            format!("Line 3: C belongs to the top level, not composite state C; {CROSSING}"),
        ),
        (
            "stateDiagram-v2\n  state C {\n    A --> B\n    --\n    D --> E\n  }",
            "Line 4: concurrent regions (--) in a composite state are not supported".into(),
        ),
        (
            "stateDiagram-v2\n  A\n  }",
            "Line 3: } closes no composite state".into(),
        ),
        (
            "stateDiagram-v2\n  state C {\n  }",
            "Line 2: composite state C has no states".into(),
        ),
        (
            "stateDiagram-v2\n  state C {\n    A\n  }\n  state C {\n    B\n  }",
            "Line 5: composite state C is already defined".into(),
        ),
        (
            "stateDiagram-v2\n  state C {\n    A\n  }\n  C : busy",
            "Line 5: C is a composite state, which is drawn without descriptions or transitions to itself".into(),
        ),
        (
            "stateDiagram-v2\n  C : busy\n  state C {\n    A\n  }",
            "Line 3: C is a composite state, which is drawn without descriptions or transitions to itself".into(),
        ),
        (
            "stateDiagram-v2\n  state C {\n    A\n  }\n  C --> C",
            "Line 5: C is a composite state, which is drawn without descriptions or transitions to itself".into(),
        ),
        (
            "stateDiagram-v2\n  state C {}",
            "Line 2: a composite state opens with 'state Name {' and closes with '}' on a later line".into(),
        ),
        (
            "stateDiagram-v2\n  state C {\n    state D {\n      A",
            "Line 3: composite state D has no closing }".into(),
        ),
    ] {
        assert_eq!(state_diagram(source).unwrap_err(), expected, "{source:?}");
    }
}
