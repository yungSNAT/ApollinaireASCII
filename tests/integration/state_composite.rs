// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Composite states (`state Name { ... }`), drawn as Mermaid draws them: a frame titled with the
//! composite's name or description round the states it names last.

use crate::mermaid_support;
use apollinaire_ascii::diagram::{mermaid, mermaid_with_max_width, state_diagram};

fn drawn(source: &str) -> String {
    state_diagram(source).unwrap().text()
}

#[test]
fn golden_states() {
    mermaid_support::golden("state", 5, None);
}

#[test]
fn composites_hold_the_states_mermaid_puts_in_them() {
    for (written, plain) in [
        // The last composite to name a state keeps it.
        (
            "state C {\nA --> B\n}\nstate D {\nA --> E\n}",
            "state D {\nA\nE\n}\nstate C {\nB\n}\nA --> B\nA --> E",
        ),
        // The top level takes no state out of a composite.
        (
            "state C {\nA --> B\n}\nA --> D",
            "D\nstate C {\nA --> B\n}\nA --> D",
        ),
        // A composite is not inside itself, however deep its name comes up.
        (
            "state C {\nstate D {\nC --> A\n}\n}",
            "state C {\nstate D {\nA\n}\n}\nC --> A",
        ),
        // A composite written twice is one, and its brace may be on the next line.
        ("state C {\nA\n}\nstate C\n{\nB\n}", "state C {\nA\nB\n}"),
        // Braces may share a line with what they hold.
        (
            "state C { state D { A --> B } }",
            "state C {\nstate D {\nA --> B\n}\n}",
        ),
        ("state C { A --> B : x }\n}", "state C {\nA --> B : x }\n}"),
        // A description of a composite is its title.
        ("state C {\nA\n}\nC : busy", "state \"busy\" as C {\nA\n}"),
        ("C : a{b\nstate C {\nA\n}", "state \"a{b\" as C {\nA\n}"),
        // With nothing inside, it is a box.
        ("state C {\n}", "C"),
        ("state C {}", "C"),
        // A region with nothing in it draws nothing, and the direction before the first `--` is
        // the first region's.
        (
            "state C {\ndirection LR\nA --> B\n--\n}",
            "state C {\ndirection LR\nA --> B\n}",
        ),
        // `:::`, comments and the rest that draws nothing.
        (
            "state C:::hot {\nA:::hot --> B:::hot : go\n}",
            "state C {\nA --> B : go\n}",
        ),
        ("A --> B %% x\n# y\nC # z; D", "A --> B\nC"),
        ("state \"a # b %% c\" as A", "state \"a # b %% c\" as A #"),
        ("A : b # c %% d", "A : b # c %% d"),
        (
            "HIDE empty description\nscale 3 width\nClick A x\nA --> B",
            "A --> B",
        ),
        // Only a new state is a choice, fork or join.
        ("A --> B\nstate A <<fork>>", "A --> B"),
        (
            "state \"Long name\" as A : more",
            "state \"Long name\" as A\nA : more",
        ),
        // Text breaks at a tag and at a written \\n.
        ("A --> B : one<br/>two", "A --> B : one\\ntwo"),
        ("A : one<br>two", "A : one\nA : two"),
        ("A --> A : one\\ntwo", "A --> A : one two"),
    ] {
        let chart = |body: &str| drawn(&format!("stateDiagram-v2\n{body}"));
        assert_eq!(chart(written), chart(plain), "{written}");
    }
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
    let state = "state \"aaaa bbbb cccc dddd eeee ffff gggg hhhh iiii jjjj\" as A";
    let source = format!("stateDiagram-v2\nstate O {{\nstate I {{\n{state}\n}}\n}}");
    assert!(drawn(&source).lines().next().unwrap().len() > 40);
    let fitted = mermaid_with_max_width(&source, 40).unwrap().text();
    assert!(fitted.lines().all(|row| row.len() <= 40), "{fitted}");
    assert_eq!(
        mermaid_with_max_width("stateDiagram-v2\nstate C {\nA --> B\n}\n", 8).unwrap_err(),
        "The state diagram cannot fit within 8 columns"
    );
}

#[test]
fn composite_states_nest_at_most_11_deep() {
    let nested = |depth: usize, inside: &str| {
        let open: String = (1..=depth).map(|i| format!("state S{i} {{\n")).collect();
        format!("stateDiagram-v2\n{open}{inside}\n{}", "}\n".repeat(depth))
    };
    let body = "direction LR\nA --> B";
    let deep = "composite states and their regions nest at most 11 deep";
    state_diagram(&nested(11, body)).unwrap();
    state_diagram(&nested(10, "A\n--\nB")).unwrap();
    for (source, line) in [
        (nested(12, body), 13),
        (nested(11, "A\n--\nB"), 14),
        // Moving a composite takes those inside it deeper.
        (format!("{}state T {{\nS1\n}}", nested(11, body)), 12),
    ] {
        assert_eq!(
            state_diagram(&source).unwrap_err(),
            format!("Line {line}: {deep}"),
            "{source}"
        );
    }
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
    for (source, expected) in [
        (
            "--",
            "Line 2: '--' is not a state diagram statement this reads",
        ),
        ("A\n}", "Line 3: } closes no composite state"),
        ("state C {\nA\n} }", "Line 4: } closes no composite state"),
        (
            "state C {\nA\n}\nC : busy\nC : again",
            "Line 2: composite state C has more than 1 description",
        ),
        (
            "state \"X\" as C {\nA\n}\nC : busy",
            "Line 2: composite state C has more than 1 description",
        ),
        (
            "state C {\nstate D {\nA",
            "Line 3: composite state D has no closing }",
        ),
        (
            "A --> B x",
            "Line 2: expected : and a label after the transition, not 'x'",
        ),
        (
            "A --> : x",
            "Line 2: a state is named with letters, digits and _./()+=',?!@$|, or [*], not ': x'",
        ),
        (
            "[*] : x",
            "Line 2: '[*] : x' is not a state diagram statement this reads",
        ),
        (
            "A::: --> B",
            "Line 2: 'A::: --> B' is not a state diagram statement this reads",
        ),
        (
            "scale 3 height",
            "Line 2: 'scale 3 height' is not a state diagram statement this reads",
        ),
        (
            "state \"q\" as X <<choice>>",
            "Line 2: a state is named with letters, digits and _./()+=',?!@$|, not 'X <<choice>>'",
        ),
        (
            "state X <<choice>> {\nA\n}",
            "Line 2: a state is named with letters, digits and _./()+=',?!@$|, not 'X <<choice>>'",
        ),
        (
            "note right of [*] : hi",
            "Line 2: a state is named with letters, digits and _./()+=',?!@$|, not '[*]'",
        ),
    ] {
        let source = format!("stateDiagram-v2\n{source}");
        assert_eq!(state_diagram(&source).unwrap_err(), expected, "{source:?}");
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
    let states: String = (0..120)
        .map(|i| format!("s{i} : x\ns{i} --> s{i} : a long loop\n"))
        .collect();
    assert_eq!(
        state_diagram(&format!("stateDiagram-v2\n{states}")).unwrap_err(),
        "The state diagram needs at least 2888 columns; the limit is 512"
    );
}

#[test]
fn a_quoted_description_stays_with_what_follows_it() {
    for (written, plain) in [
        // A class or another description may come between the name and what it holds.
        (
            "state \"Tt\" as D:::cls { B --> E }",
            "state \"Tt\" as D {\nB --> E\n}",
        ),
        ("state A { B --> E:::cls }", "state A {\nB --> E\n}"),
        ("state \"Tt\" as D : more", "state \"Tt\" as D\nD : more"),
        (
            "state \"Tt\" as D:::cls : more",
            "state \"Tt\" as D\nD : more",
        ),
        // A second quoted description goes under the first.
        (
            "state \"One\" as A\nstate \"Two\" as A",
            "state \"One\" as A\nA : Two",
        ),
        // An accented name is no description.
        ("state É {\nB\n}\nÉ : hello", "state E {\nB\n}\nE : hello"),
    ] {
        let [written, plain] =
            [written, plain].map(|body| drawn(&format!("stateDiagram-v2\n{body}")));
        assert_eq!(written, plain);
    }
    for body in [
        "state \"Tt\" as D : more {\nB\n}",
        "state \"One\" as D\nstate \"Two\" as D {\nB\n}",
    ] {
        let line = body.lines().position(|line| line.ends_with('{')).unwrap() + 2;
        assert_eq!(
            state_diagram(&format!("stateDiagram-v2\n{body}")).unwrap_err(),
            format!("Line {line}: composite state D has more than 1 description")
        );
    }
}

#[test]
fn a_composite_opened_inside_itself_many_times_is_refused() {
    let chart = |times: usize| {
        format!(
            "stateDiagram-v2\n{}B{}",
            "state A {".repeat(times),
            " }".repeat(times)
        )
    };
    assert!(state_diagram(&chart(11)).is_ok());
    assert_eq!(
        state_diagram(&chart(20_000)).unwrap_err(),
        "Line 2: composite states and their regions nest at most 11 deep"
    );
}

#[test]
fn a_class_or_an_empty_label_leaves_a_transition_as_it_is() {
    let chart = |body: &str| state_diagram(&format!("stateDiagram-v2\n{body}"));
    for (written, plain) in [
        ("Abcdefgh:::c %% note", "Abcdefgh"),
        ("A:::c --> B:::d %% note", "A --> B"),
        ("A --> B :", "A --> B"),
        ("A --> B : %% kept", "A --> B: %% kept"),
    ] {
        assert_eq!(
            chart(written).unwrap().text(),
            chart(plain).unwrap().text(),
            "{written}"
        );
    }
    // A single % and a # inside a word start no comment.
    for (body, rest) in [("A --> B% x", "% x"), ("A --> B#x", "#x")] {
        assert_eq!(
            chart(body).unwrap_err(),
            format!("Line 2: expected : and a label after the transition, not '{rest}'")
        );
    }
    assert_eq!(
        chart(":::c --> B").unwrap_err(),
        "Line 2: ':::c --> B' is not a state diagram statement this reads"
    );
}
