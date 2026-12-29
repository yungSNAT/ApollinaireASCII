// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::*;
use crate::diagram::{mermaid, mermaid_with_max_width};

#[test]
fn renders_wardley_map_with_anchors_pipelines_and_links() {
    let src = "\
wardley-beta
  %% tea shop map
  title \"Tea's Shop %% 100%\" %% inline note
  size [1100, 800]
  evolution Unmodelled -> Divergent -> Convergent -> Modelled
  anchor Customer [0.95, 0.65]
  component Kettle [0.45, 0.35] label [-10, 4]
  component Power [0.10, 0.70]
  pipeline Kettle [0.15, 0.65]
  pipeline Kettle {
component Electric Kettle [0.55]
pipeline Missing {
  component Sub [0.60]
}
  }
  Customer -> Kettle;
  Kettle +> Power; constraint 50% %% strip comment
  Electric Kettle +'backup %% 1'> Power
  Electric Kettle +''> Customer
  note \"Standard power\" [0.30, 0.49]
";
    let frame = mermaid(src).unwrap();
    let text = frame.text();
    assert_eq!(
        text.lines().next().unwrap().trim_end(),
        "Tea's Shop %% 100%"
    );
    assert!(!text.contains("inline note") && !text.contains("strip comment"));
    assert!(text.contains("  Unmodelled  Divergent   Convergent  Modelled"));
    assert!(text.contains("A: Customer [anchor] (0.95, 0.65)"));
    assert!(text.contains("D: Electric Kettle (0.45, 0.55)"));
    assert!(text.contains("Pipeline B: 0.15 to 0.65"));
    assert!(text.contains("E: Sub (0.50, 0.60)"));
    assert!(text.lines().any(|l| l.trim_end() == "  Customer -> Kettle"));
    assert!(!text.contains("Customer -> Kettle ()"));
    assert!(text.contains("  Kettle -> Power (constraint 50%)"));
    assert!(text.contains("  Electric Kettle -> Power (backup %% 1)"));
    assert!(
        text.lines()
            .any(|l| l.trim_end() == "  Electric Kettle -> Customer")
    );
}

#[test]
fn checks_nodes_at_insertion_and_ignores_quoted_offsets() {
    let text =
        wardley("wardley\ncomponent \"Price label [USD]\" [0,0]\nevolve \"Price label [USD]\" 0.9")
            .unwrap()
            .text();
    assert!(text.contains("Price label [USD] (0.00, 0.00) -> 0.90"));
    let repeated = "wardley\ncomponent A -> B [0,0]\ncomponent A -> B [0,0]";
    assert!(wardley(repeated).unwrap_err().contains("duplicate"));
    let mut src = String::from("wardley\n");
    for i in 0..=MAX_NODES {
        src.push_str(&format!("component A{i} -> B [0,0]\n"));
    }
    assert!(wardley(&src).unwrap_err().contains("components"));
}

#[test]
fn apostrophes_do_not_hide_coordinates_or_comments() {
    let text = wardley(
        r#"wardley
        title Bob's shop %% internal draft
        evolution "A -> B" -> C -> D -> E
        component Bob's shop [0,1]
        component API [0,0]
        Bob's shop +'data %% visible'> API
    "#,
    )
    .unwrap()
    .text();
    assert!(text.starts_with("Bob's shop"));
    assert!(!text.contains("internal draft"));
    assert!(text.contains("  A -> B      C           D           E"));
    assert!(text.contains("Bob's shop -> API (data %% visible)"));
}

#[test]
fn quoted_dependencies_keep_embedded_operators_and_annotations() {
    let text = wardley(
        r#"wardley
        component "A -> B" [0,0]
        component "C; D [test]" [1,1]
        "A -> B" -> "C; D [test]"
        evolve "A -> B" 0.5
        pipeline "C; D [test]" [0.3, 0.8]
        A +'net +< gross'> B
        A +'net; gross'> B; monthly
        A +''> B; after
        A +'quoted'> B;
        A +'sync'> "X'>Y"
    "#,
    )
    .unwrap()
    .text();
    for expected in [
        "A -> B -> C; D [test]",
        "A -> B (0.00, 0.00) -> 0.50",
        "A -> B (net +< gross)",
        "A -> B (net; gross / monthly)",
        "A -> B (after)",
        "A -> B (quoted)",
        "A -> X'>Y (sync)",
    ] {
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn declared_names_win_over_directives_and_forward_links_still_render() {
    let prices = wardley("wardley\ncomponent index -> API; cost [USD]\ncomponent index -> API; cost [AUD]\ncomponent component index [0,0]\ncomponent API [0,1]").unwrap();
    assert!(
        prices
            .text()
            .contains("component index -> API (cost [USD])")
    );
    assert!(
        prices
            .text()
            .contains("component index -> API (cost [AUD])")
    );
    let comments = wardley("wardley\ncomponent index -> API %% [note]\ncomponent index -> API %% [note]\ncomponent component index [0,0]\ncomponent API [0,1]").unwrap();
    assert_eq!(comments.text().matches("component index -> API").count(), 2);
    let named = wardley(
        "wardley\ntitle index -> API\ncomponent title index [0.4,0.5]\ncomponent API [0,1]",
    )
    .unwrap();
    assert!(
        named
            .text()
            .lines()
            .any(|line| line.trim() == "title index -> API")
    );
    assert!(wardley("wardley\ncomponent DB [0,0]\ncomponent DB [1,1]").is_err());
    let early = wardley(
        "wardley\nmarket data -> API\ncomponent market data [0.8,0.3]\ncomponent API [0.4,0.5]",
    )
    .unwrap();
    assert!(early.text().contains("market data -> API"));
    let map = wardley("wardley\ncomponent market data [0.8,0.3]\ncomponent title index [0.4,0.5]\nmarket data -> title index\ntitle index -> API\nAPI -> cloud\ncomponent API [0,1]").unwrap();
    let text = map.text();
    for link in [
        "market data -> title index",
        "title index -> API",
        "API -> cloud",
    ] {
        assert!(text.contains(link), "{text}");
    }
}

#[test]
fn links_keep_direction_and_dashes() {
    let map = wardley(
        "wardley\ncomponent A [0.2, 0.1]\ncomponent B [0.8, 0.7]\n\
         A --> B\nA +< B; refund\nA +<> B\nA -.-> B",
    )
    .unwrap();
    let text = map.text();
    let links: Vec<_> = text.lines().rev().take(4).map(str::trim).collect();
    assert_eq!(links, ["A -.-> B", "A <-> B", "A <- B (refund)", "A -> B"]);
}

#[test]
fn plots_wardley_coordinates_dividers_and_evolution_arrows() {
    let src = "\
wardley-beta
  title a\\%% comment
  anchor Customer [0.95, 0.65]
  component Kettle [0.45, 0.35]
  component Power [0.10, 0.70]
  component Mid [0.45, 0.70]
  component Target [0.45, 0.80]
  component White label [0.45, 0.50]
  component OnDiv [0.75, 0.10]
  component OnDash [0.75, 0.15]
  component Stay [0.25, 0.40]
  evolve Kettle -> Electric 0.62 label [10, 5]
  evolve White label 0.80
  evolve Power 0.20
  evolve OnDiv 0.51
  evolve OnDash 0.30
  evolve Stay 0.40
";
    let frame = mermaid(src).unwrap();
    let text = frame.text();
    assert_eq!(text.lines().next().unwrap().trim_end(), "a\\");
    assert!(text.contains("B: Kettle (0.45, 0.35) -> 0.62 (Electric)"));
    assert!(text.contains("F: White label (0.45, 0.50) -> 0.80"));
    let plot: Vec<&str> = text.lines().skip(3).take(PLOT_H).collect();
    let top = plot[0].as_bytes();
    assert_eq!((top[13], top[25], top[37]), (b':', b':', b':'));
    assert_eq!(plot[1].as_bytes()[32], b'A');
    assert_eq!(plot[11].as_bytes()[34], b'C');
    assert!(!plot[11].contains('>'));
    // Stay (vis 0.25 -> row 9, evo 0.40 -> tcol == col): draws no `>`.
    assert!(!plot[9].contains('>'));
    // OnDiv evolves onto divider col 24 (idx 25), OnDash onto `-` at col 14 (idx 15).
    let hi = plot[3].as_bytes();
    assert_eq!((hi[25], hi[15]), (b'>', b'>'));
    // Row 7: Kettle B (idx 17) -> `>` (idx 30); White label F (idx 25) -> 0.80 (idx 39)
    // draws `-` over divider (idx 37) whilst preserving D (idx 34) and E (idx 39).
    let mid = plot[7].as_bytes();
    assert_eq!(
        (mid[17], mid[18], mid[25], mid[30]),
        (b'B', b'-', b'F', b'>')
    );
    assert_eq!((mid[34], mid[37], mid[39]), (b'D', b'-', b'E'));
}

#[test]
fn short_moves_keep_the_origin_and_need_a_distinct_target_cell() {
    let src = "wardley\ncomponent A [1,0]\nevolve A 0.03";
    let wide = wardley(src).unwrap();
    assert!(wide.text().lines().nth(2).unwrap().starts_with("|A>"));
    let narrow = mermaid_with_max_width(src, 10).unwrap();
    let text = narrow.text();
    let row = text.lines().nth(3).unwrap();
    assert!(row.starts_with("|A") && !row.contains('>'));
}

#[test]
fn supports_wardley_alias_default_stages_max_width_and_overflow_markers() {
    let frame =
        wardley("wardley\n  component Zero [0.0, 0.0]\n  component One [1.0, 1.0]").unwrap();
    let text = frame.text();
    let stages = "  Genesis     Custom      Product     Commodity";
    assert!(text.lines().any(|line| line.trim_end() == stages), "{text}");
    assert!(text.contains("^ Visibility") && text.contains("Evolution ->"));
    assert!(!text.contains("Dependencies:"));

    let narrow =
        mermaid_with_max_width("wardley-beta\n  component LongName [0.5, 0.5]", 20).unwrap();
    let narrow_text = narrow.text();
    assert_eq!(narrow.width(), 20);
    let narrow_lines: Vec<&str> = narrow_text.lines().collect();
    assert_eq!(narrow_lines[1], "+------------------+");
    assert!(narrow_lines[2].starts_with('|') && narrow_lines[2].ends_with('|'));

    let tiny = mermaid_with_max_width("wardley-beta\n  component X [0.5, 0.5]", 6).unwrap();
    let tiny_text = tiny.text();
    assert_eq!(tiny.width(), 6);
    assert!(
        tiny_text.lines().any(|line| line == "+----+"),
        "{tiny_text}"
    );
    assert!(
        tiny_text.contains("A: X") && tiny_text.contains("(0.50,") && tiny_text.contains("0.50)"),
        "{tiny_text}"
    );

    let mut max_ok = String::from("wardley-beta\n");
    for i in 0..MAX_NODES {
        max_ok.push_str(&format!("  component C{i} [0.5, 0.5]\n"));
    }
    let full = wardley(&max_ok).unwrap();
    assert!(full.text().contains("*: C36"));
}

#[test]
fn keeps_component_tags_and_checks_offsets_and_ranges() {
    let text = wardley("wardley\ncomponent API [0,1] label [1,-2] (buy) (inertia)\nevolve API 0.5")
        .unwrap()
        .text();
    assert!(text.contains("API (buy) (inertia) (0.00, 1.00) -> 0.50"));
    for tag in ["(build)", "(outsource)", "(market)"] {
        assert_eq!(component_tags(1, tag).unwrap(), format!(" {tag}"));
    }
    for bad in [
        "component B [0,1] nonsense",
        "component B [0,1] label nope",
        "component B [0,1] label [0,xx]",
        "component B [0,1] label [xx,0]",
        "pipeline A nonsense",
        "pipeline unknown [0,1]",
        "pipeline A [0,1] x",
        "pipeline A [0]",
        "pipeline A [-1,1]",
        "pipeline A [0,2]",
        "pipeline [0,1]",
        "pipeline {",
        "evolve A -> 0.4",
        "evolve A 1 [1,2]",
        "evolve A 1 label [1,2] x",
    ] {
        let src = format!("wardley\ncomponent A [0,1]\n{bad}");
        assert!(wardley(&src).is_err(), "{bad}");
    }
}

#[test]
fn rejects_invalid_wardley_inputs_and_limits() {
    for bad in [
        "flowchart LR\n  A-->B",
        "wardley-beta\n",
        "wardley-beta\n  title \"\"",
        "wardley-beta\n  evolution A -> B",
        "wardley-beta\n  evolution A -> \"\" -> C -> D",
        "wardley-beta\n  component A",
        "wardley-beta\n  component A [0.5, 0.5",
        "wardley-beta\n  component \"\" [0.5, 0.5]",
        "wardley-beta\n  component A [0.5]",
        "wardley-beta\n  component A [-0.1, 0.5]",
        "wardley-beta\n  component A [0.5, 1.5]",
        "wardley-beta\n  component A [NaN, 0.5]",
        "wardley-beta\n  component A [inf, 0.5]",
        "wardley-beta\n  component A [abc, 0.5]",
        "wardley-beta\n  }",
        "wardley-beta\n  component A [0.5, 0.5]\n  pipeline A {",
        "wardley-beta\n  evolve Missing 0.5",
        "wardley-beta\n  evolve OnlyOne",
        "wardley-beta\n  component A [0,1]\n  -> B",
        "wardley-beta\n  component A [0,1]\n  A ->",
        "wardley-beta\n  component A [0,1]\n  +'x'> B",
        "wardley-beta\n  component A [0,1]\n  A +'x'>",
        "wardley-beta\n  bogus statement",
    ] {
        assert!(wardley(bad).is_err(), "{bad:?}");
    }
    let mut many = String::from("wardley-beta\n");
    for i in 0..=MAX_NODES {
        many.push_str(&format!("  component C{i} [0.5, 0.5]\n"));
    }
    assert!(wardley(&many).unwrap_err().contains("components"));

    let mut links = String::from("wardley-beta\n  component A [0.5, 0.5]\n");
    for _ in 0..=MAX_LINKS {
        links.push_str("  A -> A\n");
    }
    assert!(wardley(&links).unwrap_err().contains("links"));
}
