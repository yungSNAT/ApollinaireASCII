// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use crate::mermaid_support::{self, rows};

use apollinaire_ascii::diagram::{flowchart, mermaid_with_max_width};
use std::fmt::Write;

fn drawn(source: &str) -> String {
    flowchart(source)
        .unwrap_or_else(|error| panic!("{error}\n{source}"))
        .text()
}

#[test]
fn golden_subgraphs() {
    mermaid_support::golden("subgraph", 19, None);
}

#[test]
fn subgraphs_hold_the_nodes_mermaid_puts_in_them() {
    for (written, plain) in [
        // The first subgraph to end keeps a node that both name.
        (
            "subgraph one\nA\nend\nsubgraph two\nA --> B\nend",
            "subgraph one\nA\nend\nsubgraph two\nB\nend\nA --> B",
        ),
        (
            "subgraph one\nsubgraph two\nA\nend\nA --> B\nend",
            "subgraph one\nsubgraph two\nA\nend\nB\nend\nA --> B",
        ),
        // A link inside a subgraph names both of its ends.
        (
            "A --> B\nsubgraph one\nB --> C\nend",
            "A --> B\nsubgraph one\nB\nC\nend\nB --> C",
        ),
        // Naming a subgraph in another nests it, before or after it is written.
        (
            "subgraph one\nA\nend\nsubgraph two\none\nB\nend",
            "subgraph two\nsubgraph one\nA\nend\nB\nend",
        ),
        // A subgraph written twice keeps its first title and direction and gains nodes.
        (
            "subgraph one [T]\ndirection LR\nA --> B\nend\nsubgraph one [U]\ndirection TB\nC\nend",
            "subgraph one [T]\ndirection LR\nA --> B\nC\nend",
        ),
        // A title with a space in it is no id, and the subgraph is named by its place.
        (
            "subgraph Two words\nA\nend\nsubGraph0 --> B",
            "subgraph subGraph0 [Two words]\nA\nend\nsubGraph0 --> B",
        ),
        (
            "subgraph \"one\" \nA\nend\nsubGraph0 --> B",
            "subgraph subGraph0 [one]\nA\nend\nsubGraph0 --> B",
        ),
        (
            "subgraph one\t\nA\nend\nsubGraph0 --> B",
            "subgraph subGraph0 [one]\nA\nend\nsubGraph0 --> B",
        ),
        (
            "subgraph Two words\nA\nend\nsubgraph More words\nB\nend\nsubgraph Last words\nC\nend\nsubGraph2 --> D",
            "subgraph Two words\nA\nend\nsubgraph More words\nB\nend\nsubgraph last [Last words]\nC\nend\nlast --> D",
        ),
        // Without one, the title is the id.
        (
            "subgraph   \"one\"\nA\nend\none --> B",
            "subgraph one\nA\nend\none --> B",
        ),
        // The subgraph's title stands over text given to its id as a node.
        (
            "subgraph one [T]\nA\nend\none[Box] --> B",
            "subgraph one [T]\nA\nend\none --> B",
        ),
        ("subgraph one; A; end; B", "subgraph one\nA\nend\nB"),
        ("subgraph one\nA\nend B", "subgraph one\nA\nend\nB"),
        // Mermaid keeps the last direction, and TD is TB.
        (
            "subgraph one\ndirection LR\ndirection TD\nA --> B\nend",
            "subgraph one\ndirection TB\nA --> B\nend",
        ),
    ] {
        let (written, plain) = (
            format!("flowchart TD\n{written}"),
            format!("flowchart TD\n{plain}"),
        );
        assert_eq!(drawn(&written), drawn(&plain), "{written}");
    }
}

#[test]
fn the_words_of_a_subgraph_name_nodes_before_a_link() {
    for word in ["direction", "click"] {
        let source = format!("graph TD\nsubgraph one\n{word}-->B\nend");
        let named = format!("graph TD\nsubgraph one\nA[{word}]-->B\nend");
        assert_eq!(drawn(&source), drawn(&named), "{source}");
    }
}

#[test]
fn a_subgraph_runs_across_its_chart_unless_a_link_reaches_into_it() {
    let row = "+---+ +---+";
    for (chart, body, across) in [
        ("TD", "A --> B\nend", true),
        ("LR", "A --> B\nend", false),
        ("TD", "direction TB\nA --> B\nend", false),
        ("LR", "direction LR\nA --> B\nend", true),
        // A link to the frame leaves the direction alone; one to a node inside does not.
        ("TD", "direction LR\nA --> B\nend\nC --> one", true),
        ("TD", "direction LR\nA --> B\nend\nC --> A", false),
    ] {
        let source = format!("flowchart {chart}\nsubgraph one\n{body}");
        assert_eq!(drawn(&source).contains(row), across, "{source}");
    }
}

#[test]
fn subgraphs_refuse_what_they_cannot_draw_with_its_line() {
    for (source, error) in [
        ("subgraph one", "Line 2: the subgraph has no end"),
        (
            "subgraph one\nsubgraph two\nend",
            "Line 2: the subgraph has no end",
        ),
        ("end", "Line 2: end closes no subgraph"),
        ("subgraph", "Line 2: a subgraph needs a title"),
        ("subgraph [T]\nend", "Line 2: a subgraph needs a title"),
        (
            "subgraph \"one",
            "Line 2: the subgraph's title at column 10 is not closed",
        ),
        (
            "subgraph \"`**one**`\"",
            "Line 2: a Markdown string is read only when each line starts with a letter or ( and holds no Markdown",
        ),
        (
            "subgraph one [T",
            "Line 2: the shape at column 14 is not closed",
        ),
        ("subgraph one [T] U", "Line 2: unexpected text at column 18"),
        (
            "subgraph one [[T]]",
            "Line 2: a subgraph's title goes in one pair of square brackets",
        ),
        (
            "subgraph a (b)",
            "Line 2: a subgraph's title holding ( needs double quotes",
        ),
        (
            "subgraph a -- b",
            "Line 2: a subgraph's title holding -- needs double quotes",
        ),
        (
            "subgraph a -.b",
            "Line 2: a subgraph's title holding -. needs double quotes",
        ),
        (
            "subgraph a:::b",
            "Line 2: a subgraph's title holding ::: needs double quotes",
        ),
        (
            "subgraph the end",
            "Line 2: a subgraph's title holding end needs double quotes",
        ),
        (
            "subgraph a:end",
            "Line 2: a subgraph's title holding end needs double quotes",
        ),
        (
            "subgraph my click b",
            "Line 2: a subgraph's title holding click needs double quotes",
        ),
        (
            "subgraph call me",
            "Line 2: a subgraph's title holding call needs double quotes",
        ),
        (
            "subgraph a href",
            "Line 2: a subgraph's title holding href needs double quotes",
        ),
        (
            "subgraph the default path",
            "Line 2: a subgraph's title holding default needs double quotes",
        ),
        // Mermaid reads a word on its own after a digit or some marks too.
        (
            "subgraph step #1end",
            "Line 2: a subgraph's title holding end needs double quotes",
        ),
        (
            "subgraph C#; A; end",
            "Line 2: a subgraph's title holding # needs double quotes",
        ),
        (
            "subgraph a\tb",
            "Line 2: a subgraph's title holding \\t needs double quotes",
        ),
        (
            "subgraph one\ndirection XX\nend",
            "Line 3: the direction XX is not one of TD, TB, BT, LR or RL",
        ),
        (
            "subgraph one\ndirection LR A\nend",
            "Line 3: unexpected text after direction LR",
        ),
        (
            "subgraph one\nclick A go\nend",
            "Line 3: click is not supported",
        ),
        (
            "subgraph one\nA\nend\none --> one",
            "Line 5: a link from a subgraph to itself is not drawn",
        ),
        (
            "subgraph one\ntwo\nend\nsubgraph two\none\nend",
            "The subgraph two is inside itself",
        ),
        // One that is only inside such a pair is not blamed.
        (
            "subgraph x\nA\nend\nsubgraph one\nx\ntwo\nend\nsubgraph two\none\nend",
            "The subgraph one is inside itself",
        ),
    ] {
        assert_eq!(
            flowchart(&format!("graph TD\n{source}")).unwrap_err(),
            error,
            "{source}"
        );
    }
    let wide = format!("graph TD\nsubgraph one [{}]\nA\nend", "x".repeat(520));
    assert_eq!(
        flowchart(&wide).unwrap_err(),
        "The subgraph needs 526 columns by 5 rows; the limit is 512 by 256"
    );
    // The words that need quotes only as whole words, and only where Mermaid takes them.
    for title in [
        "the end user",
        "back-end",
        "defaults",
        "a#end",
        "clicks",
        "C#",
        "100% of a.b/c",
        "\"click (me) end\"",
    ] {
        let source = format!("graph TD\nsubgraph {title}\nA\nend");
        let title = title.trim_matches('"');
        assert!(
            drawn(&source).contains(&format!("+- {title} -")),
            "{source}"
        );
    }
}

#[test]
fn subgraphs_nest_11_deep() {
    let nested = |deep: usize| {
        let opened: String = (0..deep).fold(String::new(), |mut all, i| {
            writeln!(all, "subgraph g{i}x").unwrap();
            all
        });
        format!("graph TD\n{opened}A\n{}", "end\n".repeat(deep))
    };
    let picture = drawn(&nested(11));
    assert!(
        (0..11).all(|i| picture.contains(&format!("- g{i}x -"))),
        "{picture}"
    );
    assert_eq!(
        flowchart(&nested(12)).unwrap_err(),
        "Line 13: subgraphs nest at most 11 deep"
    );
    // Naming groups inside one another nests them just as deep.
    let mut named = String::from("graph TD\n");
    for i in 0..12 {
        writeln!(named, "subgraph g{i}\ng{}\nend", i + 1).unwrap();
    }
    named += "subgraph g12\nA\nend";
    assert_eq!(
        flowchart(&named).unwrap_err(),
        "Subgraphs nest at most 11 deep"
    );
}

/// A box or frame in a drawing: its left, top, right and bottom.
type Edges = (usize, usize, usize, usize);

fn inside(a: Edges, b: Edges) -> bool {
    b.0 < a.0 && b.1 < a.1 && a.2 < b.2 && a.3 < b.3
}

/// The place in `rows` of `text`, which must be there exactly once.
fn place(rows: &[String], text: &str) -> (usize, usize) {
    let found: Vec<(usize, usize)> = rows
        .iter()
        .enumerate()
        .flat_map(|(y, row)| row.match_indices(text).map(move |(x, _)| (x, y)))
        .collect();
    assert_eq!(found.len(), 1, "{text} in\n{}", rows.join("\n"));
    found[0]
}

/// Whether the mark at `x`, `y` is one of `marks`.
fn is(rows: &[String], x: usize, y: usize, marks: &[u8]) -> bool {
    rows.get(y)
        .and_then(|row| row.as_bytes().get(x))
        .is_some_and(|b| marks.contains(b))
}

/// The frame whose top border holds the title at `x`, `y`.
fn frame_at(rows: &[String], x: usize, y: usize) -> Edges {
    let mut left = x - 2;
    while left > 0 && is(rows, left - 1, y, b"-+") {
        left -= 1;
    }
    let mut right = x + rows[y][x..].find(' ').unwrap() + 1;
    while is(rows, right + 1, y, b"-+") {
        right += 1;
    }
    let mut bottom = y;
    while is(rows, left, bottom + 1, b"|+") {
        bottom += 1;
    }
    (left, y, right, bottom)
}

/// The box round the text at `x`, `y`.
fn box_at(rows: &[String], x: usize, y: usize) -> Edges {
    let left = rows[y][..x].rfind(['|', '+']).unwrap();
    let right = x + rows[y][x..].find(['|', '+']).unwrap();
    let mut top = y;
    while top > 0 && is(rows, left, top - 1, b"|+") {
        top -= 1;
    }
    let mut bottom = y;
    while is(rows, left, bottom + 1, b"|+") {
        bottom += 1;
    }
    (left, top, right, bottom)
}

/// How many arrowheads point at a box from outside, and how many `+` its sides hold.
fn link_ends(rows: &[String], (left, top, right, bottom): Edges) -> (usize, usize) {
    let mut ends = (0, 0);
    let mut side = |x: usize, y: usize, outside: (Option<usize>, Option<usize>), head: u8| {
        if let (Some(a), Some(b)) = outside {
            ends.0 += usize::from(is(rows, a, b, &[head]));
        }
        ends.1 += usize::from(is(rows, x, y, b"+"));
    };
    for x in left + 1..right {
        side(x, top, (Some(x), top.checked_sub(1)), b'v');
        side(x, bottom, (Some(x), Some(bottom + 1)), b'^');
    }
    for y in top + 1..bottom {
        side(left, y, (left.checked_sub(1), Some(y)), b'>');
        side(right, y, (Some(right + 1), Some(y)), b'<');
    }
    ends
}

#[test]
fn random_subgraphs_frame_their_own_nodes_and_join_every_link() {
    let mut state = 7_u64;
    let mut next = |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % below
    };
    for _ in 0..300 {
        let (nodes, groups) = (2 + next(8), 1 + next(4));
        // Each group is in an earlier one or in none, and so is each node.
        let around: Vec<usize> = (0..groups).map(|i| next(i + 1)).collect();
        let home: Vec<usize> = (0..nodes).map(|_| next(groups + 1)).collect();
        let mut source = format!("flowchart {}\n", ["TD", "BT", "LR", "RL"][next(4)]);
        for (i, parent) in around.iter().enumerate() {
            writeln!(source, "subgraph g{i}x\nN{i}G[n{i}g]").unwrap();
            for (node, _) in home.iter().enumerate().filter(|(_, home)| **home == i + 1) {
                writeln!(source, "N{node}[n{node}z]").unwrap();
            }
            source += "end\n";
            if *parent > 0 {
                writeln!(source, "subgraph g{}x\ng{i}x\nend", parent - 1).unwrap();
            }
        }
        for (node, _) in home.iter().enumerate().filter(|(_, home)| **home == 0) {
            writeln!(source, "N{node}[n{node}z]").unwrap();
        }
        // How many links point at each node and each frame, and how many leave each node.
        let (mut into, mut out) = (vec![0; nodes], vec![0; nodes]);
        let mut into_frame = vec![0; groups];
        for link in 0..next(nodes + 3) {
            let (from, to) = (next(nodes), next(nodes));
            if from != to {
                let text = if next(4) == 0 {
                    format!("|t{link}t|")
                } else {
                    String::new()
                };
                writeln!(source, "N{from} -->{text} N{to}").unwrap();
                out[from] += 1;
                into[to] += 1;
            }
        }
        for (node, home) in home.iter().enumerate().take(next(3)) {
            // A link to a frame, from a node outside it.
            if *home == 0 {
                let group = next(groups);
                writeln!(source, "N{node} --> g{group}x").unwrap();
                out[node] += 1;
                into_frame[group] += 1;
            }
        }
        let rows = rows(flowchart(&source).unwrap_or_else(|error| panic!("{error}\n{source}")));
        let picture = rows.join("\n");
        let frames: Vec<Edges> = (0..groups)
            .map(|i| {
                let (x, y) = place(&rows, &format!("g{i}x"));
                frame_at(&rows, x, y)
            })
            .collect();
        for (node, home) in home.iter().enumerate() {
            let (x, y) = place(&rows, &format!("n{node}z"));
            assert_eq!(
                link_ends(&rows, box_at(&rows, x, y)),
                (into[node], out[node]),
                "links at n{node}z\n{source}\n{picture}"
            );
            // The groups the node is in, from its own outwards.
            let own: Vec<usize> =
                std::iter::successors(home.checked_sub(1), |&i| around[i].checked_sub(1)).collect();
            for (i, frame) in frames.iter().enumerate() {
                assert_eq!(
                    inside((x, y, x + 2, y), *frame),
                    own.contains(&i),
                    "n{node}z and g{i}x\n{source}\n{picture}"
                );
            }
        }
        for (i, frame) in frames.iter().enumerate() {
            assert_eq!(
                link_ends(&rows, *frame).0,
                into_frame[i],
                "links at g{i}x\n{source}\n{picture}"
            );
        }
        for text in source.split('|').skip(1).step_by(2) {
            place(&rows, text);
        }
    }
}

#[test]
fn subgraphs_fit_a_width_or_say_they_cannot() {
    // A group laid out across turns down the chart before any text is wrapped.
    let turned = |direction: &str| {
        format!("graph TD\nsubgraph one\n{direction}\nA[Some words] --> B[More words]\nend")
    };
    assert_eq!(
        mermaid_with_max_width(&turned(""), 20).unwrap().text(),
        drawn(&turned("direction TB"))
    );
    let source = "flowchart LR\nsubgraph one [A long title here]\nA[Some words to wrap] --> B[More words]\nend\nB -->|and a label| C[Outside of it]";
    let wide = flowchart(source).unwrap().width();
    for limit in [wide, 60, 40, 30] {
        let frame = mermaid_with_max_width(source, limit).unwrap();
        assert!(frame.width() <= limit, "{limit}:\n{}", frame.text());
    }
    assert_eq!(
        mermaid_with_max_width(source, wide).unwrap().text(),
        drawn(source)
    );
    assert!(
        mermaid_with_max_width(source, 5)
            .unwrap_err()
            .contains("cannot fit"),
    );
}
