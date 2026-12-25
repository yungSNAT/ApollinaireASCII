// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::*;
use crate::diagram::{mermaid, mermaid_with_max_width};

#[test]
fn renders_radar_with_labels_keyed_multiline_curves_overlap_and_options() {
    let src = "\
radar-beta
  title Team Skills
  axis \"a,1\"[\"Rust], Core\"], b[Testing], c[Docs]
  curve c1[\"{Alpha\"]{80, 50.5, 90}, c3[Gamma]{10, 20, 30}
  curve c2[\"Beta\"]{
    c: 90,
    \"a,1\": 40
  }
  showLegend true, ticks 4, max 100, min 0, graticule polygon
";
    let frame = mermaid(src).unwrap();
    let text = frame.text();
    let rows: Vec<&str> = text.lines().map(str::trim_end).collect();
    assert_eq!(rows[0], "Team Skills", "{text}");
    assert_eq!(rows[1], "Range: 0..100 (polygon, 4 ticks)", "{text}");
    for expected in [
        "Rust], Core |----B---|-----C--|--------|-A-------| A=80, B=10, C=40",
        "Testing     |-------B|--------|A-------|---------| A=50.5, B=20",
        "Docs        |--------|--B-----|--------|-----*---| A=90, B=30, C=90",
        "Legend: A={Alpha, B=Gamma, C=Beta",
    ] {
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn supports_radar_alias_hidden_legend_zero_range_and_max_width() {
    let zero = radar(
        "radar\naxis \"x[0]\", y\ncurve z{0, 0}\nshowLegend false, graticule circle, ticks 32",
    )
    .unwrap();
    let t = zero.text();
    assert!(t.contains("Range: 0..1 (circle, 32 ticks)"), "{t}");
    assert!(t.contains("x[0]"), "{t}");
    assert!(!t.contains("Legend:"), "{t}");

    // Non-zero lo kills `hi - lo` and `v - lo` subtraction mutants; quoted `[` and `:`
    // verify quote-aware splitting, default `showLegend true` and full keyed curve arity.
    let shifted = radar(
        "radar-beta\naxis \"a[1]\"[A], \"b:1\"[B]\ncurve c{\"a[1]\": 20, \"b:1\": 30}\nmin 10, max 30, ticks 2",
    )
    .unwrap();
    let s = shifted.text();
    assert!(s.contains("Range: 10..30 (circle, 2 ticks)"), "{s}");
    let mid_row = "A |-----------------|A-----------------| A=20";
    assert!(s.contains(mid_row), "{s}");
    assert!(s.contains("Legend: A=c"), "{s}");

    let neg = radar("radar-beta\naxis A, B\ncurve c{-5, 5}").unwrap();
    let n = neg.text();
    assert!(n.contains("Range: -5..5"), "{n}");

    // Width 39 wraps `VeryLongAxisName` at label_w = 13 (39 / 3) with plot_w = 10.
    let fitted =
        mermaid_with_max_width("radar-beta\naxis VeryLongAxisName, B\ncurve c{5, 10}", 39).unwrap();
    let f = fitted.text();
    assert!(fitted.width() <= 39);
    assert!(f.contains("VeryLongAxisN |-|-|-A-|--| A=5"), "{f}");
    assert!(f.contains("ame           |"), "{f}");
    assert!(f.contains("B             |-|-|-|-|-A| A=10"), "{f}");

    // Width 22 matches `A |..| A=100, B=300` exactly (stays inline); width 20 wraps values at indent = label_w + 1.
    let exact = mermaid_with_max_width(
        "radar-beta\naxis A, B\ncurve c{100, 200}\ncurve d{300, 400}",
        22,
    )
    .unwrap();
    let et = exact.text();
    assert!(et.contains("| A=100, B=300"), "{et}");

    let wrapped_vals = mermaid_with_max_width(
        "radar-beta\naxis Alpha, Beta\ncurve c{100, 200}\ncurve d{300, 400}",
        20,
    )
    .unwrap();
    let wt = wrapped_vals.text();
    assert!(
        wt.lines().any(|l| l.trim_end() == "      A=100, B=300"),
        "{wt}"
    );
}

#[test]
fn rejects_invalid_radar_inputs() {
    for bad in [
        "flowchart LR\n  A-->B",
        "radar-beta\n",
        "radar-beta\n  axis A\n  curve c1{10}\n  axis B",
        "radar-beta\n  axis A, B\n  curve c1{1}",
        "radar-beta\n  axis A, B\n  curve c1{A: 1, B: 2, C: 3}",
        "radar-beta\n  axis A, B\n  curve c1{A: 1, A: 2}",
        "radar-beta\n  axis A\n  curve c1{1e308}\n  min -1e308, max 1e308",
        "radar-beta\n  axis A\n  curve c1{1e20}\n  min 1e20",
    ] {
        assert!(radar(bad).is_err(), "{bad:?}");
    }
    for body in
        "axis A|title \"\"|axis A, A|axis [\"bad\"|axis \"\"|axis A[\"\"]|curve c1{1}".split('|')
    {
        assert!(radar(&format!("radar-beta\n{body}")).is_err(), "{body}");
    }
    for curve in "c1|c1{1}x|c1{1}}|c1{\n1|c1{}|c1{Z: 1}|c1{NaN}|c1{nope}".split('|') {
        let src = format!("radar-beta\naxis A\ncurve {curve}");
        assert!(radar(&src).is_err(), "{curve}");
    }
    let mixed = radar("radar-beta\naxis A, B\ncurve c1{A: 1, 2}").unwrap_err();
    assert!(mixed.contains("cannot mix"), "{mixed}");
    let opts = "showLegend maybe|graticule hex|ticks|ticks 5 extra|ticks 0|ticks 33|ticks nope|max 0, min 10|unknown true";
    for opt in opts.split('|') {
        let src = format!("radar-beta\naxis A\ncurve c1{{1}}\n{opt}");
        assert!(radar(&src).is_err(), "{opt}");
    }
    let axes: String = (0..=crate::MAX_HEIGHT)
        .map(|i| format!("axis a{i}\n"))
        .collect();
    assert!(radar(&format!("radar-beta\n{axes}")).is_err());
    let curves: String = (0..=crate::MAX_HEIGHT)
        .map(|i| format!("curve c{i}{{1}}\n"))
        .collect();
    assert!(radar(&format!("radar-beta\naxis A\n{curves}")).is_err());
}
