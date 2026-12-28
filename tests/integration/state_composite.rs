// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Composite states (`state Name { ... }`), drawn as Mermaid lays out a composite with no
//! transition across its border: its states laid out on their own, top to bottom unless its
//! own `direction` says otherwise, inside a frame titled with its name.

use apollinaire_ascii::diagram::{mermaid, mermaid_with_max_width, state_diagram};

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
    assert!(rows[bottom + 1][left..=right].contains('v'), "{outer}");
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
fn a_state_named_as_the_id_of_a_star_state_in_the_diagram_is_refused() {
    // Mermaid gives each `[*]` the id `root_start` or `<composite>_start` (`_end` for an end)
    // and keeps the first node of an id, so a state of that name beside that `[*]` is one state.
    for (source, name) in [
        ("stateDiagram-v2\n[*] --> A\nroot_start --> B", "root_start"),
        ("stateDiagram-v2\nB --> [*]\nB --> root_end", "root_end"),
        (
            "stateDiagram-v2\nstate C {\n[*] --> A\n}\nC_start --> D",
            "C_start",
        ),
        (
            "stateDiagram-v2\nstate C {\nA --> [*]\nA --> C_end\n}",
            "C_end",
        ),
        (
            "stateDiagram-v2\nC_end --> D\nstate C {\nA --> [*]\n}",
            "C_end",
        ),
    ] {
        assert_eq!(
            state_diagram(source).unwrap_err(),
            format!(
                "{name} is the id Mermaid gives a [*] state in this diagram, so Mermaid draws {name} and that [*] as one state; name the state another way"
            ),
            "{source}"
        );
    }
}

#[test]
fn a_state_or_composite_named_root_is_refused() {
    // Mermaid draws no node with the id `root`, and names a `[*]` inside a composite `root`
    // `root_start`, the id of the top level's `[*]`.
    let reason = "Mermaid keeps the id root for the diagram itself, so it draws no state named root and gives a [*] inside it the top level's id; name the state another way";
    for (source, line) in [
        ("stateDiagram-v2\nroot --> A", 2),
        ("stateDiagram-v2\nA --> root", 2),
        ("stateDiagram-v2\nroot", 2),
        ("stateDiagram-v2\nroot : waiting", 2),
        ("stateDiagram-v2\nstate \"Root\" as root", 2),
        ("stateDiagram-v2\n[*] --> A\nstate root {\n[*] --> B\n}", 3),
        ("stateDiagram-v2\nstate C {\nroot --> B\n}", 3),
    ] {
        assert_eq!(
            state_diagram(source).unwrap_err(),
            format!("Line {line}: {reason}"),
            "{source}"
        );
    }
    // Only the exact, lower-case id is Mermaid's.
    for source in [
        "stateDiagram-v2\nRoot --> A",
        "stateDiagram-v2\nroots --> A",
        "stateDiagram-v2\nstate rooted {\n[*] --> B\n}",
    ] {
        assert!(state_diagram(source).is_ok(), "{source}");
    }
}

#[test]
fn a_state_named_as_a_star_id_the_diagram_does_not_hold_is_a_state() {
    // With no such `[*]`, Mermaid draws a box, as for any other name.
    for (source, names) in [
        (
            "stateDiagram-v2\nroot_start --> B",
            &["root_start", "B"][..],
        ),
        ("stateDiagram-v2\nB --> root_end", &["root_end"]),
        (
            "stateDiagram-v2\nA --> [*]\nroot_start --> B",
            &["root_start"],
        ),
        (
            "stateDiagram-v2\nstate C {\nA --> B\n}\nC_start --> D\nE --> C_end",
            &["C_start", "C_end"],
        ),
        (
            "stateDiagram-v2\nroot_start --> B\nstate C {\n[*] --> A\nA --> C_end\n}",
            &["root_start", "C_end"],
        ),
        (
            "stateDiagram-v2\njob_start --> job_end\nstate C {\nA --> B\n}\nC_started --> D",
            &["job_start", "job_end", "C_started"],
        ),
    ] {
        let drawn = drawn(source);
        for name in names {
            assert!(drawn.contains(name), "{source}: {drawn}");
        }
    }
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
        "Line 2: composite state C cannot fit within 8 columns"
    );
}

#[test]
fn max_width_leaves_each_composite_the_width_inside_its_parents_borders() {
    // At 40 columns, I (2 deep) gets 32 and O (1 deep) 36: each border takes 4.
    let state = "state \"aaaa bbbb cccc dddd eeee ffff gggg hhhh iiii jjjj\" as A";
    let fitted = mermaid_with_max_width(
        &format!("stateDiagram-v2\nstate O {{\nstate I {{\n{state}\n}}\n}}"),
        40,
    )
    .unwrap()
    .text();
    assert!(fitted.lines().all(|row| row.len() <= 40), "{fitted}");
    let fit = |source: String, width| mermaid_with_max_width(&source, width).unwrap().text();
    framed(&fitted, "I", &fit(format!("stateDiagram-v2\n{state}"), 32));
    framed(
        &fitted,
        "O",
        &fit(format!("stateDiagram-v2\nstate I {{\n{state}\n}}"), 36),
    );
}

#[test]
fn composite_states_nest_at_most_11_deep_as_mermaid_lays_them_out_on_their_own() {
    let nested = |depth: usize| {
        let open: String = (1..=depth).map(|i| format!("state S{i} {{\n")).collect();
        format!(
            "stateDiagram-v2\n{open}direction LR\nA --> B\n{}",
            "}\n".repeat(depth)
        )
    };
    state_diagram(&nested(11)).unwrap();
    assert_eq!(
        state_diagram(&nested(12)).unwrap_err(),
        "Line 13: composite states nest at most 11 deep"
    );
    // A composite past the canvas limit is refused with its own line.
    let chain: String = (0..100).map(|i| format!("S{i} --> S{}\n", i + 1)).collect();
    let refusal = state_diagram(&format!("stateDiagram-v2\nstate C {{\n{chain}}}")).unwrap_err();
    assert!(
        refusal.starts_with("Line 2: composite state C: "),
        "{refusal}"
    );
}

#[test]
fn state_and_transition_limits_count_every_composite() {
    // 2 states in C, C and 1022 more at the top level make 1025.
    let states: String = (0..1022).map(|i| format!("S{i}\n")).collect();
    assert_eq!(
        state_diagram(&format!(
            "stateDiagram-v2\nstate C {{\nA --> B\n}}\n{states}"
        ))
        .unwrap_err(),
        "Line 1026: a state diagram has at most 1024 states and notes"
    );
    let links = "X --> Y\n".repeat(4096);
    assert_eq!(
        state_diagram(&format!(
            "stateDiagram-v2\nstate C {{\nA --> B\n}}\n{links}"
        ))
        .unwrap_err(),
        "Line 4100: a state diagram has at most 4096 transitions"
    );
}

#[test]
fn start_and_end_are_apart_from_states_named_like_them() {
    let outer = drawn("stateDiagram-v2\n  [*] --> __start__\n  __end__ --> [*]");
    assert_eq!(outer.matches("| (*) |").count(), 2, "{outer}");
    assert!(outer.contains("| __start__ |"), "{outer}");
    assert!(outer.contains("| __end__ |"), "{outer}");
}

#[test]
fn composite_states_refuse_what_they_cannot_draw_as_mermaid_does() {
    const CROSSING: &str = "naming a state across a composite state's border is not supported";
    for (source, expected) in [
        (
            "stateDiagram-v2\n  state C {\n    A --> B\n  }\n  A --> D",
            format!("Line 5: A belongs to composite state C, not the top level; {CROSSING}"),
        ),
        (
            "stateDiagram-v2\n  state C {\n    A --> B\n  }\n  A : note",
            format!("Line 5: A belongs to composite state C, not the top level; {CROSSING}"),
        ),
        (
            "stateDiagram-v2\n  state C {\n    __end__ --> B\n  }\n  A --> __end__",
            format!("Line 5: __end__ belongs to composite state C, not the top level; {CROSSING}"),
        ),
        (
            "stateDiagram-v2\n  state C { A --> B }",
            "Line 2: a composite state opens with 'state Name {' and closes with '}' on a later line".into(),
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

/// State diagrams without composite states, each drawn as before composites were read:
/// `(source, --max-width, rows)`.
const UNCHANGED: &[(&str, Option<usize>, &[&str])] = &[
    (
        "\n%% State machine for order lifecycle\nstateDiagram-v2\n  state \"Waiting for review\" as Idle\n  Idle : queued in inbox\n  Idle : awaiting approval\n  Idle :\n  [*] --> Idle\n  Idle --> Active : start\n  Active --> Active : retry\n  Active --> Active : tick\n  Active --> Active\n  Wait --> Wait\n  Wait --> Wait : wake\n  Quiet --> Quiet\n  Active --> Done : finish\n  Done --> [*]\n  state Archived\n  classDef dim fill:#eee\n  class Idle dim\n  style Done stroke:#333\n",
        None,
        &[
            "       +-----+  +------+--+       +-------+--+  +----------+",
            "       | (*) |  | Wait |  | wake  | Quiet |  |  | Archived |",
            "       +--+--+  +------+<-+       +-------+<-+  +----------+",
            "          v                                                 ",
            "+--------------------+                                      ",
            "| Waiting for review |                                      ",
            "+--------------------+                                      ",
            "| queued in inbox    |                                      ",
            "| awaiting approval  |                                      ",
            "+---------+----------+                                      ",
            "          |                                                 ",
            "        start                                               ",
            "          v                                                 ",
            "      +--------+--+                                         ",
            "      | Active |  | retry, tick                             ",
            "      +---+----+<-+                                         ",
            "          |                                                 ",
            "        finish                                              ",
            "          v                                                 ",
            "       +------+                                             ",
            "       | Done |                                             ",
            "       +--+---+                                             ",
            "          v                                                 ",
            "       +-----+                                              ",
            "       | (*) |                                              ",
            "       +-----+                                              ",
        ],
    ),
    (
        "stateDiagram; direction LR\n  [*] --> Ready\n  Ready --> Ready : poll\n  Idle --> Idle\n  Ready --> [*]\n  Standalone\n",
        None,
        &[
            "   +-----+     +-------+ +-----+",
            "   | (*) +---->| Ready +>| (*) |",
            "   +-----+     ++------+ +-----+",
            "                | ^             ",
            "   +------+     +-+ poll        ",
            "   | Idle |                     ",
            "   ++-----+                     ",
            "    | ^                         ",
            "    +-+                         ",
            "                                ",
            "+------------+                  ",
            "| Standalone |                  ",
            "+------------+                  ",
        ],
    ),
    (
        "stateDiagram-v2\n  direction BT\n  A --> B : a#59;b\n",
        None,
        &[
            "+---+", "| B |", "+---+", "  ^  ", " a;b ", "  |  ", "+-+-+", "| A |", "+---+",
        ],
    ),
    (
        "stateDiagram-v2\n  direction RL\n  A --> B\n",
        None,
        &["+---+ +---+", "| B |<+ A |", "+---+ +---+"],
    ),
    (
        "stateDiagram-v2\n  [*] --> Idle\n  Idle --> Done : finish",
        None,
        &[
            "+-----+ ", "| (*) | ", "+--+--+ ", "   v    ", "+------+", "| Idle |", "+--+---+",
            "   |    ", " finish ", "   v    ", "+------+", "| Done |", "+------+",
        ],
    ),
    (
        "stateDiagram-v2\n  [*] --> Active\n  Active : waiting for incoming network packets\n  Active --> Active : exponential_backoff_retry\n  Active --> [*]",
        Some(20),
        &[
            " +-----+            ",
            " | (*) |            ",
            " +--+--+            ",
            "    v               ",
            "+--------+--+       ",
            "| Active |  | expone",
            "+--------+  | ntial_",
            "| waitin |  | backof",
            "| g for  |  | f_retr",
            "| incomi |  | y     ",
            "| ng     |  |       ",
            "| networ |  |       ",
            "| k      |  |       ",
            "| packet |  |       ",
            "| s      |  |       ",
            "+---+----+<-+       ",
            "    v               ",
            " +-----+            ",
            " | (*) |            ",
            " +-----+            ",
        ],
    ),
    (
        "stateDiagram-v2\n  A --> A : retry_now",
        Some(10),
        &[
            "+---+--+  ",
            "|   |  | r",
            "|   |  | e",
            "|   |  | t",
            "| A |  | r",
            "|   |  | y",
            "|   |  | _",
            "|   |  | n",
            "|   |  | o",
            "+---+<-+ w",
        ],
    ),
    (
        "stateDiagram-v2\n  direction LR\n  [*] --> Alpha\n  Alpha --> Bravo : go on\n  Bravo --> [*]",
        Some(20),
        &[
            " +-----+ ",
            " | (*) | ",
            " +--+--+ ",
            "    v    ",
            "+-------+",
            "| Alpha |",
            "+---+---+",
            "    |    ",
            "  go on  ",
            "    v    ",
            "+-------+",
            "| Bravo |",
            "+---+---+",
            "    v    ",
            " +-----+ ",
            " | (*) | ",
            " +-----+ ",
        ],
    ),
    (
        "stateDiagram-v2\n  state \"set } done\" as X\n  [*] --> X\n  X --> [*]",
        None,
        &[
            "   +-----+    ",
            "   | (*) |    ",
            "   +--+--+    ",
            "      v       ",
            "+------------+",
            "| set } done |",
            "+-----+------+",
            "      v       ",
            "   +-----+    ",
            "   | (*) |    ",
            "   +-----+    ",
        ],
    ),
];

#[test]
fn diagrams_without_composite_states_draw_as_before() {
    let mut changed = Vec::new();
    for &(source, width, rows) in UNCHANGED {
        let drawn = width
            .map_or_else(|| mermaid(source), |w| mermaid_with_max_width(source, w))
            .map(|frame| frame.text());
        let lines = drawn
            .as_deref()
            .map(|text| text.lines().collect::<Vec<_>>());
        if lines.as_deref() != Ok(rows) {
            changed.push(format!("{source:?} at {width:?}:\n{lines:?}"));
        }
    }
    assert!(changed.is_empty(), "{}", changed.join("\n"));
}

#[test]
fn states_too_wide_with_their_loops_are_refused_before_they_are_drawn() {
    let states: String = (0..24)
        .map(|i| format!("s{i} : x\ns{i} --> s{i} : a long loop\n"))
        .collect();
    assert_eq!(
        state_diagram(&format!("stateDiagram-v2\n{states}")).unwrap_err(),
        "The state diagram needs at least 564 columns; the limit is 512"
    );
}
