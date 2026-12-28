// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid sequence diagrams: participants, messages, notes, blocks and the limits.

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
            "Line 2: box is not supported",
        ),
        (
            "sequenceDiagram\n autonumber 5",
            "Line 2: autonumber is not supported",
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
            "sequenceDiagram\n A-|/B: x",
            "Line 2: 'A-|/B: x' is not a statement this reads",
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
            "sequenceDiagram\n A()->>B: x",
            "Line 2: a participant's name holds none of < > : , ; @ + () and starts with none of / \\ ( ) #, unlike 'A()'",
        ),
        (
            "sequenceDiagram\n par a\n and-gate->>B: x",
            "Line 3: Mermaid reads the and in 'and-gate' as a word of its own; name the participant another way",
        ),
        (
            "sequenceDiagram\n #A->>C: gone",
            "Line 2: a participant's name holds none of < > : , ; @ + () and starts with none of / \\ ( ) #, unlike '#A'",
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
            "sequenceDiagram\n A->>B: caf\u{42d}",
            "Line 2: \u{42d} (U+042D) cannot be written in ASCII",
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
        refused(&format!("sequenceDiagram\nA->>B: {}", "x".repeat(510))),
        "The sequence diagram needs 518 columns by 8 rows; the limit is 512 by 256"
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
            "caf\u{42d}",
            "Line 1: \u{42d} (U+042D) cannot be written in ASCII",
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
    B->>B: rest</br>well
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
    // ZenUML shows the tag.
    let zenuml = mermaid("zenuml\n  A->B: a<br>b\n  if(c<br>d) {\n    A->B: e\n  }").unwrap();
    let zenuml = zenuml.text();
    assert!(
        zenuml.contains("a<br>b") && zenuml.contains("[alt c<br>d]"),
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
