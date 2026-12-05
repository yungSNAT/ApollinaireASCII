// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use apollinaire_ascii::{
    Frame, MAX_INPUT_BYTES, MAX_WIDTH,
    diagram::{architecture, mermaid, mermaid_with_max_width},
};
use std::{fs, path::Path};

/// Each `tests/fixtures/architecture/*.mmd` drawn matches the `.txt` beside it. A `%% max-width: N`
/// first line draws it within N columns. `BLESS=1` rewrites the expected files.
#[test]
fn architecture_fixtures_match_their_golden_drawings() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/architecture");
    let mut checked = 0;
    for entry in fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "mmd") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let width = source
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("%% max-width: "))
            .map(|n| n.trim().parse::<usize>().unwrap());
        let frame = match width {
            Some(width) => mermaid_with_max_width(&source, width),
            None => mermaid(&source),
        }
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let drawn = frame.text() + "\n";
        assert!(drawn.bytes().all(|b| b == b'\n' || (32..=126).contains(&b)));
        if let Some(width) = width {
            assert!(frame.width() <= width, "{}:\n{drawn}", path.display());
        }
        let golden = path.with_extension("txt");
        if std::env::var_os("BLESS").is_some() {
            fs::write(&golden, &drawn).unwrap();
        }
        let expected = fs::read_to_string(&golden)
            .unwrap_or_else(|error| panic!("{}: {error}", golden.display()))
            .replace("\r\n", "\n");
        assert_eq!(drawn, expected, "{}", path.display());
        checked += 1;
    }
    assert_eq!(checked, 3);
}

fn assert_ascii(frame: &Frame) {
    assert!(frame.cells().iter().all(|b| (32..=126).contains(b)));
    assert!(
        frame
            .text()
            .bytes()
            .all(|b| b == b'\n' || (32..=126).contains(&b))
    );
}

#[test]
fn architecture_supports_groups_junctions_align_and_ports() {
    let source = "\
```mermaid
%%{init:
  {\"theme\": \"base\"}
}%%
architecture-beta title Platform Topology
  %%{init: {\"look\": \"classic\"}}%%
  accTitle: Architecture #quot;V1#quot;
  accDescr: Overview
  accDescr {
    multi
    line
  }
  group outer[Outer Zone]
  group inner(cloud) in outer
  group blank
  service s1 'DB'[\"Quoted \\\"Svc\\\" \\\\\"] in inner %% trailing comment
  service s2['Single \\'ok\\' \\z %% keep'] in inner
  service s3
  junction j1 in outer
  service s4 in outer
  s1:R <-- L:s2
  s2:B <--> T:s1
  s1:L -- L:s2
  s2:T -- T:s4
  s2:R -[ok]-> L:j1
  j1:B --> T:s3
  s4{group}:R --> L:s3
  align row s1 s2 s3 s4
  align column s1 s4
  service d1
  service d2
  service d3
  service d4
  service d5
  service d6
  service d7
  d1:R -- L:d2
  d2:R -- L:d3
  d3:R -- L:d4
  d4:R -- L:d5
  d5:R -- L:d6
  d6:R -- L:d7
  d1:R -- L:d3
  d1:R -- L:d4
  d1:R -- L:d5
```";
    let frame = architecture(source).unwrap();
    assert_ascii(&frame);
    let text = frame.text();
    assert!(text.contains("Platform Topology"), "{text}");
    assert!(text.contains("Quoted \"Svc\" \\"), "{text}");
    assert!(text.contains("Single 'ok' \\z %% keep"), "{text}");
    assert!(text.contains("s3"), "{text}");
    assert!(text.contains('o'), "{text}");
    assert_eq!(mermaid(source).unwrap().text(), text);
    assert_eq!(
        mermaid_with_max_width("architecture-beta\n  service a[A]", 80)
            .unwrap()
            .text(),
        architecture("architecture-beta\n  service a[A]")
            .unwrap()
            .text()
    );
}

#[test]
fn architecture_refuses_invalid_syntax_and_limits() {
    let over = "architecture-beta\n  service a\n".to_owned() + &" ".repeat(MAX_INPUT_BYTES);
    assert!(architecture(&over).unwrap_err().contains("16 MiB"));
    assert_eq!(
        architecture("%% only comment").unwrap_err(),
        "An architecture diagram is empty"
    );
    assert!(
        architecture("architecture-beta2\n  service a")
            .unwrap_err()
            .contains("expected architecture-beta")
    );
    assert!(
        architecture("architecture-beta")
            .unwrap_err()
            .contains("at least one group")
    );
    assert!(architecture("architecture-beta\n  architecture-beta-extra").is_err());
    assert!(
        architecture("architecture-beta\n  service -bad")
            .unwrap_err()
            .contains("expected architecture identifier")
    );
    assert!(
        architecture("architecture-beta\n  service bad-")
            .unwrap_err()
            .contains("expected architecture identifier")
    );
    assert!(
        architecture("architecture-beta\n  service align")
            .unwrap_err()
            .contains("reserved keyword")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  group a")
            .unwrap_err()
            .contains("duplicate identifier")
    );
    assert!(
        architecture("architecture-beta\n  service a in a")
            .unwrap_err()
            .contains("inside itself")
    );
    assert!(
        architecture("architecture-beta\n  service a in missing")
            .unwrap_err()
            .contains("does not exist")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  service b in a")
            .unwrap_err()
            .contains("not a group")
    );
    assert!(
        architecture("architecture-beta\n  service a()")
            .unwrap_err()
            .contains("invalid icon")
    );
    assert!(
        architecture("architecture-beta\n  service a(bad!icon)")
            .unwrap_err()
            .contains("invalid icon")
    );
    assert!(
        architecture("architecture-beta\n  service a(open")
            .unwrap_err()
            .contains("unclosed icon")
    );
    assert!(
        architecture("architecture-beta\n  service a \"unterm")
            .unwrap_err()
            .contains("unterminated")
    );
    assert!(
        architecture("architecture-beta\n  service a [\"bad\" x]")
            .unwrap_err()
            .contains("expected `]`")
    );
    assert!(
        architecture("architecture-beta\n  service a [unterm")
            .unwrap_err()
            .contains("unclosed `[title]`")
    );
    assert!(
        architecture("architecture-beta\n  service a trailing")
            .unwrap_err()
            .contains("unexpected")
    );
    assert!(
        architecture("architecture-beta\n  align diag a b")
            .unwrap_err()
            .contains("row or column")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  align row missing a")
            .unwrap_err()
            .contains("declared service or junction")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  align row a a")
            .unwrap_err()
            .contains("more than once")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  align row a")
            .unwrap_err()
            .contains("at least 2")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  a")
            .unwrap_err()
            .contains("expected `:`")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  a:X -- L:a")
            .unwrap_err()
            .contains("L, R, T or B")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  a:L == R:a")
            .unwrap_err()
            .contains("expected `--`")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  a:L -[hi] R:a")
            .unwrap_err()
            .contains("expected `-`")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  a:L -- R a")
            .unwrap_err()
            .contains("expected `:`")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  missing:L -- R:a")
            .unwrap_err()
            .contains("declared service or junction")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  a:L -- R:missing")
            .unwrap_err()
            .contains("declared service or junction")
    );
    assert!(
        architecture("architecture-beta\n  service a\n  a:L -- R:a")
            .unwrap_err()
            .contains("to itself")
    );
    assert!(
        architecture(
            "architecture-beta\n  group g\n  service a in g\n  service b in g\n  a{group}:R -- L:b"
        )
        .unwrap_err()
        .contains("different groups")
    );

    let mut too_many = String::from("architecture-beta\n");
    for i in 0..1026 {
        too_many.push_str(&format!("  service s{i}\n"));
    }
    assert!(architecture(&too_many).unwrap_err().contains("1024 items"));

    let mut too_many_edges = String::from("architecture-beta\n  service a\n  service b\n");
    for _ in 0..4100 {
        too_many_edges.push_str("  a:R -- L:b\n");
    }
    assert!(
        architecture(&too_many_edges)
            .unwrap_err()
            .contains("4096 edges")
    );

    assert_eq!(
        mermaid_with_max_width("architecture-beta\n  service a", 0).unwrap_err(),
        "--max-width must be between 1 and 512"
    );
    assert_eq!(
        mermaid_with_max_width("architecture-beta\n  service a", MAX_WIDTH + 1).unwrap_err(),
        "--max-width must be between 1 and 512"
    );
    assert!(
        mermaid_with_max_width("architecture-beta\n  service a[Hello]", 2)
            .unwrap_err()
            .contains("cannot fit within 2 columns")
    );
}

#[test]
fn architecture_wraps_titles_validates_arrows_groups_tabs_and_bounds() {
    let wrapped = mermaid_with_max_width(
        "architecture-beta\n  title Very Long Platform Architecture Title\n  service a[Svc]",
        18,
    )
    .unwrap();
    let wt = wrapped.text();
    assert!(wrapped.width() <= 18, "{wt}");
    assert!(wt.contains("Very Long"), "{wt}");
    assert!(wt.contains("Title"), "{wt}");

    let wide_title = architecture(
        "architecture-beta\n  title Super Wide Centered Architecture Header\n  service a[A]",
    )
    .unwrap();
    let line_box = wide_title
        .text()
        .lines()
        .find(|line| line.contains("| A |"))
        .unwrap()
        .to_owned();
    let left_pad = line_box.bytes().take_while(|&b| b == b' ').count();
    assert!(left_pad > 5, "{wide_title:?}");

    let mut tall = String::from("architecture-beta\n");
    for i in 0..70 {
        tall.push_str(&format!("  service s{i}\n"));
    }
    for i in 0..69 {
        tall.push_str(&format!("  s{i}:B --> T:s{}\n", i + 1));
    }
    let tall_err = mermaid_with_max_width(&tall, 30).unwrap_err();
    assert!(
        !tall_err.contains("cannot fit within") && tall_err.contains("256 rows"),
        "{tall_err}"
    );

    let mut wide_row = String::from("architecture-beta\n");
    for i in 0..520 {
        wide_row.push_str(&format!("  service w{i}\n"));
    }
    wide_row.push_str("  align row");
    for i in 0..520 {
        wide_row.push_str(&format!(" w{i}"));
    }
    assert!(
        architecture(&wide_row)
            .unwrap_err()
            .contains("1..=512 columns")
    );

    // As in Mermaid's grammar, `<` or `>` at either end is an arrow into that end.
    for arrow in [
        "architecture-beta\n  service a\n  service b\n  a:R >-- L:b",
        "architecture-beta\n  service a\n  service b\n  a:R --< L:b",
        "architecture-beta\n  service a\n  service b\n  a:R >--< L:b",
    ] {
        assert!(architecture(arrow).is_ok(), "{arrow}");
    }
    assert!(
        architecture("architecture-beta\n  service a\n  service b\n  a:R - L:b")
            .unwrap_err()
            .contains("expected `--`")
    );

    assert!(
        architecture(
            "architecture-beta\n  group g\n  service a in g\n  service b\n  a:R --> L:b{group}"
        )
        .unwrap_err()
        .contains("belong to a group")
    );
    assert!(
        architecture(
            "architecture-beta\n  group outer\n  group inner in outer\n  service a in outer\n  service b in inner\n  a{group}:R --> L:b"
        )
        .unwrap_err()
        .contains("different groups")
    );
    assert!(
        architecture(
            "architecture-beta\n  group outer\n  group inner in outer\n  service a in outer\n  service b in inner\n  a{group}:R --> L:b{group}"
        )
        .unwrap_err()
        .contains("different groups")
    );

    for tab_src in [
        "architecture-beta\n  service a[\"x\ty\"]",
        "architecture-beta\n  title a\tb\n  service a",
        "architecture-beta\n  service a\n  service b\n  a:R -[\"x\ty\"]-> L:b",
    ] {
        assert!(
            architecture(tab_src).unwrap_err().contains("tab"),
            "{tab_src}"
        );
    }

    assert!(
        architecture("architecture-beta\n  %%{init: {}\n  service a")
            .unwrap_err()
            .contains("unclosed directive")
    );
    assert!(
        architecture("architecture-beta\n  accDescr {\n    open")
            .unwrap_err()
            .contains("unclosed `accDescr {`")
    );
    assert!(
        architecture("accTitle: early\narchitecture-beta\n  service a")
            .unwrap_err()
            .contains("expected architecture-beta")
    );

    let arrows_and_quotes = architecture(
        "architecture-beta\n  service a[\"Worker's DB\"] %% isn't ignored\n  service b\n  a:R <-- L:b",
    )
    .unwrap();
    let txt = arrows_and_quotes.text();
    assert!(txt.contains("Worker's DB"), "{txt}");
    assert!(txt.contains('<'), "{txt}");
}

#[test]
fn architecture_enforces_alignment_pair_limit() {
    let mut ok_align = String::from("architecture-beta\n  service a\n  service b\n");
    for _ in 0..4096 {
        ok_align.push_str("  align row a b\n");
    }
    assert!(architecture(&ok_align).is_ok());

    let mut over_align = ok_align;
    over_align.push_str("  align row a b\n");
    let err = architecture(&over_align).unwrap_err();
    assert!(err.contains("Line 4100:"), "{err}");
    assert!(err.contains("4096 alignment pairs"), "{err}");
}
