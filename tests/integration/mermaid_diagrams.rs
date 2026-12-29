// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use crate::mermaid_support;

use apollinaire_ascii::{
    MAX_INPUT_BYTES,
    diagram::{class_diagram, er_diagram, mermaid, state_diagram},
};
use mermaid_support::{assert_ascii, rows};

#[test]
fn state_diagram_draws_start_end_labels_descriptions_and_self_loops() {
    let source = "
%% State machine for order lifecycle
stateDiagram-v2
  state \"Waiting for review\" as Idle
  Idle : queued in inbox
  Idle : awaiting approval
  Idle :
  [*] --> Idle
  Idle --> Active : start
  Active --> Active : retry
  Active --> Active : tick
  Active --> Active
  Wait --> Wait
  Wait --> Wait : wake
  Quiet --> Quiet
  Active --> Done : finish
  Done --> [*]
  state Archived
  classDef dim fill:#eee
  class Idle dim
  style Done stroke:#333
";
    let frame = mermaid(source).unwrap();
    assert_ascii(&frame);
    let text = frame.text();
    assert!(text.contains("| (*) |"), "{text}");
    assert!(text.contains("Waiting for review"), "{text}");
    assert!(text.contains("queued in inbox"), "{text}");
    assert!(text.contains("awaiting approval"), "{text}");
    assert!(text.contains("retry, tick"), "{text}");
    assert!(text.contains("| Done |"), "{text}");
    assert!(text.contains("| Archived |"), "{text}");
    // Start and end [*] must be separate nodes so (*) appears twice.
    assert_eq!(text.matches("| (*) |").count(), 2, "{text}");

    // Horizontal flow with self-loop (both labelled and unlabelled) and legacy `stateDiagram` header.
    let horiz = state_diagram(
        "stateDiagram; direction LR\n  [*] --> Ready\n  Ready --> Ready : poll\n  Idle --> Idle\n  Ready --> [*]\n  Standalone\n",
    )
    .unwrap();
    assert_ascii(&horiz);
    assert!(horiz.text().contains("poll"), "{}", horiz.text());
    assert!(horiz.text().contains("Standalone"), "{}", horiz.text());

    // Entity decoding and BT / RL directions.
    let bt = state_diagram("stateDiagram-v2\n  direction BT\n  A --> B : a#59;b\n").unwrap();
    assert_ascii(&bt);
    assert!(bt.text().contains("a;b"), "{}", bt.text());

    let rl = state_diagram("stateDiagram-v2\n  direction RL\n  A --> B\n").unwrap();
    assert_ascii(&rl);
    assert!(rl.text().contains("<"), "{}", rl.text());
}

#[test]
fn state_diagram_refuses_invalid_syntax_and_limits() {
    for (source, expected) in [
        (
            "",
            "A state diagram starts with stateDiagram-v2 or stateDiagram",
        ),
        (
            "graph TD\nA-->B",
            "Line 1: a state diagram starts with stateDiagram-v2 or stateDiagram",
        ),
        (
            "stateDiagram-v2",
            "A state diagram needs at least one state",
        ),
        (
            "stateDiagram-v2\n  direction",
            "Line 2: direction needs one of TD, TB, BT, LR or RL",
        ),
        (
            "stateDiagram-v2\n  direction LR extra",
            "Line 2: unexpected text after direction LR",
        ),
        (
            "stateDiagram-v2\n  direction DIAG",
            "Line 2: the direction DIAG is not one of TD, TB, BT, LR or RL",
        ),
        (
            "stateDiagram-v2\n  A-B --> C",
            "Line 2: 'A-B --> C' is not a state diagram statement this reads",
        ),
        (
            "stateDiagram-v2\n  A-B : bad",
            "Line 2: 'A-B : bad' is not a state diagram statement this reads",
        ),
        (
            "stateDiagram-v2\n  state Composite {",
            "Line 2: composite state Composite has no closing }",
        ),
        (
            "stateDiagram-v2\n  state \"unclosed",
            "Line 2: state description quote is not closed",
        ),
        (
            "stateDiagram-v2\n  state \"ok\" Idle",
            "Line 2: expected 'as <state>' after state description",
        ),
        (
            "stateDiagram-v2\n  state \"ok\" as Bad-Id",
            "Line 2: a state is named with letters, digits and _./()+=',?!@$|, not 'Bad-Id'",
        ),
        (
            "stateDiagram-v2\n  state Bad-Id",
            "Line 2: a state is named with letters, digits and _./()+=',?!@$|, not 'Bad-Id'",
        ),
        (
            "stateDiagram-v2\n  note over A : hi",
            "Line 2: 'note over A : hi' is not a state diagram statement this reads",
        ),
        (
            "stateDiagram-v2\n  note right of A-B : hi",
            "Line 2: a state is named with letters, digits and _./()+=',?!@$|, not 'A-B'",
        ),
        (
            "stateDiagram-v2\n  note right of A\n  end note",
            "Line 2: the note has no text",
        ),
        (
            "stateDiagram-v2\n  note right of A\n  hi",
            "The note opened on line 2 is not closed",
        ),
    ] {
        assert_eq!(state_diagram(source).unwrap_err(), expected, "{source:?}");
    }

    let huge = " ".repeat(MAX_INPUT_BYTES + 1);
    assert!(state_diagram(&huge).unwrap_err().contains("16 MiB"));

    let many_states: String = (0..1025).map(|i| format!("  S{i}\n")).collect();
    assert!(
        state_diagram(&format!("stateDiagram-v2\n{many_states}"))
            .unwrap_err()
            .contains("1024 states")
    );

    let many_links: String = (0..4097).map(|_| "  A --> B\n").collect();
    assert!(
        state_diagram(&format!("stateDiagram-v2\n{many_links}"))
            .unwrap_err()
            .contains("4096 transitions")
    );

    // Aggregate compartment limit across multiple states (S1).
    let many_descs: String = (0..4097)
        .map(|i| format!("  S{} : d{i}\n", i % 4))
        .collect();
    assert!(
        state_diagram(&format!("stateDiagram-v2\n{many_descs}"))
            .unwrap_err()
            .contains("4096 descriptions")
    );
}

#[test]
fn class_diagram_draws_compartments_stereotypes_and_all_relationships() {
    let source = "
%% Class hierarchy (The Mentalist nod in fixture names)
classDiagram
  class Consultant[\"CBI Consultant\"] {
    <<abstract>>
    +String name
    -int cases_closed

    +observe() bool
    +deduce(clues) String }
  <<interface>> Investigator
  class Investigator { +investigate(); +report() }
  class Badge { +int id }
  class Empty {}
  Foo--Bar : +x
  Badge \"1\" --> Empty
  class Jane { +String tea
  }
  class Lisbon
  Lisbon : +String rank
  Lisbon : +lead()
  Lisbon :
  Consultant <|-- Jane : extends
  Investigator <|.. Lisbon
  Jane --|> Consultant
  Lisbon ..|> Investigator
  Team *-- Jane : \"1\"
  Team \"1\" *-- \"*\" Lisbon : members
  Squad --* Unit
  Office o-- Desk
  Desk --o Room
  Jane --> Lisbon : advises
  Lisbon <-- Jane
  Jane <--> Lisbon : partners
  Jane ..> TeaCup : drinks
  TeaCup <.. Jane
  Jane <..> TeaCup
  Unit-One -- Unit-Two
  Unit-One .. Unit-Two
  Jane --> Jane : reflects
  classDef highlight fill:#ff0
  style Jane stroke:#333
  cssClass Jane highlight
";
    let frame = mermaid(source).unwrap();
    assert_ascii(&frame);
    let text = frame.text();
    assert!(text.contains("<<abstract>>"), "{text}");
    assert!(text.contains("CBI Consultant"), "{text}");
    assert!(text.contains("+String name"), "{text}");
    assert!(text.contains("+observe() bool"), "{text}");
    assert!(text.contains("+deduce(clues) String"), "{text}");
    assert!(text.contains("<<interface>>"), "{text}");
    assert!(text.contains("+investigate()"), "{text}");
    assert!(text.contains("<|-- extends"), "{text}");
    assert!(text.contains("1 to * members"), "{text}");
    assert!(text.contains("*"), "{text}");
    assert!(text.contains("o"), "{text}");
    assert!(text.contains(":"), "{text}");
    assert!(text.contains("reflects"), "{text}");

    // Horizontal direction and quote-safe relation detection.
    let lr = class_diagram(
        "classDiagram\n  direction LR\n  A \"1..2\" --> \"0..1\" B : uses\n  A --> C : \"a#59;b\"\n",
    )
    .unwrap();
    assert_ascii(&lr);
    assert!(lr.text().contains("1..2 to 0..1 uses"), "{}", lr.text());
    assert!(lr.text().contains("a;b"), "{}", lr.text());
}

#[test]
fn class_diagram_refuses_invalid_syntax_and_limits() {
    for (source, expected) in [
        ("", "A class diagram starts with classDiagram"),
        (
            "graph TD\nA-->B",
            "Line 1: a class diagram starts with classDiagram",
        ),
        ("classDiagram", "A class diagram needs at least one class"),
        (
            "classDiagram\n  class Foo {\n    +int x",
            "The class block opened on line 2 is not closed",
        ),
        ("classDiagram\n  }", "Line 2: } closes no class block"),
        (
            "classDiagram\n  direction",
            "Line 2: direction needs one of TD, TB, BT, LR or RL",
        ),
        (
            "classDiagram\n  direction LR extra",
            "Line 2: unexpected text after direction LR",
        ),
        (
            "classDiagram\n  direction BAD",
            "Line 2: the direction BAD is not one of TD, TB, BT, LR or RL",
        ),
        (
            "classDiagram\n  class Bad!Name",
            "Line 2: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not 'Bad!Name'",
        ),
        (
            "classDiagram\n  class Foo[\"unclosed",
            "Line 2: class label bracket is not closed",
        ),
        (
            "classDiagram\n  class ``",
            "Line 2: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not '``'",
        ),
        (
            "classDiagram\n  namespace App {",
            "The namespace opened on line 2 is not closed",
        ),
        (
            "classDiagram\n  namespace App { class A }",
            "Line 2: a namespace opens with 'namespace Name {' and closes with '}' on a later line",
        ),
        (
            "classDiagram\n  namespace My App {",
            "Line 2: a namespace is named with letters, digits, _ and -, not 'My App'",
        ),
        (
            "classDiagram\n  namespace a.b.c.d.e.f.g.h.i.j.k.l {",
            "Line 2: namespaces nest at most 11 deep",
        ),
        (
            "classDiagram\n  namespace N {\n  A --> B\n  }",
            "Line 3: a namespace holds only class, note and namespace statements",
        ),
        (
            "classDiagram\n  namespace N {\n  }",
            "Line 3: the namespace holds no class",
        ),
        (
            "classDiagram\n  class A\n  note for B \"x\n  y\"",
            "Line 3: the note is for B, which no other statement names",
        ),
        (
            "classDiagram\n  class A:::",
            "Line 2: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not 'A:::'",
        ),
        (
            "classDiagram\n  class A <<svc",
            "Line 2: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not 'A <<svc'",
        ),
        (
            "classDiagram\n  class A~T~B",
            "Line 2: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not 'A~T~B'",
        ),
        (
            "classDiagram\n  class A~x",
            "Line 2: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not 'A~x'",
        ),
        (
            "classDiagram\n  hello there",
            "Line 2: 'hello there' is not a class diagram statement this reads",
        ),
        (
            "classDiagram\n  class A~",
            "Line 2: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not 'A~'",
        ),
        (
            "classDiagram\n  namespace A~T~ {",
            "Line 2: a namespace is named with letters, digits, _ and -, not 'A~T~'",
        ),
        (
            "classDiagram\n  namespace M {\n  class A\n  }\n  namespace N {\n  class A",
            "Line 6: A is already in another namespace",
        ),
        (
            "classDiagram\n  namespace N {\n  class A\n  note \"x\n  }",
            "The note opened on line 4 is not closed",
        ),
        (
            "classDiagram\n  class a..b",
            "Line 2: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not 'a..b'",
        ),
        (
            "classDiagram\n  class a.",
            "Line 2: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not 'a.'",
        ),
        (
            "classDiagram\n  A--B--C",
            "Line 2: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not 'B--C'",
        ),
        (
            "classDiagram\n  note A \"x\"",
            "Line 2: a note is written note \"text\" or note for Class \"text\"",
        ),
        (
            "classDiagram\n  note for A x",
            "Line 2: a note is written note \"text\" or note for Class \"text\"",
        ),
        (
            "classDiagram\n  note \"x\" y",
            "Line 2: unexpected text after the note",
        ),
        ("classDiagram\n  note \"\"", "Line 2: the note has no text"),
        (
            "classDiagram\n  note \"x",
            "The note opened on line 2 is not closed",
        ),
    ] {
        assert_eq!(class_diagram(source).unwrap_err(), expected, "{source:?}");
    }

    let huge = " ".repeat(MAX_INPUT_BYTES + 1);
    assert!(class_diagram(&huge).unwrap_err().contains("16 MiB"));

    let many_classes: String = (0..1025).map(|i| format!("  class C{i}\n")).collect();
    assert!(
        class_diagram(&format!("classDiagram\n{many_classes}"))
            .unwrap_err()
            .contains("1024 classes")
    );

    let many_links: String = (0..4097).map(|_| "  A --> B\n").collect();
    assert!(
        class_diagram(&format!("classDiagram\n{many_links}"))
            .unwrap_err()
            .contains("4096 relationships")
    );

    // Aggregate compartment limit across members and inline stereotypes (S1).
    let many_members: String = (0..4097)
        .map(|i| format!("  C{} : +m{i}\n", i % 4))
        .collect();
    assert!(
        class_diagram(&format!("classDiagram\n{many_members}"))
            .unwrap_err()
            .contains("4096 members")
    );
    let many_stereos: String = (0..4097)
        .map(|i| format!("  <<tag{i}>> C{}\n", i % 4))
        .collect();
    assert!(
        class_diagram(&format!("classDiagram\n{many_stereos}"))
            .unwrap_err()
            .contains("4096 members")
    );
}

#[test]
fn er_diagram_draws_entities_attributes_and_cardinalities() {
    let source = "
%% Commerce schema
erDiagram
  CUSTOMER {
    int id PK
    string name \"full name\"

    string email UK }
  ORDER { int id PK; date created_at }
  NOTE { string body }
  EMPTY {}
  LINE-ITEM {
    int qty
  }
  TAG { string label
  }
  AUDIT_LOG
  CUSTOMER ||--o{ ORDER : places
  ORDER ||--|{ LINE-ITEM : \"contains items\"
  CUSTOMER |o..o| PROFILE : optional
  PROFILE }|..}| GROUP : belongs
  GROUP }o--o{ TAG
  EMPLOYEE ||--o{ EMPLOYEE : manages
  classDef muted fill:#eee
  class TAG muted
  style ORDER stroke:#111
";
    let frame = mermaid(source).unwrap();
    assert_ascii(&frame);
    let text = frame.text();
    assert!(text.contains("CUSTOMER"), "{text}");
    assert!(text.contains("int id PK"), "{text}");
    assert!(text.contains("string email UK"), "{text}");
    assert!(text.contains("date created_at"), "{text}");
    assert!(text.contains("||--o{ places"), "{text}");
    assert!(text.contains("||--|{ contains items"), "{text}");
    assert!(text.contains("|o..o| optional"), "{text}");
    assert!(text.contains("}o--o{"), "{text}");
    assert!(text.contains("||--o{ manages"), "{text}");
    assert!(text.contains("AUDIT_LOG"), "{text}");

    let lr = er_diagram("erDiagram\n  direction LR\n  A ||--|| B : links\n").unwrap();
    assert_ascii(&lr);
    assert!(lr.text().contains("||--|| links"), "{}", lr.text());
    // Mermaid reads a statement after the first word, so a direction there is an entity.
    for (one_line, lines) in [
        ("erDiagram A ||--o{ B : has", "erDiagram\nA ||--o{ B : has"),
        (
            "erDiagram\tLR\nA ||--|| B : x",
            "erDiagram\nLR\nA ||--|| B : x",
        ),
        ("erDiagram A {\nint id\n}", "erDiagram\nA {\nint id\n}"),
        ("erDiagram accTitle: T\nA", "erDiagram\naccTitle: T\nA"),
    ] {
        assert_eq!(er_diagram(one_line), er_diagram(lines), "{one_line}");
    }
    assert!(
        er_diagram("erDiagram LR")
            .unwrap()
            .text()
            .contains("| LR |")
    );
}

#[test]
fn er_diagram_refuses_invalid_syntax_and_limits() {
    for (source, expected) in [
        ("", "An ER diagram starts with erDiagram"),
        (
            "graph TD\nA-->B",
            "Line 1: an ER diagram starts with erDiagram",
        ),
        ("erDiagram", "An ER diagram needs at least one entity"),
        (
            "erDiagramLR\nA",
            "Line 1: an ER diagram starts with erDiagram",
        ),
        (
            "erDiagram\n  USER {\n    int id",
            "The entity block opened on line 2 is not closed",
        ),
        ("erDiagram\n  }", "Line 2: } closes no entity block"),
        (
            "erDiagram\n  direction",
            "Line 2: direction needs one of TD, TB, BT, LR or RL",
        ),
        (
            "erDiagram\n  direction TD extra",
            "Line 2: unexpected text after direction TD",
        ),
        (
            "erDiagram\n  direction BAD",
            "Line 2: the direction BAD is not one of TD, TB, BT, LR or RL",
        ),
        (
            "erDiagram\n  BAD!NAME {\n  }",
            "Line 2: 'BAD!NAME {' is not an ER diagram statement this reads",
        ),
        (
            "erDiagram\n  A ||==o{ B : bad",
            "Line 2: 'A ||==o{ B : bad' is not an ER diagram statement this reads",
        ),
        (
            "erDiagram\n  A ~~--~~ B : bad",
            "Line 2: 'A ~~--~~ B : bad' is not an ER diagram statement this reads",
        ),
        (
            "erDiagram\n  A ||-o{ B : short",
            "Line 2: 'A ||-o{ B : short' is not an ER diagram statement this reads",
        ),
        (
            "erDiagram\n  not valid syntax here",
            "Line 2: 'not valid syntax here' is not an ER diagram statement this reads",
        ),
    ] {
        assert_eq!(er_diagram(source).unwrap_err(), expected, "{source:?}");
    }

    let huge = " ".repeat(MAX_INPUT_BYTES + 1);
    assert!(er_diagram(&huge).unwrap_err().contains("16 MiB"));

    let many_entities: String = (0..1025).map(|i| format!("  E{i}\n")).collect();
    assert!(
        er_diagram(&format!("erDiagram\n{many_entities}"))
            .unwrap_err()
            .contains("1024 entities")
    );

    let many_links: String = (0..4097).map(|_| "  A ||--|| B : rel\n").collect();
    assert!(
        er_diagram(&format!("erDiagram\n{many_links}"))
            .unwrap_err()
            .contains("4096 relationships")
    );

    // Aggregate compartment limit across multiple entities (S1).
    let many_attrs: String = (0..4)
        .map(|e| {
            let attrs: String = (0..1025).map(|i| format!("    int f{i}\n")).collect();
            format!("  E{e} {{\n{attrs}  }}\n")
        })
        .collect();
    assert!(
        er_diagram(&format!("erDiagram\n{many_attrs}"))
            .unwrap_err()
            .contains("4096 attributes")
    );
}

#[test]
fn every_diagram_refuses_entity_codes_mermaid_draws_as_other_text() {
    // Mermaid 12.3.0's `encodeEntities` turns every `#\w+;` into `&...;` before parsing, so a
    // hexadecimal code shows as `&x3B;` and a decimal code naming no character as U+FFFD.
    for template in [
        "sequenceDiagram\n  A->>B: x CODE",
        "stateDiagram-v2\n  A --> B : x CODE",
        "classDiagram\n  A --> B : x CODE",
        "erDiagram\n  A ||--o{ B : \"x CODE\"",
        "gantt\n  title x CODE\n  T :2026-01-01, 1d",
        "pie\n  \"x CODE\" : 1",
        "journey\n  section x CODE\n  T: 5: A",
        "timeline\n  2026 : x CODE",
        "mindmap\n  x CODE",
        "gitGraph\n  commit id: \"x CODE\"",
        "block\n  A[\"x CODE\"]",
        "architecture-beta\n  service a[x CODE]",
    ] {
        for (code, message) in [
            (
                "#x3B;",
                "write #x3B; in decimal; Mermaid draws no hexadecimal code as its character",
            ),
            (
                "#X3b;",
                "write #X3b; in decimal; Mermaid draws no hexadecimal code as its character",
            ),
            (
                "#55296;",
                "remove #55296;, which names no character (Mermaid draws U+FFFD)",
            ),
            (
                "#1114112;",
                "remove #1114112;, which names no character (Mermaid draws U+FFFD)",
            ),
            (
                "#99999999999;",
                "remove #99999999999;, which names no character (Mermaid draws U+FFFD)",
            ),
        ] {
            let source = template.replace("CODE", code);
            assert_eq!(
                mermaid(&source).unwrap_err(),
                format!("Line 2: {message}"),
                "{source}"
            );
        }
    }
}

#[test]
fn accessibility_lines_and_blocks_draw_nothing() {
    // Each family's header and body, and whether Mermaid reads its keywords in any letter case.
    for (head, body, any_case) in [
        ("flowchart TD", "A --> B", false),
        ("sequenceDiagram", "A->>B: hi", true),
        ("stateDiagram-v2", "A --> B", true),
        ("classDiagram", "A --> B", false),
        ("erDiagram", "A ||--o{ B : has", true),
        ("quadrantChart", "A: [0.3, 0.6]", true),
        ("xychart-beta", "bar [1, 2]", true),
    ] {
        let plain = mermaid(&format!("{head}\n  {body}")).unwrap().text();
        for described in [
            // The rest of the line is text, `;` and `}` included.
            format!("{head}\n  accTitle: One; two }} three\n  accDescr : A; B\n  {body}"),
            format!("{head}\n  accDescr {{ on 1 line }}\n  {body}"),
            format!("{head}\n  {body}\n  accDescr {{\n    A --> C; D\n    %% }}\n  }}"),
            // The text can be on the next line that has any, and can be missing at the end.
            format!("{head}\n  accTitle:\n\n  %% note\n  C; D\n  {body}\n  accDescr:"),
            // What follows a block on its last line is read.
            format!("{head}\n  accDescr {{\n    text }} accDescr{{more}} {body}"),
        ] {
            assert_eq!(mermaid(&described).unwrap().text(), plain, "{described}");
        }
        let upper = mermaid(&format!("{head}\n  ACCTITLE: Shown\n  {body}"));
        assert_eq!(upper.is_ok_and(|f| f.text() == plain), any_case, "{head}");
        assert_eq!(
            mermaid(&format!("{head}\n  {body}\n  accDescr {{\n  text")).unwrap_err(),
            "The accDescr block opened on line 3 is not closed",
        );
        // Before the header they are no part of the diagram.
        assert!(mermaid(&format!("accTitle: Early\n{head}\n  {body}")).is_err());
    }
    // After a `;` too.
    let plain = mermaid("stateDiagram-v2\n  A --> B").unwrap().text();
    let after = mermaid("stateDiagram-v2; A --> B; accTitle: x; y").unwrap();
    assert_eq!(after.text(), plain);
    // Other names that start the same way, and a class's member, are drawn.
    let named = mermaid("flowchart TD\n  accTitleX --> accDescr").unwrap();
    assert!(named.text().contains("| accTitleX |") && named.text().contains("| accDescr |"));
    let member = class_diagram("classDiagram\n  class A {\n    accTitle: String\n  }").unwrap();
    assert!(member.text().contains("| accTitle: String |"));
}

#[test]
fn notes_are_boxes_joined_to_their_state_or_class() {
    let one = state_diagram("stateDiagram-v2\n  note right of A : Say <br> hi").unwrap();
    assert_eq!(
        rows(one),
        [
            "    +---+",
            "    | A |",
            "    +-+-+",
            "      :",
            "+-----+-----+",
            "| Note: Say |",
            "|    hi     |",
            "+-----------+",
        ]
    );
    // The same note on lines of its own, holding what would be statements elsewhere.
    let text = "--> x: y; z";
    let block = format!(
        "stateDiagram-v2\nstate B {{\nNOTE Left of A\n\n {text}\n%% gone\nEnd Note\n}}\nB --> C"
    );
    let drawn = rows(state_diagram(&block).unwrap());
    let at = |text: &str| drawn.iter().position(|row| row.contains(text)).unwrap();
    assert!(at("| Note: --> x: y; z |") < at("| A |") && at("| A |") < at("| C |"));
    assert!(!drawn.concat().contains("gone"));

    let note = class_diagram("classDiagram\n  note for A \"Say\n  hi; x\"\n  class A").unwrap();
    assert_eq!(
        rows(note),
        [
            "+-----------+",
            "| Note: Say |",
            "|   hi; x   |",
            "+-----+-----+",
            "      :",
            "    +-+-+",
            "    | A |",
            "    +---+",
        ]
    );
    let alone = class_diagram("classDiagram\n  note \"x\"").unwrap();
    assert_eq!(rows(alone)[1], "| Note: x |");
}

#[test]
fn namespaces_frame_their_classes() {
    let framed =
        "classDiagram\n  namespace App.Models {\n    class A\n    note \"x\"\n  }\n  A --> B";
    let drawn = rows(class_diagram(framed).unwrap());
    assert!(drawn[0].starts_with("+- App -"), "{drawn:?}");
    assert!(drawn[1].starts_with("| +- Models -"), "{drawn:?}");
    let row = |text: &str| drawn.iter().find(|row| row.contains(text)).unwrap();
    assert!(row("| A |").starts_with("| | ") && row("| Note: x |").starts_with("| | "));
    assert!(!row("| B |").starts_with('|'));
    // Opening one again adds to it, one inside another is the same as a dotted name, and a class
    // is in the last to declare it.
    for same in [
        "classDiagram\n  namespace App {\n    namespace Models {\n      class A\n      note \"x\"\n    }\n  }\n  A --> B",
        "classDiagram\n  namespace App.Models {\n    class A\n  }\n  namespace App.Models {\n    note \"x\"\n  }\n  A --> B",
        "classDiagram\n  class A\n  namespace App.Models {\n    class A\n    note \"x\"\n  }\n  class A\n  A --> B",
    ] {
        assert_eq!(rows(class_diagram(same).unwrap()), drawn, "{same}");
    }
    let label =
        class_diagram("classDiagram\n  namespace a[\"The app\"] {\n    class B\n  }").unwrap();
    assert!(label.text().contains("- The app -"), "{}", label.text());
}

#[test]
fn class_names_and_relationships_read_as_mermaid_reads_them() {
    let draw = |source: &str| {
        let source = format!("classDiagram\n  direction LR\n  {source}");
        rows(class_diagram(&source).unwrap_or_else(|error| panic!("{error}\n{source}")))
    };
    // The marks at each end, whatever is at the other.
    for (relation, row) in [
        ("A *--> B", "| A |*>| B |"),
        ("A o--* B", "| A |o*| B |"),
        ("A *..o B", "| A |*o| B |"),
        ("A--B", "| A +-+ B |"),
        ("A..B", "| A +.+ B |"),
        ("Foo--oB", "| Foo +-+ oB |"),
        ("Foo o--o B", "| Foo |oo| B |"),
        ("Foo--o B", "| Foo +o| B |"),
    ] {
        let drawn = draw(relation);
        assert!(
            drawn.iter().any(|line| line == row),
            "{relation} {drawn:#?}"
        );
    }
    assert!(draw("A <|--|> B").concat().contains("<|--|>"));
    for (name, drawn) in [
        ("br.com.App", "br.com.App"),
        ("`Audit Log: -- v2`", "Audit Log: -- v2"),
        ("Map~K, V: int~", "Map~K, V: int~"),
    ] {
        for source in [format!("class {name}"), format!("class {name}:::bold")] {
            assert_eq!(draw(&source)[1], format!("| {drawn} |"), "{source}");
        }
        assert!(draw(&format!("{name} --> {name}")).concat().contains(drawn));
    }
    // A type parameter is no part of what tells a class apart, and may hold a `:`.
    for same in ["Map --> B", "Map~K: V~ --> B", "Map~Other~ --> B"] {
        let source = format!("class Map~K: V~\nMap~K: V~ : +get()\n{same}");
        assert_eq!(
            draw(&source),
            draw("class Map~K: V~ { +get() }\nMap --> B"),
            "{same}"
        );
    }
    assert_eq!(draw("`a:b` : +int x")[1], "|  a:b   |");
    assert_eq!(draw("`~a` --> `~b`")[1], "| ~a +>| ~b |");
    assert_eq!(draw("class A~T~\nclass A[\"One\"]")[1], "| One~T~ |");
    assert_eq!(
        draw("class A[\"One\"]:::x <<interface>> {\n+b\n}")[1..5],
        [
            "| <<interface>> |",
            "|      One      |",
            "+---------------+",
            "| +b            |"
        ]
    );
}

#[test]
fn golden_flowcharts_classes_and_entities() {
    mermaid_support::golden("flowchart", 3, None);
    mermaid_support::golden("class", 1, None);
    mermaid_support::golden("er", 2, None);
}

#[test]
fn class_diagrams_read_every_form_of_a_statement() {
    let draw = |body: &str| rows(class_diagram(&format!("classDiagram\n{body}")).unwrap());
    for (written, plain) in [
        // What changes nothing drawn.
        (
            "class A\nlink A \"https://a.b\" \"tip\"\nclick A href \"u\"\ncallback A \"f\"",
            "class A",
        ),
        // Text breaks at a tag and at a written \\n.
        ("A --> B : one<br/>two", "A --> B : one\\ntwo"),
        ("A : one<br>two", "A : one\nA : two"),
        ("A : f(x)<br>two", "A : f(x)\nA : two()"),
        ("A --> A : one<br>two", "A --> A : one two"),
        // A name alone draws nothing.
        ("Foo\nclass A\nA", "class A"),
        // An interface at both ends is only a mark.
        ("A ()--() B\nA --> B", "A ()--() B\nA --> B"),
    ] {
        if written.contains("f(x)") {
            assert_eq!(draw(written)[3..5], ["| f(x) |", "| two  |"]);
        } else {
            assert_eq!(draw(written), draw(plain), "{written}");
        }
    }
    assert_eq!(
        rows(class_diagram("classDiagram-v2\nA --> B").unwrap()),
        draw("A --> B")
    );
    assert_eq!(
        draw("class A~T~[\"One<br>two\"]")[1..3],
        ["|  One   |", "| two~T~ |"]
    );
    assert_eq!(
        draw("namespace N[\"Up<br>down\"] {\nclass A\n}")[..2],
        ["+- Up   -+", "|  down  |"]
    );
    // Each interface is a box of its own, whatever class has its name.
    for (relation, boxes) in [
        ("B ()-- A\nB ()-- A", 3),
        ("A --() B\nA --() B", 3),
        ("A ()--() B\nA ()--() B", 2),
    ] {
        let chart = draw(relation).concat();
        assert_eq!(chart.matches(['A', 'B']).count(), boxes, "{relation}");
        assert!(chart.contains('o'), "{relation}");
    }
    assert_eq!(
        class_diagram("classDiagram\n+ ()-- A").unwrap_err(),
        "Line 2: a class is named with letters, digits, _, -, . and a closing ~type~, or in backticks, not '+'"
    );
}

#[test]
fn letter_ends_stand_clear_of_text_beside_them() {
    for (chart, row) in [
        (
            "classDiagram\ndirection LR\nA --o B : has",
            "| A +--has-o| B |",
        ),
        (
            "classDiagram\ndirection LR\nA o-- B : has",
            "| A |o-has--+ B |",
        ),
        ("graph LR\nA --x|has| B", "| A +--has-x| B |"),
        ("graph LR\nA o--o|has| B", "| A |o-has-o| B |"),
        ("graph LR\nA -->|has| B", "| A +-has>| B |"),
    ] {
        let drawn = rows(mermaid(chart).unwrap());
        assert_eq!(drawn[1], row, "{chart}");
    }
}

#[test]
fn er_diagrams_read_every_form_of_a_statement() {
    let draw = |body: &str| rows(er_diagram(&format!("erDiagram\n{body}")).unwrap());
    for (words, connector) in [
        ("one to one", "||--||"),
        ("only one TO 1", "||--||"),
        ("zero or one to one or zero", "|o--o|"),
        ("one or more to one or many", "}|--|{"),
        ("many(1) to 1+", "}|--|{"),
        ("zero or more to zero or many", "}o--o{"),
        ("many(0) to 0+", "}o--o{"),
        ("many optionally to many", "}o..o{"),
        ("|| .- ||", "||..||"),
        ("}| -. |{", "}|..|{"),
        ("o| -- |o", "|o--o|"),
        ("|{ -- }|", "}|--|{"),
        ("o{--}o", "}o--o{"),
    ] {
        assert_eq!(
            draw(&format!("A {words} B : x")),
            draw(&format!("A {connector} B : x")),
            "{words}"
        );
    }
    for (written, plain) in [
        ("A||--||B", "A ||--|| B"),
        ("A ||--|| B:x", "A ||--|| B : x"),
        ("A:::hot ||--|| B:::hot,cold : x", "A ||--|| B : x"),
        ("A:::hot, cold {\nint id\n}", "A {\nint id\n}"),
        ("A[\"The <br> one\"]", "\"The <br> one\""),
        ("A[One] {\nint id\n}", "One {\nint id\n}"),
        ("A {\nint id \"a<br>b\"\n}", "A {\nint id \"a b\"\n}"),
        ("A ||--|| A : a<br>b", "A ||--|| A : a b"),
        ("SUBGRAPH g\nA\nend", "subgraph g\nA\nend"),
        (
            "subgraph g [Two \"wide<br>words\"]\nA\nend",
            "subgraph g [\"Two wide<br>words\"]\nA\nend",
        ),
        ("subgraph \"g h\"\nA\nend", "subgraph g [g h]\nA\nend"),
        ("one\nto\nmany", "\"one\"\n\"to\"\n\"many\""),
    ] {
        assert_eq!(draw(written), draw(plain), "{written}");
    }
    for (source, error) in [
        (
            "A[One",
            "Line 2: 'A[One' is not an ER diagram statement this reads",
        ),
        (
            "A[] {",
            "Line 2: 'A[] {' is not an ER diagram statement this reads",
        ),
        (
            "A::: {",
            "Line 2: 'A::: {' is not an ER diagram statement this reads",
        ),
        (
            "A:::b, {",
            "Line 2: 'A:::b, {' is not an ER diagram statement this reads",
        ),
        (
            "A[One] ||--|| B",
            "Line 2: 'A[One] ||--|| B' is not an ER diagram statement this reads",
        ),
        (
            "A oneone B",
            "Line 2: 'A oneone B' is not an ER diagram statement this reads",
        ),
        (
            "A ||--|| B x",
            "Line 2: 'A ||--|| B x' is not an ER diagram statement this reads",
        ),
        (
            "A ||--|| B:::",
            "Line 2: 'A ||--|| B:::' is not an ER diagram statement this reads",
        ),
        (
            "\"\" ||--|| B",
            "Line 2: '\"\" ||--|| B' is not an ER diagram statement this reads",
        ),
        (
            "\"*a*\"",
            "Line 2: Markdown in a name is not drawn; leave out the * in \"*a*\"",
        ),
        (
            "\"`a`\"",
            "Line 2: Markdown in a name is not drawn; leave out the ` in \"`a`\"",
        ),
        ("A\nend", "Line 3: end closes no subgraph"),
        ("subgraph g\nA", "Line 2: the subgraph has no end"),
        (
            "subgraph",
            "Line 2: a subgraph is written subgraph id or subgraph id [Title], with a name that has spaces in double quotes",
        ),
        (
            "subgraph a b\nend",
            "Line 2: a subgraph is written subgraph id or subgraph id [Title], with a name that has spaces in double quotes",
        ),
        (
            "subgraph a []\nend",
            "Line 2: a subgraph is written subgraph id or subgraph id [Title], with a name that has spaces in double quotes",
        ),
        (
            "subgraph a [b\nend",
            "Line 2: a subgraph is written subgraph id or subgraph id [Title], with a name that has spaces in double quotes",
        ),
    ] {
        assert_eq!(
            er_diagram(&format!("erDiagram\n{source}")).unwrap_err(),
            error,
            "{source}"
        );
    }
    let nested = |depth: usize| {
        format!(
            "erDiagram\n{}A\n{}",
            (0..depth)
                .map(|i| format!("subgraph s{i}\n"))
                .collect::<String>(),
            "end\n".repeat(depth)
        )
    };
    er_diagram(&nested(11)).unwrap();
    assert_eq!(
        er_diagram(&nested(12)).unwrap_err(),
        "Line 13: subgraphs nest at most 11 deep"
    );
}

#[test]
fn text_breaks_at_a_written_newline_outside_maths() {
    for (text, lines) in [
        ("a\\nb", &["a", "b"][..]),
        ("a\\Nb", &["a\\Nb"]),
        ("a\\", &["a\\"]),
        ("$$\\neq$$ a\\nb", &["$$\\neq$$ a", "b"]),
        ("$$\\neq", &["$$", "eq"]),
        ("$$a$$ $$\\nu$$", &["$$a$$ $$\\nu$$"]),
    ] {
        let source = format!("classDiagram\nclass A[\"{text}\"]");
        let drawn = rows(class_diagram(&source).unwrap());
        let shown: Vec<_> = drawn[1..drawn.len() - 1]
            .iter()
            .map(|row| row.trim_matches(['|', ' ']))
            .collect();
        assert_eq!(shown, lines, "{text}");
    }
}

#[test]
fn only_the_written_form_of_a_setting_is_left_out() {
    let class = |line: &str| class_diagram(&format!("classDiagram\n{line}\nX --> Y"));
    let state = |line: &str| state_diagram(&format!("stateDiagram-v2\n{line}\nX --> Y"));
    for line in [
        "click X \"https://a.b\"",
        "link X \"https://a.b\"",
        "callback X \"run\"",
        "style X fill:red",
    ] {
        assert_eq!(
            class(line).unwrap().text(),
            class("").unwrap().text(),
            "{line}"
        );
    }
    for line in [
        "click X \"https://a.b\"",
        "scale 350 width",
        "note \"x\" as N",
        "style X fill:red",
    ] {
        assert_eq!(
            state(line).unwrap().text(),
            state("").unwrap().text(),
            "{line}"
        );
    }
    for (line, name) in [
        ("link <|-- B", "link"),
        ("click --> B", "click"),
        ("click .. B", "click"),
        ("callback : foo()", "callback"),
    ] {
        assert!(class(line).unwrap().text().contains(name), "{line}");
    }
    for (line, name) in [
        ("scale --> bandwidth", "bandwidth"),
        ("scale : has width", "has width"),
        ("click --> B", "click"),
    ] {
        assert!(state(line).unwrap().text().contains(name), "{line}");
    }
    for line in ["note \"x\"", "note \"x\" for N", "scale 1.5 width"] {
        assert_eq!(
            state(line).unwrap_err(),
            format!("Line 2: '{line}' is not a state diagram statement this reads")
        );
    }
}

#[test]
fn an_entity_keeps_its_first_alias_and_a_subgraph_its_id() {
    let chart = er_diagram("erDiagram\nA[\"First\"]\nA[Second]\nA ||--|| B : x")
        .unwrap()
        .text();
    assert!(
        chart.contains("First") && !chart.contains("Second"),
        "{chart}"
    );
    assert_eq!(
        er_diagram("erDiagram\nsubgraph S [Red]\nA\nend\nsubgraph S [Blue]\nB\nend").unwrap_err(),
        "Line 5: another subgraph has the id S; give this one an id of its own"
    );
}

#[test]
fn an_accented_namespace_is_drawn_in_ascii() {
    let chart = class_diagram("classDiagram\nnamespace Fé {\nclass A\n}").unwrap();
    assert!(chart.text().contains("+- Fe "), "{}", chart.text());
}

#[test]
fn a_cardinality_in_words_is_a_whole_word() {
    for line in ["A one to many_x : y", "A one to manyx : y"] {
        assert_eq!(
            er_diagram(&format!("erDiagram\n{line}")).unwrap_err(),
            format!("Line 2: '{line}' is not an ER diagram statement this reads")
        );
    }
}

#[test]
fn a_chart_too_wide_says_how_wide_its_links_make_it() {
    // 200 or 220 texts side by side, 2 columns apart, are too many in rows as well.
    for (links, least) in [(200, 18398), (220, 20238)] {
        let texts: String = (0..links)
            .map(|to| format!("A -->|{}| B{to}\n", "x".repeat(90)))
            .collect();
        assert_eq!(
            mermaid(&format!("flowchart TD\n{texts}")).unwrap_err(),
            format!("The flowchart needs at least {least} columns; the limit is 512")
        );
    }
    // 300 links pass a box 204 columns wide.
    let chart = format!(
        "flowchart TD\nA --> M[\"{}\"]\nM --> Z\n{}",
        "m".repeat(200),
        "A --> Z\n".repeat(300)
    );
    assert_eq!(
        mermaid(&chart).unwrap_err(),
        "The flowchart needs at least 1104 columns; the limit is 512"
    );
}
