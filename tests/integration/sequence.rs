// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid sequence diagrams: participants, messages, notes, blocks and the limits.

use crate::mermaid_support;
use apollinaire_ascii::diagram::{mermaid, mermaid_with_max_width, sequence};

fn drawn(source: &str) -> String {
    sequence(source).unwrap().text()
}

fn refused(source: &str) -> String {
    sequence(source).unwrap_err()
}

// The expected drawings follow the layout rules: a participant's box is its text plus 4 wide,
// centred on its lifeline and repeated at the bottom; boxes stand at least 2 columns apart and
// further where a message's text, a note or a loop needs the room; message text sits centred
// on the row above its arrow, and an arrowhead stops one cell short of the lifeline.
#[test]
fn messages_run_between_lifelines_with_their_text_above() {
    assert_eq!(
        drawn("sequenceDiagram\n  Alice->>Bob: Hi\n  Bob-->>Alice: Hello"),
        [
            "+-------+  +-----+",
            "| Alice |  | Bob |",
            "+---+---+  +--+--+",
            "    |   Hi    |   ",
            "    |-------->|   ",
            "    |  Hello  |   ",
            "    |<........|   ",
            "+---+---+  +--+--+",
            "| Alice |  | Bob |",
            "+-------+  +-----+"
        ]
        .join("\n")
    );
    // A tab reads as a space.
    assert_eq!(
        drawn("sequenceDiagram\n\tAlice->>Bob:\tHi\n\tBob-->>Alice: Hello"),
        drawn("sequenceDiagram\n  Alice->>Bob: Hi\n  Bob-->>Alice: Hello")
    );
    // A line starting with `#` is a comment, `;` and all.
    assert_eq!(
        drawn("sequenceDiagram\n # note; B->>A: x\n A->>B: hi"),
        drawn("sequenceDiagram\n A->>B: hi")
    );
    // Through the Mermaid reader too, which picks the diagram type from the first statement.
    assert_eq!(
        mermaid("%% greeting\nsequenceDiagram; A->>B: hi")
            .unwrap()
            .text(),
        [
            "+---+  +---+",
            "| A |  | B |",
            "+-+-+  +-+-+",
            "  |  hi  |  ",
            "  |----->|  ",
            "+-+-+  +-+-+",
            "| A |  | B |",
            "+---+  +---+"
        ]
        .join("\n")
    );
}

#[test]
fn every_arrow_type_aliases_autonumber_and_self_messages_are_drawn() {
    let source = "sequenceDiagram
  participant C as Client
  actor S as Server
  autonumber
  C->>+S: GET /
  S->>S: think
  S--x-C
  C-)S: ping
  S--)C: pong
  C<<->>S: both
  C<<-->>C: self
  C->S: plain
  C-->S";
    assert_eq!(
        drawn(source),
        [
            "+--------+        +--------+       ",
            "| Client |        | Server |       ",
            "+---+----+        +---+----+       ",
            "    |    1. GET /     |            ",
            "    |---------------->|            ",
            "    |                 |--+ 2. think",
            "    |                 |  |         ",
            "    |                 |<-+         ",
            "    |       3.        |            ",
            "    |x................|            ",
            "    |     4. ping     |            ",
            "    |----------------)|            ",
            "    |     5. pong     |            ",
            "    |(................|            ",
            "    |     6. both     |            ",
            "    |<--------------->|            ",
            "    |<.+ 7. self      |            ",
            "    |  :              |            ",
            "    |<.+              |            ",
            "    |    8. plain     |            ",
            "    |-----------------|            ",
            "    |       9.        |            ",
            "    |.................|            ",
            "+---+----+        +---+----+       ",
            "| Client |        | Server |       ",
            "+--------+        +--------+       "
        ]
        .join("\n")
    );
    // Activations draw nothing, so a diagram with them matches one without.
    assert_eq!(
        drawn("sequenceDiagram\n  activate A\n  A->>A: me\n  deactivate A"),
        [
            "+---+    ",
            "| A |    ",
            "+-+-+    ",
            "  |--+ me",
            "  |  |   ",
            "  |<-+   ",
            "+-+-+    ",
            "| A |    ",
            "+---+    "
        ]
        .join("\n")
    );
    // A participant with no messages still has its boxes and a lifeline.
    assert_eq!(
        drawn("sequenceDiagram\n  participant A"),
        [
            "+---+", "| A |", "+-+-+", "  |  ", "+-+-+", "| A |", "+---+"
        ]
        .join("\n")
    );
}

#[test]
fn notes_sit_beside_over_or_across_lifelines() {
    let source = "sequenceDiagram
  Note left of A: left
  NOTE RIGHT OF A: right
  note over A: over one
  A->>B: x
  Note over B,A: across both of them here
  Note over B: o";
    assert_eq!(
        drawn(source),
        [
            "       +---+                  +---+",
            "       | A |                  | B |",
            "       +-+-+                  +-+-+",
            "+------+ |                      |  ",
            "| left | |                      |  ",
            "+------+ |                      |  ",
            "         | +-------+            |  ",
            "         | | right |            |  ",
            "         | +-------+            |  ",
            "    +----+-----+                |  ",
            "    | over one |                |  ",
            "    +----+-----+                |  ",
            "         |          x           |  ",
            "         |--------------------->|  ",
            "       +-+----------------------+-+",
            "       | across both of them here |",
            "       +-+----------------------+-+",
            "         |                    +-+-+",
            "         |                    | o |",
            "         |                    +-+-+",
            "       +-+-+                  +-+-+",
            "       | A |                  | B |",
            "       +---+                  +---+"
        ]
        .join("\n")
    );
}

#[test]
fn blocks_are_framed_with_their_kind_and_nested_frames_inset() {
    let source = "```mermaid
sequenceDiagram
  loop every minute
    A->>B: tick
    alt ok
      B-->>A: yes
    else not ok
      B-->>A: no
    end
  end
  rect rgb(0,0,0)
  par
  A->>C: x
  and
  A->>B: y
  end
  end
  critical c
  A->>A
  option o
  B->>A
  end
  opt
  break b
  A->>B
  end
  end
```";
    assert_eq!(
        drawn(source),
        [
            "    +---+   +---+  +---+    ",
            "    | A |   | B |  | C |    ",
            "    +-+-+   +-+-+  +-+-+    ",
            "+-[loop every minute]------+",
            "|     | tick  |      |     |",
            "|     |------>|      |     |",
            "| +-[alt ok]-------------+ |",
            "| |   |  yes  |      |   | |",
            "| |   |<......|      |   | |",
            "| +-[else not ok]--------+ |",
            "| |   |  no   |      |   | |",
            "| |   |<......|      |   | |",
            "| +----------------------+ |",
            "+--------------------------+",
            "+-[par]--------------------+",
            "|     |   x   |      |     |",
            "|     |------------->|     |",
            "+-[and]--------------------+",
            "|     |   y   |      |     |",
            "|     |------>|      |     |",
            "+--------------------------+",
            "+-[critical c]-------------+",
            "|     |--+    |      |     |",
            "|     |  |    |      |     |",
            "|     |<-+    |      |     |",
            "+-[option o]---------------+",
            "|     |<------|      |     |",
            "+--------------------------+",
            "+-[opt]--------------------+",
            "| +-[break b]------------+ |",
            "| |   |------>|      |   | |",
            "| +----------------------+ |",
            "+--------------------------+",
            "    +-+-+   +-+-+  +-+-+    ",
            "    | A |   | B |  | C |    ",
            "    +---+   +---+  +---+    "
        ]
        .join("\n")
    );
    // A frame widens until its label fits.
    assert_eq!(
        drawn(
            "sequenceDiagram\n  loop a very long loop label that is wider than the content\n  A->>B\n  end"
        ),
        [
            "  +---+  +---+                                                  ",
            "  | A |  | B |                                                  ",
            "  +-+-+  +-+-+                                                  ",
            "+-[loop a very long loop label that is wider than the content]-+",
            "|   |----->|                                                   |",
            "+--------------------------------------------------------------+",
            "  +-+-+  +-+-+                                                  ",
            "  | A |  | B |                                                  ",
            "  +---+  +---+                                                  "
        ]
        .join("\n")
    );
}

#[test]
fn unsupported_or_malformed_statements_are_refused_with_their_line() {
    for (source, error) in [
        ("", "A sequence diagram starts with sequenceDiagram"),
        (
            "%% only a comment",
            "A sequence diagram starts with sequenceDiagram",
        ),
        (
            "graph TD",
            "Line 1: a sequence diagram starts with sequenceDiagram",
        ),
        (
            "sequenceDiagram",
            "A sequence diagram needs at least one participant",
        ),
        (
            "sequenceDiagram\n box Aqua Group",
            "The box block opened on line 2 is not closed",
        ),
        (
            "sequenceDiagram\n box\n A->>B: x\n end",
            "Line 3: only participants go in a box; put end before 'A->>B: x'",
        ),
        (
            "sequenceDiagram\n box\n end",
            "Line 3: the box holds no participants",
        ),
        (
            "sequenceDiagram\n actor A\n box\n actor A\n end",
            "Line 4: A is in the diagram before this box; name it first here",
        ),
        (
            "sequenceDiagram\n create A",
            "Line 2: create goes before participant or actor",
        ),
        (
            "sequenceDiagram\n actor A\n create actor A",
            "Line 3: create names a participant already in the diagram",
        ),
        (
            "sequenceDiagram\n A->>B: x\n create actor C\n A->>B: y",
            "Line 4: the participant created on line 3 needs this message to go to it",
        ),
        (
            "sequenceDiagram\n create actor C\n C->>C: x",
            "Line 3: the participant created on line 2 needs this message to go to it",
        ),
        (
            "sequenceDiagram\n A->>B: x\n create actor C",
            "Line 3: create and destroy each need a message after them",
        ),
        (
            "sequenceDiagram\n A->>B: x\n destroy B",
            "Line 3: create and destroy each need a message after them",
        ),
        (
            "sequenceDiagram\n destroy A\n A->>B: x",
            "Line 2: destroy names a participant not in the diagram",
        ),
        (
            "sequenceDiagram\n A->>B: x\n B->>C: x\n destroy A\n B->>C: y",
            "Line 5: the participant destroyed on line 4 needs this message to join it to another",
        ),
        (
            "sequenceDiagram\n A->>B: x\n destroy A\n A->>A: y",
            "Line 4: the participant destroyed on line 3 needs this message to join it to another",
        ),
        (
            "sequenceDiagram\n A->>B: x\n destroy B\n A->>B: y\n A->>B: z",
            "Line 5: a message joins a participant destroyed before it",
        ),
        (
            "sequenceDiagram\n A->>B: x\n destroy A\n A->>B: y\n A->>B: z",
            "Line 5: a message joins a participant destroyed before it",
        ),
        (
            "sequenceDiagram\n A->>B: x\n destroy B\n A->>B: y\n destroy B",
            "Line 5: destroy names a participant not in the diagram",
        ),
        (
            "sequenceDiagram\n actor A@{ type: robot }",
            "Line 2: a participant's @{ } holds a type (participant, actor, boundary, control, entity, database, collections, queue) and an alias, not 'type: robot'",
        ),
        (
            "sequenceDiagram\n actor A@{ alias: \"\" }",
            "Line 2: a participant's @{ } holds a type (participant, actor, boundary, control, entity, database, collections, queue) and an alias, not 'alias: \"\"'",
        ),
        (
            "sequenceDiagram\n actor A@{ type: actor",
            "Line 2: the participant's @{ is not closed",
        ),
        (
            "sequenceDiagram\n autonumber x",
            "Line 2: autonumber takes off, or a start and a step of up to 2 decimal places",
        ),
        (
            "sequenceDiagram\n autonumber 1 x",
            "Line 2: autonumber takes off, or a start and a step of up to 2 decimal places",
        ),
        (
            "sequenceDiagram\n autonumber 1 2 3",
            "Line 2: autonumber takes off, or a start and a step of up to 2 decimal places",
        ),
        (
            "sequenceDiagram\n autonumber 1.234",
            "Line 2: autonumber takes off, or a start and a step of up to 2 decimal places",
        ),
        (
            "sequenceDiagram\n autonumber 1234567890",
            "Line 2: autonumber takes off, or a start and a step of up to 2 decimal places",
        ),
        (
            "sequenceDiagram\n else",
            "Line 2: else is only read inside alt",
        ),
        (
            "sequenceDiagram\n alt\n and",
            "Line 3: and is only read inside par",
        ),
        (
            "sequenceDiagram\n par\n option",
            "Line 3: option is only read inside critical",
        ),
        ("sequenceDiagram\n end", "Line 2: end closes no block"),
        (
            "sequenceDiagram\n A->>B\n loop",
            "The loop block opened on line 3 is not closed",
        ),
        (
            "sequenceDiagram\n hello",
            "Line 2: 'hello' is not a statement this reads",
        ),
        (
            "sequenceDiagram\n A=>B",
            "Line 2: 'A=>B' is not a statement this reads",
        ),
        (
            "sequenceDiagram\n A-|B: x",
            "Line 2: 'A-|B: x' is not a statement this reads",
        ),
        (
            "sequenceDiagram\n Note A",
            "Line 2: a note is written Note over A: text",
        ),
        (
            "sequenceDiagram\n Note under A: x",
            "Line 2: a note is placed right of, left of or over a participant",
        ),
        (
            "sequenceDiagram\n Note right of A,B: x",
            "Line 2: a participant's name holds none of < > : , ; @ + () and starts with none of / \\ ( ) #, unlike 'A,B'",
        ),
        (
            "sequenceDiagram\n A->>(B): x",
            "Line 2: a participant's name holds none of < > : , ; @ + () and starts with none of / \\ ( ) #, unlike '(B)'",
        ),
        (
            "sequenceDiagram\n participant",
            "Line 2: a participant's name holds none of < > : , ; @ + () and starts with none of / \\ ( ) #, unlike ''",
        ),
        (
            "sequenceDiagram\n A()()->>B: x",
            "Line 2: a participant's name holds none of < > : , ; @ + () and starts with none of / \\ ( ) #, unlike 'A()'",
        ),
        (
            "sequenceDiagram\n par a\n and-gate->>B: x",
            "Line 3: Mermaid reads the and in 'and-gate' as a word of its own; name the participant another way",
        ),
        (
            "sequenceDiagram\n A->>#C: gone",
            "Line 2: a participant's name holds none of < > : , ; @ + () and starts with none of / \\ ( ) #, unlike '#C'",
        ),
        (
            "sequenceDiagram\n alt a\n else->>B: x",
            "Line 3: Mermaid reads else as the start of a new part of a block; name the participant another way",
        ),
        (
            "sequenceDiagram\n A->>proxy-Xds: x",
            "Line 2: Mermaid reads the -x in 'proxy-Xds' as part of an arrow; name the participant another way",
        ),
        (
            "sequenceDiagram\n A->>b--c: x",
            "Line 2: Mermaid reads the -- in 'b--c' as part of an arrow; name the participant another way",
        ),
        (
            "sequenceDiagram\n A->>b-)c: x",
            "Line 2: Mermaid reads the -) in 'b-)c' as part of an arrow; name the participant another way",
        ),
        (
            "sequenceDiagram\n A->>B-: x",
            "Line 2: Mermaid reads the - in 'B-' as part of an arrow; name the participant another way",
        ),
        (
            "sequenceDiagram\n participant -A",
            "Line 2: Mermaid reads the - in '-A' as part of an arrow; name the participant another way",
        ),
        (
            "sequenceDiagram\n participant Alice as",
            "Line 2: as needs text for Alice after it",
        ),
        (
            "sequenceDiagram\n A->>End User: x",
            "Line 2: Mermaid reads the End in 'End User' as a word of its own; name the participant another way",
        ),
        (
            "sequenceDiagram\n A->>loop-x: x",
            "Line 2: Mermaid reads the loop in 'loop-x' as a word of its own; name the participant another way",
        ),
        (
            "sequenceDiagram\n A->>Link Service: x",
            "Line 2: Mermaid reads the Link in 'Link Service' as a word of its own; name the participant another way",
        ),
        (
            "sequenceDiagram\n title",
            "Line 2: 'title' is not a statement this reads",
        ),
        (
            "sequenceDiagram\n A->>B: caf\u{4e2d}",
            "Line 2: \u{4e2d} (U+4E2D) cannot be written in ASCII",
        ),
    ] {
        assert_eq!(refused(source), error, "{source:?}");
    }
}

#[test]
fn sequence_diagrams_stay_within_the_limits() {
    let participants: String = (0..65).map(|i| format!("participant P{i}\n")).collect();
    assert_eq!(
        refused(&format!("sequenceDiagram\n{participants}")),
        "Line 66: a sequence diagram has at most 64 participants"
    );
    let messages = "A->>B\n".repeat(257);
    assert_eq!(
        refused(&format!("sequenceDiagram\n{messages}")),
        "Line 258: a sequence diagram has at most 256 messages, notes and block lines"
    );
    assert_eq!(
        refused(&format!("sequenceDiagram\n{}", "A->>B\n".repeat(251))),
        "The sequence diagram needs 12 columns by 257 rows; the limit is 512 by 256"
    );
    assert_eq!(
        refused(&format!("sequenceDiagram\nA->>B: {}", "x ".repeat(70_000))),
        "The sequence diagram needs 140007 columns by 8 rows; the limit is 512 by 256"
    );
    assert_eq!(
        refused(&" ".repeat(16 * 1024 * 1024 + 1)),
        "The sequence diagram exceeds the 16 MiB input limit"
    );
    // A box exactly as wide as the limit still fits.
    let widest = drawn(&format!(
        "sequenceDiagram\nparticipant A as {}",
        "w".repeat(508)
    ));
    assert!(widest.split('\n').all(|row| row.len() == 512), "{widest}");
}

#[test]
fn message_text_sits_beside_its_sender_clear_of_other_lifelines() {
    let source = "sequenceDiagram
  participant A
  participant B
  participant C
  A->>C: abc
  C-->>A: a reply wider than one gap";
    assert_eq!(
        drawn(source),
        [
            "+---+  +---+                        +---+",
            "| A |  | B |                        | C |",
            "+-+-+  +-+-+                        +-+-+",
            "  | abc  |                            |  ",
            "  |---------------------------------->|  ",
            "  |      | a reply wider than one gap |  ",
            "  |<..................................|  ",
            "+-+-+  +-+-+                        +-+-+",
            "| A |  | B |                        | C |",
            "+---+  +---+                        +---+",
        ]
        .join("\n")
    );
}

#[test]
fn entities_are_text_and_as_reads_in_any_case() {
    // `#59;` is a `;` inside the text, not the end of the statement; a `#` that starts no
    // entity stays as written.
    let source = "sequenceDiagram
  participant A AS Alice
  A->>B: first #59; still first; B->>A: C# #quot;q#quot; #35;
  Note over A: #lt;#gt;#amp;#semi;#colon;#num;#apos;#nbsp;.";
    assert_eq!(
        drawn(source),
        [
            "  +-------+               +---+",
            "  | Alice |               | B |",
            "  +---+---+               +-+-+",
            "      | first ; still first |  ",
            "      |-------------------->|  ",
            "      |      C# \"q\" #       |  ",
            "      |<--------------------|  ",
            "+-----+-----+               |  ",
            "| <>&;:#' . |               |  ",
            "+-----+-----+               |  ",
            "  +---+---+               +-+-+",
            "  | Alice |               | B |",
            "  +-------+               +---+",
        ]
        .join("\n")
    );
    // Mermaid draws a hexadecimal code as `&x3B;`, or as `#x3B` on a line whose `style` or
    // `classDef` rewrite drops its `;`, and one naming no character as U+FFFD.
    assert_eq!(
        refused("sequenceDiagram\n  A->>B: #x3B; #55296;"),
        "Line 2: write #x3B; in decimal; Mermaid draws no hexadecimal code as its character"
    );
    assert_eq!(
        refused("sequenceDiagram\n  A->>B: style x:#x3B;"),
        "Line 2: write #x3B; in decimal; Mermaid draws no hexadecimal code as its character"
    );
    // Mermaid's `style` and `classDef` rewrites drop the line's last `;`, turning `#59;` into
    // `#59` outside flowcharts too; ending the line with `;` keeps the entity intact.
    for source in [
        "sequenceDiagram\n  A->>B: style x:#59;",
        "sequenceDiagram\n  A->>B: style x:fill#59;",
        "sequenceDiagram\n  A->>B: classDef x:#quot;",
        "sequenceDiagram\n\tA->>B: style x:#59;",
        "sequenceDiagram\n  loop style x:#59;\n    A->>B: hi\n  end",
        "sequenceDiagram\n  A->>B: #59;; B->>A: style x:#59;",
        "sequenceDiagram\n\tA->>B: #59;; B->>A: style x:#59;",
        "stateDiagram-v2\n  A --> B : style x:#59;",
        "stateDiagram-v2\n  state \"style x:#a b;\" as A",
        "stateDiagram-v2\n  state \"style x:#;\" as A",
        "pie\n  title style x:#59;\n  \"A\" : 1",
        "pie\n  title style x:#a b;\n  \"A\" : 1",
        "pie\n  \"style x:#59;\" : 1",
        "architecture-beta\n  service api(server)[style x:#59;]",
        "architecture-beta\n  service api(server)[\"style x:#59;\"]",
        "sankey-beta\nstyle x:#59;,B,1",
        "sankey-beta\n\"style x:#59;\",B,1",
        "mindmap\n  root(style x:#59;)",
        "gitGraph\n  title style x:#59;\n  commit",
        "timeline\n  title style x:#59;\n  2024 : A",
        "gantt\n  title style x:#59;\n  section S\n  Task : a1, 2024-01-01, 1d",
        "gantt\n  title style x:#a b;\n  section S\n  Task : a1, 2024-01-01, 1d",
        "journey\n  title style x:#59;\n  Task: 5: Alice",
        "journey\n  style:5:#59;",
        "C4Context\n  Person(u, \"style x:#59;\")",
    ] {
        assert_eq!(
            mermaid(source).unwrap_err(),
            "Line 2: Mermaid's style or classDef rewrite drops the ; in this text; end the line with ;",
            "{source}"
        );
    }
    assert!(
        mermaid("stateDiagram-v2\n  A --> B : style x:#59; y;")
            .unwrap()
            .text()
            .contains("style x:; y")
    );
    assert_eq!(
        mermaid("```mermaid\nsequenceDiagram\n  A->>B: style x:#59;\n```").unwrap_err(),
        "Line 3: Mermaid's style or classDef rewrite drops the ; in this text; end the line with ;"
    );
    assert!(drawn("sequenceDiagram\n  A->>B: style x:#59;;").contains("style x:;"));
    assert!(drawn("sequenceDiagram\n\tA->>B: style x:#59;;").contains("style x:;"));
    assert!(drawn("sequenceDiagram\n  A->>B: style #59;").contains("style ;"));
    assert!(drawn("sequenceDiagram\n  A->>B: style: #59;").contains("style: ;"));
    assert!(drawn("sequenceDiagram\n\tA->>B: #59;; B->>A: style x:#59;;").contains("style x:;"));
    assert!(drawn("sequenceDiagram\n  loop foo#32;\n    A->>B: hi\n  end").contains("loop foo "));
    assert!(
        mermaid("stateDiagram-v2\n  A --> B : a#59;b; style A fill:#f9f;")
            .unwrap()
            .text()
            .contains("a;b")
    );
    assert!(
        mermaid("pie\n  \"#59;\" : 1 %% style x:#59;")
            .unwrap()
            .text()
            .contains(';')
    );
    assert!(
        mermaid("gitGraph\n  title #59; %% style x:#59;\n  commit")
            .unwrap()
            .text()
            .contains(';')
    );
    assert_eq!(
        refused("sequenceDiagram\n  A->>B: #55296;"),
        "Line 2: remove #55296;, which names no character (Mermaid draws U+FFFD)"
    );
    for entity in ["#8734;", "#heart;", "#x;"] {
        assert_eq!(
            refused(&format!("sequenceDiagram\n  A->>B: {entity}")),
            format!("Line 2: {entity} is not an entity for a printable ASCII character")
        );
    }
}

#[test]
fn mermaid_reads_the_diagram_type_from_the_first_statement() {
    for (source, error) in [
        (
            "",
            "The text is empty: a Mermaid diagram starts with flowchart, graph, sequenceDiagram, stateDiagram-v2, classDiagram, erDiagram, gantt, pie, gitGraph, timeline, journey, mindmap, block, architecture-beta, quadrantChart, xychart-beta, kanban, treemap-beta, packet-beta, treeView-beta, sankey-beta, info, radar-beta, requirementDiagram, ishikawa-beta, venn-beta, cynefin-beta, wardley-beta, C4Context, usecase-beta, eventmodeling, swimlane-beta, agentflow, railroad-beta or zenuml",
        ),
        (
            "```mermaid\n```",
            "The text is empty: a Mermaid diagram starts with flowchart, graph, sequenceDiagram, stateDiagram-v2, classDiagram, erDiagram, gantt, pie, gitGraph, timeline, journey, mindmap, block, architecture-beta, quadrantChart, xychart-beta, kanban, treemap-beta, packet-beta, treeView-beta, sankey-beta, info, radar-beta, requirementDiagram, ishikawa-beta, venn-beta, cynefin-beta, wardley-beta, C4Context, usecase-beta, eventmodeling, swimlane-beta, agentflow, railroad-beta or zenuml",
        ),
        (
            "\nunknownDiagram",
            "Line 2: a Mermaid diagram starts with flowchart, graph, sequenceDiagram, stateDiagram-v2, classDiagram, erDiagram, gantt, pie, gitGraph, timeline, journey, mindmap, block, architecture-beta, quadrantChart, xychart-beta, kanban, treemap-beta, packet-beta, treeView-beta, sankey-beta, info, radar-beta, requirementDiagram, ishikawa-beta, venn-beta, cynefin-beta, wardley-beta, C4Context, usecase-beta, eventmodeling, swimlane-beta, agentflow, railroad-beta or zenuml",
        ),
        (
            "unknownDiagram",
            "Line 1: a Mermaid diagram starts with flowchart, graph, sequenceDiagram, stateDiagram-v2, classDiagram, erDiagram, gantt, pie, gitGraph, timeline, journey, mindmap, block, architecture-beta, quadrantChart, xychart-beta, kanban, treemap-beta, packet-beta, treeView-beta, sankey-beta, info, radar-beta, requirementDiagram, ishikawa-beta, venn-beta, cynefin-beta, wardley-beta, C4Context, usecase-beta, eventmodeling, swimlane-beta, agentflow, railroad-beta or zenuml",
        ),
        // A bad character or fence is reported before the type, with its line.
        (
            "caf\u{4e2d}",
            "Line 1: \u{4e2d} (U+4E2D) cannot be written in ASCII",
        ),
        ("```rust\n```", "Line 1: only a mermaid code block is read"),
        (
            "```mermaid",
            "The code block opened on line 1 is not closed",
        ),
        ("```\n```\nmore", "Line 3: text after the code block"),
        // Other text keeps the flowchart reader's own error.
        (
            "A-->B",
            "Line 1: a flowchart starts with flowchart or graph and a direction",
        ),
    ] {
        assert_eq!(mermaid(source).unwrap_err(), error, "{source:?}");
    }
    assert_eq!(
        mermaid("%% c\nflowchart LR\nA-->B").unwrap().text(),
        "+---+ +---+\n| A +>| B |\n+---+ +---+"
    );
    assert_eq!(
        mermaid("graph TD; A-->B").unwrap().text(),
        "+---+\n| A |\n+-+-+\n  v  \n+---+\n| B |\n+---+"
    );
}

#[test]
fn text_breaks_at_br_tags() {
    // Mermaid's own example, shortened.
    let source = "sequenceDiagram
  participant A as Alice<br/>Johnson
  A->>B: Hello,<br>how are you?
  Note over A,B: A typical<BR />interaction
  loop Every<br/>day
    B->>B: rest<br/>well
  end";
    assert_eq!(
        drawn(source),
        [
            "  +---------+       +---+        ",
            "  |  Alice  |       | B |        ",
            "  | Johnson |       |   |        ",
            "  +----+----+       +-+-+        ",
            "       |    Hello,    |          ",
            "       | how are you? |          ",
            "       |------------->|          ",
            "     +-+--------------+-+        ",
            "     |    A typical     |        ",
            "     |   interaction    |        ",
            "     +-+--------------+-+        ",
            "+-[loop Every day]--------------+",
            "|      |              |--+ rest |",
            "|      |              |  | well |",
            "|      |              |<-+      |",
            "+-------------------------------+",
            "  +----+----+       +-+-+        ",
            "  |  Alice  |       | B |        ",
            "  | Johnson |       |   |        ",
            "  +---------+       +---+        ",
        ]
        .join("\n")
    );
    // An entity code for `<` keeps the tag as text.
    let kept = drawn("sequenceDiagram\n  A->>B: a#lt;br>b");
    assert!(kept.contains("a<br>b"), "{kept}");
    // ZenUML breaks its messages alone.
    let zenuml = mermaid("zenuml\n  A->B: a<br>b\n  if(c<br>d) {\n    A->B: e\n  }").unwrap();
    let zenuml = zenuml.text();
    assert!(
        zenuml.contains("|  b   |") && zenuml.contains("[alt c d]"),
        "{zenuml}"
    );
    // A width limit wraps each line on its own.
    let narrow = apollinaire_ascii::diagram::mermaid_with_max_width(
        "sequenceDiagram\n  A->>B: one two three<br/>four",
        18,
    )
    .unwrap()
    .text();
    assert!(!narrow.contains("three four"), "{narrow}");
    assert_eq!(
        refused(&format!("sequenceDiagram\n  A->>B: {}", "<br>".repeat(257))),
        "Line 2: the text needs more than 256 rows"
    );
}

#[test]
fn participant_names_may_hold_spaces_and_punctuation() {
    let short = "sequenceDiagram\nparticipant A as NAME\nA->>B: x\nactivate A\nNote over A,B: y";
    for name in [
        "John Doe",
        "zenoh-bridge",
        "API (v2)",
        "C#",
        "a/b.c",
        "Usu\u{e1}rio",
        "Link-up",
        "Ending",
        "Loop",
    ] {
        let drawn_name = name.replace('\u{e1}', "a");
        let short = sequence(&short.replace("NAME", &drawn_name)).unwrap();
        let long = format!(
            "sequenceDiagram\nparticipant {name}\n{name}->>B: x\nactivate {name}\nNote over {name},B: y"
        );
        assert_eq!(mermaid(&long).unwrap().text(), short.text(), "{name}");
    }
    // `as` follows a name of 1 word only, and may give one that is already there other text.
    let text = sequence("sequenceDiagram\nactor My API as x\nB->>B: y\nactor B as Bob").unwrap();
    assert!(
        text.text().contains("| My API as x |  | Bob |"),
        "{}",
        text.text()
    );
    // The text of a name that nothing can be drawn for comes from `as`.
    let alias = mermaid("sequenceDiagram\nactor \u{1f464} as User\n\u{1f464}->>B: y").unwrap();
    assert!(alias.text().contains("| User |  | B |"), "{}", alias.text());
}

#[test]
fn a_title_is_drawn_above_the_diagram() {
    let plain = sequence("sequenceDiagram\nA->>B: x").unwrap().text();
    for title in ["title", "Title:"] {
        let titled = sequence(&format!("sequenceDiagram\n{title} Sign in\nA->>B: x")).unwrap();
        let (first, rest) = titled
            .text()
            .split_once('\n')
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
            .unwrap();
        assert_eq!(
            (first.trim_end(), rest.as_str()),
            ("Sign in", plain.as_str())
        );
    }
    let narrow = mermaid_with_max_width("sequenceDiagram\ntitle A B\nA->>B: x", 12).unwrap();
    assert!(narrow.width() <= 12);
}

#[test]
fn golden_sequences() {
    mermaid_support::golden("sequence", 3, None);
}

#[test]
fn a_box_keeps_the_text_after_its_colour() {
    let titled = |title: &str| {
        drawn(&format!(
            "sequenceDiagram\nbox {title}\nactor A\nend\nA->>A: x"
        ))
    };
    for (written, title) in [
        ("aqua Group", "Group"),
        ("DarkSlateGrey Group", "Group"),
        ("LightGray", ""),
        ("transparent Group", "Group"),
        ("rgb(1, 2, 3) Group", "Group"),
        ("rgba(1, 2, 3, 0.5) Group", "Group"),
        ("rgb(10%,20%,30%)Group", "Group"),
        ("rgb(1 2 3 / 0.5) Group", "Group"),
        ("hsl(1, 2%, 3%)", ""),
        ("hsla(1, 2%, 3%, 1) Group", "Group"),
        ("hsl(120deg 2% 3%) Group", "Group"),
        ("wrap: Core", "Core"),
        ("Aqua nowrap:Core", "Core"),
        ("#f0f Team", ""),
        ("Team #1 now", "Team"),
        ("Team #35; now", "Team # now"),
        // Mermaid reads no colour in these.
        ("RGB(1, 2, 3) Group", "RGB(1, 2, 3) Group"),
        ("rgb (1, 2, 3) Group", "rgb (1, 2, 3) Group"),
        ("rgb(1, 2) Group", "rgb(1, 2) Group"),
        ("rgb(1, 2, 3, 4, 5) Group", "rgb(1, 2, 3, 4, 5) Group"),
        ("rgb(1, 2, x) Group", "rgb(1, 2, x) Group"),
        ("rgb(1, 2, 3) Group (core)", "rgb(1, 2, 3) Group (core)"),
        ("hsl(120, 50, 50) Group", "hsl(120, 50, 50) Group"),
        ("hsl(x, 5%, 5%) Group", "hsl(x, 5%, 5%) Group"),
        ("hsla(1, 5%, 5%, x) Group", "hsla(1, 5%, 5%, x) Group"),
        ("hue(1, 2, 3) Group", "hue(1, 2, 3) Group"),
        // Words that only start like a colour or a function are text.
        ("Redder Group", "\"Redder Group"),
        ("red_team", "\"red_team"),
        ("rgb Group", "\"rgb Group"),
        ("Group (two)", "\"Group (two)"),
        ("Group two)", "Group two)"),
    ] {
        let title = title.trim_start_matches('"');
        let chart = titled(written);
        let top = chart.lines().next().unwrap().trim();
        if title.is_empty() {
            assert!(
                top.bytes().all(|b| b"+-".contains(&b)),
                "{written}\n{chart}"
            );
        } else {
            assert!(
                top.starts_with(&format!("+- {title} -")),
                "{written}\n{chart}"
            );
        }
    }
}

#[test]
fn a_zero_in_autonumber_changes_nothing() {
    for (written, numbers) in [
        ("0", ["1. x", "2. y"]),
        ("0 10", ["1. x", "11. y"]),
        ("5 0", ["5. x", "6. y"]),
        ("5 2", ["5. x", "7. y"]),
    ] {
        let chart = drawn(&format!(
            "sequenceDiagram\nautonumber {written}\nA->>B: x\nA->>B: y"
        ));
        for number in numbers {
            assert!(chart.contains(number), "{written}: {chart}");
        }
    }
}

#[test]
fn a_box_holds_only_lines_that_name_participants() {
    let chart = drawn("sequenceDiagram\nbox T\nparticipant B\nparticipant B as Bee\nend\nB->>B: x");
    assert!(chart.contains("| Bee |"), "{chart}");
    assert_eq!(
        refused("sequenceDiagram\nbox T\ncreate participant A\nend\nB->>A: x"),
        "Line 3: only participants go in a box; put end before 'create participant A'"
    );
}

#[test]
fn messages_before_autonumber_count_towards_its_numbers() {
    let numbers = |body: &str| {
        drawn(&format!("sequenceDiagram\n{body}"))
            .lines()
            .filter_map(|row| row.split_once(". m").map(|(number, _)| number.to_owned()))
            .map(|number| number.trim_start_matches([' ', '|']).to_owned())
            .collect::<Vec<_>>()
    };
    let m = "A->>B: m\n";
    for (body, expected) in [
        (format!("{m}{m}autonumber\n{m}{m}"), &["3", "4"][..]),
        (format!("autonumber 7\n{m}{m}"), &["7", "8"]),
        (
            format!("autonumber .5 .25\n{m}{m}{m}"),
            &["0.5", "0.75", "1"],
        ),
        (format!("autonumber 1.10 0.1\n{m}{m}"), &["1.1", "1.2"]),
        (format!("autonumber 1.05 2\n{m}{m}"), &["1.05", "3.05"]),
        (
            format!("autonumber 10 10\n{m}autonumber OFF\n{m}autonumber\n{m}"),
            &["10", "30"],
        ),
    ] {
        assert_eq!(numbers(&body), expected, "{body}");
    }
}

#[test]
fn the_box_of_a_participant_made_or_ended_by_a_message_stands_clear_of_it() {
    let trimmed = |source: &str| {
        let chart = drawn(source);
        let rows: Vec<&str> = chart.lines().map(str::trim_end).collect();
        rows.join("\n")
    };
    // On the left of the sender, the message stops at the box.
    assert_eq!(
        trimmed(
            "sequenceDiagram\nparticipant A\nparticipant B\nB->>A: one\ndestroy A\nB-xA: bye\nB->>B: x"
        ),
        "\
+---+   +---+
| A |   | B |
+-+-+   +-+-+
  |  one  |
  |<------|
+-+-+ bye |
| A |x----|
+---+     |
          |--+ x
          |  |
          |<-+
        +-+-+
        | B |
        +---+"
    );
    // A box taller than the message's text has the rows it needs.
    assert_eq!(
        trimmed(
            "sequenceDiagram\nparticipant A\nA->>A: hi\ncreate participant B as One<br>Two<br>Three\nA->>B: go\nB->>A: ok"
        ),
        "\
+---+
|   |
| A |
|   |
+-+-+
  |--+ hi
  |  |
  |<-+
  |        +-------+
  |   go   |  One  |
  |------->|  Two  |
  |        | Three |
  |        +---+---+
  |     ok     |
  |<-----------|
+-+-+      +---+---+
|   |      |  One  |
| A |      |  Two  |
|   |      | Three |
+---+      +-------+"
    );
}

#[test]
fn a_menu_line_needs_its_colon() {
    assert!(drawn("sequenceDiagram\nlink A: Home @ https://a.b\nA->>B: x").contains("| A |"));
    let error = refused("sequenceDiagram\nlink A\nA->>B: x");
    assert!(error.starts_with("Line 2: "), "{error}");
}
