// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use apollinaire_ascii::{
    Frame, MAX_INPUT_BYTES, MAX_WIDTH,
    diagram::{block, mermaid, mermaid_with_max_width},
};
use std::{fs, path::Path};

/// Each `tests/fixtures/block/*.mmd` drawn matches the `.txt` beside it. A `%% max-width: N`
/// first line draws it within N columns. `BLESS=1` rewrites the expected files.
#[test]
fn block_fixtures_match_their_golden_drawings() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/block");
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
fn block_supports_all_shapes_links_repeats_and_directives() {
    let source = "\
~~~mermaid
%%{init:
  {\"look\": \"handDrawn\"}
}%%
%% leading comment
block
  %%{init: {\"theme\": \"neutral\"}}%%
  accTitle: System Layout #quot;1#quot;
  accDescr: Brief summary
  accDescr {
    line one
    line two
  }
  columns auto
  s1[\"sq\"] s2(\"rd\") s3((\"cr\")) s4(((\"dc\"))) s5([\"st\"]) s6[[\"sb\"]] s7[(\"db\")]
  s8>\"fl\"] s9{\"di\"} s10{{\"hx\"}} s11[/\"p1\"/] s12[\\\"p2\"\\] s13[/\"t1\"\\] s14[\\\"t2\"/]
  s15[|\"pl\"|] s16(-\"c1\"-) s17)\"c2\"( s18))\"c3\"(( s19(\"c4\")
  a1<[\"up\"]>(up) a2<[\"lf\"]>(left) a3<[\"rt\"]>(right) a4<[\"dn\"]>(down) a5<[\"xy\"]>(x, y) a6<[\"   \"]>(y)
  id2.1[\"100%% valid\"] %% trailing comment
  classDef hl fill:#969;
  class s1 hl
  style s2 fill:#333;
  linkStyle 0 stroke:red
  interpolate linear
  s1[\"sq\"]; style s2 fill:#fff
  s1[\"Updated sq\"]
  z --> s1
~~~";
    let frame = block(source).unwrap();
    assert_ascii(&frame);
    let text = frame.text();
    assert!(text.contains("Updated sq"), "{text}");
    assert!(!text.contains("\n| sq |"), "{text}");
    assert!(text.contains("100%% valid"), "{text}");
    assert!(text.contains("| up ^ |"), "{text}");
    assert!(text.contains("| < lf |"), "{text}");
    assert!(text.contains("| rt > |"), "{text}");
    assert!(text.contains("| dn v |"), "{text}");
    assert!(text.contains("| xy <-> ^v |"), "{text}");
    assert!(text.contains("| ^v |"), "{text}");
    assert_eq!(mermaid(source).unwrap().text(), text);

    // Inline header statements, semicolon statements, chained edges and Hanan obstacle detour.
    let detour = "\
block-beta; columns 3
  a1 b1 c1
  a2 b2[\"Blocker\"] c2
  a3 b3 c3
  a1 --- c1
  a2 -- \"bypass\" --> c2
  a1 <--> c3
  b1 o--o b3
  a3 x--x c1
  b3 --- c3
";
    let detour_frame = block(detour).unwrap();
    assert_ascii(&detour_frame);
    let dt = detour_frame.text();
    assert!(dt.contains("Blocker"), "{dt}");
    assert!(dt.contains("bypass"), "{dt}");
    assert!(dt.contains('o'), "{dt}");
    assert!(dt.contains('x'), "{dt}");
    assert_eq!(mermaid(detour).unwrap().text(), dt);

    // Bare composite `block` (anonymous) without explicit label and labeled `block:g["Grp"]`.
    let nested = block(
        "block-beta\n  block\n    columns 2\n    p q\n  end\n  block:named[\"Named\"]:2\n    r[\"\"]:1\n  end\n  named --> p\n",
    )
    .unwrap();
    assert_ascii(&nested);
    assert!(nested.text().contains("Named"));

    // Repeat with directional arrows, `--` rewind on `<--`, and empty label.
    let arrows = block(
        "block-beta\n  columns 2\n  a1[\"start with extra width\"] b1\n  a2 b2\n  a3 b3\n  a1<[\"dir\"]>(left)\n  a1 <-- b1\n  b3 --> a1\n  b2 --> a1\n  b1 --> a3\n",
    )
    .unwrap();
    assert_ascii(&arrows);
    assert!(arrows.text().contains("< dir"));
    assert!(block("block-beta\n  a -- b\n").is_err());

    let wide_multi = block("block-beta\n  columns 3\n  x1[\"S\"] x2[\"S\"] x3[\"S\"]\n  wide[\"Wide span across columns here\"]:2 y1[\"Z\"]\n  w3[\"Very wide box spanning beyond remaining\"]:4\n").unwrap();
    assert_ascii(&wide_multi);

    // Tall 22-row obstructed grid exercises Hanan coordinate trimming (> 72 coords).
    let mut tall = String::from("block-beta\n  columns 2\n");
    for i in 0..20 {
        tall.push_str(&format!("  r{i}[\"X\"] m{i}[\"Block\"]\n"));
    }
    tall.push_str("  r0 --> m19\n  m0 --> r19\n");
    assert_ascii(&block(&tall).unwrap());

    // Max-width already fits fast path.
    assert_eq!(
        mermaid_with_max_width("block\n  %%{init: {\"theme\": \"base\"}}%% a\n", 80)
            .unwrap()
            .text(),
        block("block\n  a").unwrap().text()
    );

    // 1x1-side / vertical and thick/dotted edges.
    let edges = block("block-beta\n  columns 1\n  a\n  b\n  c\n  a == \"thick\" ==> b\n  b -.-> c\n  c -. \"rev\" .- a\n").unwrap();
    assert_ascii(&edges);
    assert!(edges.text().contains("thick"));
    assert!(edges.text().contains("rev"));
}

#[test]
fn block_refuses_invalid_syntax_entities_and_limits() {
    let over = "block-beta\n  a\n".to_owned() + &" ".repeat(MAX_INPUT_BYTES);
    assert!(block(&over).unwrap_err().contains("16 MiB"));
    assert_eq!(
        block("%% only comment").unwrap_err(),
        "A block diagram is empty"
    );
    assert!(
        block("blockage\n  a")
            .unwrap_err()
            .contains("expected block")
    );
    assert!(
        block("block-beta-extra\n  a")
            .unwrap_err()
            .contains("expected block")
    );
    assert!(
        block("block-beta\n  space")
            .unwrap_err()
            .contains("at least one block")
    );
    assert!(
        block("block-beta\n  columns 0\n  a")
            .unwrap_err()
            .contains("columns")
    );
    assert!(
        block("block-beta\n  columns bad\n  a")
            .unwrap_err()
            .contains("columns")
    );
    assert!(
        block("block-beta\n  space:0\n  a")
            .unwrap_err()
            .contains("space")
    );
    assert!(
        block("block-beta\n  end\n  a")
            .unwrap_err()
            .contains("unexpected end")
    );
    assert!(
        block("block-beta\n  block\n  a")
            .unwrap_err()
            .contains("not closed")
    );
    assert!(
        block("block-beta\n  a[bad]")
            .unwrap_err()
            .contains("double-quoted")
    );
    assert!(
        block("block-beta\n  a[\"`md`\"]")
            .unwrap_err()
            .contains("Markdown strings")
    );
    assert!(
        block("block-beta\n  a[\"unterm")
            .unwrap_err()
            .contains("unterminated")
    );
    assert!(
        block("block-beta\n  a[\"ok\"?")
            .unwrap_err()
            .contains("unclosed")
    );
    assert!(block("block-beta\n  a<[\"x\"]>(up").is_err());
    assert!(
        block("block-beta\n  a<[\"x\"]>up)")
            .unwrap_err()
            .contains("direction list")
    );
    assert!(
        block("block-beta\n  a<[\"x\"]>()")
            .unwrap_err()
            .contains("at least one direction")
    );
    assert!(
        block("block-beta\n  a<[\"x\"]>(up down)")
            .unwrap_err()
            .contains("expected `,` or `)`")
    );
    assert!(
        block("block-beta\n  a<[\"x\"]>(diag)")
            .unwrap_err()
            .contains("unknown block arrow direction")
    );
    assert!(block("block-beta\n  a<[\"x\"]>bad").is_err());
    assert!(
        block("block-beta\n  a<[\"x\"]?")
            .unwrap_err()
            .contains("expected ]>")
    );
    assert!(
        block("block-beta\n  [\"bare\"]")
            .unwrap_err()
            .contains("unexpected syntax")
    );
    assert!(block("block-beta\n  a:0").unwrap_err().contains("span"));
    assert!(
        block("block-beta\n  a -- \"label\" bad b")
            .unwrap_err()
            .contains("closing link")
    );
    assert!(block("block-beta\n  a - b").is_err());
    assert!(block("block-beta\n  a -.x b").is_err());
    assert!(
        block("block-beta\n  accDescr {\n    #x3B;\n  }\n  a")
            .unwrap_err()
            .contains("decimal")
    );

    let nested = |depth: usize, named: bool| {
        let mut s = String::from("block-beta\n");
        for i in 0..depth {
            s.push_str(&if named {
                format!("  block:g{i}\n")
            } else {
                "  block\n".to_owned()
            });
        }
        s.push_str("  a\n");
        for _ in 0..depth {
            s.push_str("  end\n");
        }
        s
    };
    assert!(block(&nested(63, false)).is_ok());
    assert!(
        block(&nested(64, false))
            .unwrap_err()
            .contains("nesting exceeds")
    );
    assert!(block(&nested(63, true)).is_ok());
    assert!(
        block(&nested(64, true))
            .unwrap_err()
            .contains("nesting exceeds")
    );

    let mut too_many = String::from("block-beta\n");
    for i in 0..1026 {
        too_many.push_str(&format!("  n{i}\n"));
    }
    assert!(block(&too_many).unwrap_err().contains("1024 blocks"));

    let mut full_then_block = String::from("block-beta\n");
    let mut full_then_named = String::from("block-beta\n");
    let mut full_then_rhs = String::from("block-beta\n");
    for i in 0..1024 {
        full_then_block.push_str(&format!("  n{i}\n"));
        full_then_named.push_str(&format!("  n{i}\n"));
        full_then_rhs.push_str(&format!("  n{i}\n"));
    }
    full_then_block.push_str("  block\n    x\n  end\n");
    full_then_named.push_str("  block:over\n    x\n  end\n");
    full_then_rhs.push_str("  n0 --> over\n");
    assert!(block(&full_then_block).unwrap_err().contains("1024 blocks"));
    assert!(block(&full_then_named).unwrap_err().contains("1024 blocks"));
    assert!(block(&full_then_rhs).unwrap_err().contains("1024 blocks"));

    let mut many_links = String::from("block-beta\n  a b\n");
    for _ in 0..4100 {
        many_links.push_str("  a --> b\n");
    }
    assert!(block(&many_links).unwrap_err().contains("4096 links"));

    assert_eq!(
        mermaid_with_max_width("block-beta\n  a", 0).unwrap_err(),
        "--max-width must be between 1 and 512"
    );
    assert_eq!(
        mermaid_with_max_width("block-beta\n  a", MAX_WIDTH + 1).unwrap_err(),
        "--max-width must be between 1 and 512"
    );
    assert!(
        mermaid_with_max_width("block-beta\n  a[\"Hello\"]", 2)
            .unwrap_err()
            .contains("cannot fit within 2 columns")
    );
}

#[test]
fn block_enforces_bounds_brackets_tabs_ids_and_eof_directives() {
    for bad in [
        "block-beta\n  columns 513\n  a",
        "block-beta\n  columns 18446744073709551615\n  a",
    ] {
        assert!(block(bad).unwrap_err().contains("columns"));
    }
    assert!(block("block-beta\n  a:513").unwrap_err().contains("span"));
    assert!(
        block("block-beta\n  a:2foo")
            .unwrap_err()
            .contains("unexpected")
    );
    assert!(
        block("block-beta\n  a:500 b:20")
            .unwrap_err()
            .contains("1..=512 columns")
    );

    let mut tall = String::from("block-beta\n  columns 1\n");
    for i in 0..90 {
        tall.push_str(&format!("  n{i}\n"));
    }
    let tall_err = mermaid_with_max_width(&tall, 20).unwrap_err();
    assert!(
        !tall_err.contains("cannot fit within") && tall_err.contains("256 rows"),
        "{tall_err}"
    );

    let mut many_cols = String::from("block-beta\n  columns 1\n");
    for i in 0..260 {
        many_cols.push_str(&format!("  n{i}\n"));
    }
    assert!(
        block(&many_cols).unwrap_err().contains("1..=256 rows"),
        "expected row bound error"
    );

    let wide = format!("block-beta\n  a[\"{}\"]", "w".repeat(520));
    assert!(block(&wide).unwrap_err().contains("1..=512 columns"));
    assert!(
        mermaid_with_max_width("block-beta\n  a[\"Hello\"] b[\"World\"] c[\"Wide\"]", 10)
            .unwrap_err()
            .contains("cannot fit within 10 columns")
    );

    for tab_src in [
        "block-beta\n  a[\"x\ty\"]",
        "block-beta\n  block:g[\"x\ty\"]\n    a\n  end",
        "block-beta\n  a b\n  a -- \"x\ty\" --> b",
        "block-beta\n  a<[\"x\ty\"]>(x)",
    ] {
        assert!(block(tab_src).unwrap_err().contains("tab"), "{tab_src}");
    }

    for (src, expected) in [
        (
            "block-beta\n  block:g\n    a\n  end\n  block:g\n    b\n  end",
            "duplicate",
        ),
        ("block-beta\n  a\n  block:a\n    b\n  end", "duplicate"),
        (
            "block-beta\n  block:g\n    a\n  end\n  g[\"leaf\"]",
            "composite",
        ),
        ("block-beta\n  a\n  a --- a", "to itself"),
        ("block-beta\n  a[\"hi\"))", "unclosed block shape"),
        (
            "block-beta\n  %%{init: {\"theme\":\"dark\"}\n  a",
            "unclosed directive",
        ),
        (
            "block-beta\n  accDescr {\n    open",
            "unclosed `accDescr {`",
        ),
    ] {
        assert!(block(src).unwrap_err().contains(expected), "{src}");
    }
    assert!(block("block-beta\n  a --ox b").is_err());
    assert!(
        mermaid("%%{init: {}\nblock-beta\n  a")
            .unwrap_err()
            .contains("unclosed directive")
    );
    assert!(
        block("accTitle: early\nblock-beta\n  a")
            .unwrap_err()
            .contains("expected block")
    );

    // Multi-directive header, apostrophes near line comments, `o`/`x` boundary IDs and >72 Hanan coords.
    let mut dense = String::from(
        "%%{init: {\"a\": 1}}%% %%{wrap}%%\nblock-beta\n  columns 4\n  a[\"it's ok\"] %% don't drop\n  ok xbox\n  a ---ok\n  ok ---xbox\n",
    );
    for i in 0..18 {
        dense.push_str(&format!("  n{i}\n"));
    }
    dense.push_str(
        "  a -- \"label one\" --> n17\n  ok -- \"label two\" --> n17\n  xbox --> n15 --> n14\n",
    );
    let frame = block(&dense).unwrap();
    let text = frame.text();
    assert!(text.contains("it's ok"), "{text}");
    assert!(text.contains("label one"), "{text}");
    assert!(text.contains("label two"), "{text}");
}

#[test]
fn block_rejects_gap_overflow_and_bounds_crossing_and_dense_routing() {
    let ovf = format!(
        "block-beta\n  columns 512\n  a:510 b c\n  a -- \"{}\" --> c\n",
        "x".repeat(4_300_000)
    );
    assert!(block(&ovf).unwrap_err().contains("512 columns"));
    assert!(
        mermaid_with_max_width(&ovf, 80)
            .unwrap_err()
            .contains("512 columns")
    );

    let cross_src = "block-beta\n  columns 3\n  space n space\n  w space e\n  space s space\n  w --> e\n  n --> s\n";
    let cross = block(cross_src).unwrap();
    assert_ascii(&cross);
    let ct = cross.text();
    for ch in ['n', 'w', 'e', 's', '>', 'v'] {
        assert!(ct.contains(ch), "{ct}");
    }
    let fitted_cross = mermaid_with_max_width(cross_src, 21).unwrap();
    assert_ascii(&fitted_cross);
    assert!(fitted_cross.width() <= 21, "width={}", fitted_cross.width());
    let fct = fitted_cross.text();
    for ch in ['n', 'w', 'e', 's', '>', 'v'] {
        assert!(fct.contains(ch), "{fct}");
    }
    let grid: Vec<&[u8]> = fct.lines().map(str::as_bytes).collect();
    assert_eq!(
        (
            grid[7][10],
            grid[7][9],
            grid[7][11],
            grid[6][10],
            grid[8][10],
            grid[6][9],
            grid[6][11],
            grid[8][9],
            grid[8][11],
        ),
        (b'+', b'-', b'-', b'|', b'|', b' ', b' ', b' ', b' '),
        "{fct}"
    );
    let tall_cross = mermaid_with_max_width(
        "block-beta\n  columns 3\n  space n space\n  w space e\n  space s space\n  space:117 zz\n  w -- \"a b c d e f g h\" --> e\n  n --> s\n",
        22,
    )
    .unwrap();
    assert_ascii(&tall_cross);
    assert_eq!((tall_cross.width(), tall_cross.height()), (22, 256));

    let mixed_overflow = mermaid_with_max_width(
        "block-beta\n  columns 3\n  space n space\n  w space e\n  space:3\n  space s space\n  space space a\n  space:9\n  space space b\n  space:90\n  space N space\n  space:3\n  W space E\n  space S space\n  n --> s\n  w --> e\n  N --> S\n  W --> E\n  a -- \"abcdef\" --> b\n",
        31,
    )
    .unwrap();
    assert_ascii(&mixed_overflow);
    assert!(mixed_overflow.width() <= 31 && mixed_overflow.height() <= 256);

    let mut dense = String::from("block-beta\n  columns 32\n");
    for i in 0..1024 {
        dense.push_str(&format!("  n{i}[\"a\"]\n"));
    }
    for i in 0..4096 {
        let a = i % 1024;
        let b = (a + 1 + 32 * (i / 1024 + 1)) % 1024;
        dense.push_str(&format!("  n{a} --> n{b}\n"));
    }
    assert_ascii(&block(&dense).unwrap());
}
