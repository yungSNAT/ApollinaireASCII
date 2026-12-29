// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Narrow-width regression checks across all wrapped Mermaid diagram families.
//! Labels wrap instead of being silently cut, and impossible widths return an error.

use crate::mermaid_support::{assert_ascii, rows};
use apollinaire_ascii::diagram::{mermaid, mermaid_with_max_width};

fn compact(text: &str) -> String {
    text.chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '|')
        .collect()
}

fn assert_tokens_preserved(text: &str, tokens: &[&str]) {
    let flat = compact(text);
    for token in tokens {
        assert!(flat.contains(token), "missing token {token:?} in:\n{text}");
    }
}

#[test]
fn link_text_wraps_to_fit_a_narrow_max_width() {
    let source = "graph TD\nA -->|one two three four| B";
    let drawn = rows(mermaid_with_max_width(source, 14).unwrap());
    assert_eq!(drawn[4..6], [" one two", "three four"]);
    // Beside a link from a box to itself, the box grows to the height of the text.
    let source = "graph TD\nA -->|one two three four| A";
    let drawn = rows(mermaid_with_max_width(source, 14).unwrap());
    assert_eq!(
        drawn,
        [
            "+---+--+",
            "|   |  | one",
            "| A |  | two",
            "|   |  | three",
            "+---+<-+ four",
        ]
    );
}

#[test]
fn the_text_of_a_sequence_diagrams_block_has_the_width_of_its_frame() {
    let source = "sequenceDiagram\nloop every day of the week\nalt it rains\nA->>B: x\nelse it does not rain\nB->>A: y\nend\nend\npar a and b\nA->>B: x\nand c and d and e and f\nB->>A: y\nend";
    let drawn = |width| rows(mermaid_with_max_width(source, width).unwrap());
    assert_eq!(drawn(80), rows(mermaid(source).unwrap()));
    let divided = "sequenceDiagram\nalt a\nA->>B: x\nelse it does not rain\nB->>A: y\nend";
    let row = "+-[else it does not rain]-+";
    assert_eq!(rows(mermaid(divided).unwrap())[6], row);
    let long = source.replace("every day", &"x".repeat(24 * 256));
    assert_eq!(
        mermaid_with_max_width(&long, 24).unwrap_err(),
        "The sequence diagram needs more than 256 rows; a drawing has at most 256"
    );
    assert_eq!(
        drawn(24),
        [
            "    +---+ +---+",
            "    | A | | B |",
            "    +-+-+ +-+-+",
            "+-[loop every day of--+",
            "|  the week]|         |",
            "| +-[alt it rains]--+ |",
            "| |   |  x  |       | |",
            "| |   |---->|       | |",
            "| +-[else it does---+ |",
            "| |  not rain]      | |",
            "| |   |  y  |       | |",
            "| |   |<----|       | |",
            "| +-----------------+ |",
            "+---------------------+",
            "+-[par a and b]-------+",
            "|     |  x  |         |",
            "|     |---->|         |",
            "+-[and c and d and e--+",
            "|  and f]   |         |",
            "|     |  y  |         |",
            "|     |<----|         |",
            "+---------------------+",
            "    +-+-+ +-+-+",
            "    | A | | B |",
            "    +---+ +---+",
        ]
    );
}

#[test]
fn narrow_max_width_wraps_labels_without_truncation_across_all_families() {
    let cases: &[(&str, &str, usize, &[&str])] = &[
        (
            "info",
            "info\n  showInfo",
            12,
            &["ApollinaireASCII", env!("CARGO_PKG_VERSION")],
        ),
        (
            "venn",
            "venn-beta\n  title QuarterlyOverlapReport\n  set A[\"AccountingStandards\"]\n  set B[\"TaxCompliance\"]\n  union A,B[\"SharedControls\"]",
            22,
            &[
                "QuarterlyOverlapReport",
                "AccountingStandards",
                "TaxCompliance",
                "SharedControls",
            ],
        ),
        (
            "cynefin",
            "cynefin-beta\n  title OperationalComplexityMap\n  clear\n  \"StandardLedgerClose\"\n  complex\n  \"EmergingRegulation\"",
            24,
            &[
                "OperationalComplexityMap",
                "StandardLedgerClose",
                "EmergingRegulation",
            ],
        ),
        (
            "kanban",
            "kanban\n  todo[BacklogColumn]\n    c1[ReconcileControlAccountsMonthly]",
            20,
            &["BacklogColumn", "ReconcileControlAccountsMonthly"],
        ),
        (
            "treeview",
            "treeView-beta\n  \"WorkspaceRootDirectory\"\n    \"FinancialStatementsFolder\"\n      \"BalanceSheetSchedule.csv\"",
            20,
            &[
                "WorkspaceRootDirectory",
                "FinancialStatementsFolder",
                "BalanceSheetSchedule.csv",
            ],
        ),
        (
            "ishikawa",
            "ishikawa-beta\n  CloseDelayRootCause\n    PeopleFactor\n      HandoverBottleneck\n    SystemsFactor\n      UnmappedImportColumn",
            24,
            &[
                "CloseDelayRootCause",
                "PeopleFactor",
                "HandoverBottleneck",
                "SystemsFactor",
                "UnmappedImportColumn",
            ],
        ),
        (
            "treemap",
            "treemap-beta\n  \"ConsolidatedBudget\"\n    \"OperatingExpenses\"\n      \"CloudInfrastructure\": 420\n      \"AuditAssurance\": 180",
            22,
            &[
                "ConsolidatedBudget",
                "OperatingExpenses",
                "CloudInfrastructure",
                "AuditAssurance",
            ],
        ),
        (
            "packet",
            "packet-beta\n  title TelemetryFrameHeader\n  0-15: \"SourceIdentifier\"\n  16-31: \"DestinationPort\"",
            17,
            &[
                "TelemetryFrameHeader",
                "SourceIdentifier",
                "DestinationPort",
            ],
        ),
        (
            "radar",
            "radar-beta\n  title AuditReadinessProfile\n  axis ControlsMaturity, DataCompleteness\n  curve Alpha[FY26Baseline]{80, 65}",
            26,
            &[
                "AuditReadinessProfile",
                "Controls",
                "Maturity",
                "DataComp",
                "leteness",
                "FY26Baseline",
                "A=80",
                "A=65",
            ],
        ),
        (
            "sankey",
            "sankey-beta\nOperatingRevenueStream,GrossMarginPool,125\nGrossMarginPool,NetProfitReserve,75",
            24,
            &[
                "OperatingRevenueStream",
                "GrossMarginPool",
                "NetProfitReserve",
                "125",
                "75",
            ],
        ),
        (
            "xychart",
            "xychart-beta\n  title QuarterlyCashflowSummary\n  x-axis [Q1, Q2]\n  y-axis \"AustralianDollars\" 0 --> 100\n  bar [45, 90]",
            24,
            &["QuarterlyCashflowSummary", "AustralianDollars", "Q1", "Q2"],
        ),
        (
            "quadrant",
            "quadrantChart\n  title RiskVersusImpactMatrix\n  x-axis LowEffort --> HighEffort\n  y-axis LowImpact --> HighImpact\n  quadrant-1 PriorityInvest\n  quadrant-2 QuickWins\n  PayrollAutomation: [0.3, 0.8]",
            24,
            &[
                "RiskVersusImpactMatrix",
                "LowEffort",
                "HighEffort",
                "LowImpact",
                "HighImpact",
                "PriorityInvest",
                "QuickWins",
                "PayrollAutomation",
            ],
        ),
        (
            "wardley",
            "wardley-beta\n  title PracticeCapabilityMap\n  component AutomatedRecon [0.7, 0.6]\n  component LedgerExport [0.3, 0.4]\n  AutomatedRecon -> LedgerExport",
            22,
            &["PracticeCapabilityMap", "AutomatedRecon", "LedgerExport"],
        ),
        (
            "railroad",
            "railroad-beta\n  title ExpressionSyntax\n  expr = sequence(optional(nonterminal(\"head\")), oneOrMore(terminal(\"plus\")), zeroOrMore(special(\"tail\"))) ;",
            26,
            &["ExpressionSyntax", "[head]", "(\"plus\")", "<tail>"],
        ),
        (
            "c4",
            "C4Context\n  title EnterpriseLedgerIntegrationArchitecture\n  Person(u, \"Accountant\")\n  System(s, \"Ledger\")\n  Rel(u, s, \"Reviews\")",
            26,
            &[
                "EnterpriseLedgerIntegrationArchitecture",
                "Accountant",
                "Ledger",
            ],
        ),
        (
            "zenuml",
            "zenuml\n  title AutomatedReconciliationWorkflow\n  Client->Ledger.post()",
            22,
            &["AutomatedReconciliationWorkflow", "Client", "Ledger"],
        ),
    ];

    for &(family, source, max_width, tokens) in cases {
        let frame = mermaid_with_max_width(source, max_width)
            .unwrap_or_else(|err| panic!("{family} failed at width {max_width}: {err}"));
        assert_ascii(&frame);
        assert!(
            frame.width() <= max_width,
            "{family} width {} exceeded {max_width}:\n{}",
            frame.width(),
            frame.text()
        );
        assert_tokens_preserved(&frame.text(), tokens);
    }
}

#[test]
fn packet_deduplicates_split_legend_fields_and_keeps_empty_single_bit_rows() {
    let split = "\
packet-beta
  0: \"UrgentFlag\"
  1-14: \"MiddleSpan\"
  15-16: \"SplitEdge\"
  17-31: \"Checksum\"
";
    let frame = mermaid_with_max_width(split, 17).unwrap();
    assert_ascii(&frame);
    assert!(frame.width() <= 17);
    let text = frame.text();
    assert!(text.contains("Fields:"), "{text}");
    assert_eq!(text.matches("bit 0:").count(), 1, "{text}");
    assert_eq!(text.matches("bits 15-16:").count(), 1, "{text}");
    assert!(!text.contains("bits 1-14:"), "{text}");
    assert_tokens_preserved(
        &text,
        &[
            "bit0:",
            "UrgentFlag",
            "MiddleSpan",
            "bits15-16:",
            "SplitEdge",
            "Checksum",
        ],
    );

    let single_row = mermaid_with_max_width("packet\n  0: \"A\"\n  1: \"B\"", 17).unwrap();
    let st = single_row.text();
    assert!(st.lines().any(|l| l.starts_with("|||")), "{st}");
    assert_tokens_preserved(&st, &["bit0:A", "bit1:B"]);

    // A field whose last bit has no room for its number is listed, though its label is drawn.
    let cross = mermaid_with_max_width("packet\n  0: \"Flag\"\n  1-16: \"CrossRow\"", 17).unwrap();
    let ct = cross.text();
    assert!(
        ct.contains("bit 0: Flag") && ct.contains("bits 1-16:"),
        "{ct}"
    );
    assert_tokens_preserved(&ct, &["CrossRow"]);
}

#[test]
fn covers_narrow_wrapping_fallbacks_and_exact_width_boundaries() {
    // Exact min_width boundaries succeed whilst min_width - 1 refuses with --max-width.
    let mins: &[(&str, &str, usize)] = &[
        ("info", "info", 5),
        ("venn", "venn-beta\n  set A", 5),
        ("ishikawa", "ishikawa-beta\n  Root\n    Cat\n      Sub", 5),
        ("kanban", "kanban\n  todo[Do]\n    a[X]", 5),
        ("packet", "packet\n  0-3: \"H\"", 5),
        ("quadrant", "quadrantChart\n  A: [0.5, 0.5]", 5),
        ("treemap", "treemap-beta\n  \"R\"\n    \"L\": 5", 5),
        ("cynefin", "cynefin-beta\n  clear\n  \"K\"", 9),
        ("xychart", "xychart-beta\n  x-axis [A]\n  bar [1]", 10),
        ("radar", "radar-beta\n  axis A, B\n  curve c{1, 2}", 12),
        ("sankey", "sankey\nA,B,5", 12),
        ("wardley", "wardley\n  component A [0.5, 0.5]", 3),
    ];
    for &(family, source, min_w) in mins {
        let ok = mermaid_with_max_width(source, min_w)
            .unwrap_or_else(|e| panic!("{family} failed at min {min_w}: {e}"));
        assert!(ok.width() <= min_w, "{family}: {}", ok.width());
        let err = mermaid_with_max_width(source, min_w - 1).unwrap_err();
        assert!(err.contains("--max-width"), "{family}: {err}");
    }

    // 512 vs 513 column limit boundary in lines_to_frame.
    let at_512 = format!("railroad\nr = terminal(\"{}\") ;", "a".repeat(500));
    let e512 = mermaid_with_max_width(&at_512, 40).unwrap_err();
    assert!(e512.contains("--max-width of at least 512"), "{e512}");
    let at_513 = format!("railroad\nr = terminal(\"{}\") ;", "a".repeat(501));
    let e513 = mermaid_with_max_width(&at_513, 40).unwrap_err();
    assert!(e513.contains("512-column limit"), "{e513}");

    // Treemap compact-child fallback (inner < 5), nested box at inner == 5, and bar_w == 0.
    let tm = mermaid_with_max_width(
        "treemap-beta\n  \"Root\"\n    \"Branch\"\n      \"Leaf\": 5",
        8,
    )
    .unwrap();
    assert!(tm.width() <= 8);
    assert_tokens_preserved(&tm.text(), &["Root", "-Branch", "-Leaf"]);
    let tm_nested = mermaid_with_max_width("treemap-beta\n  \"R\"\n    \"L\": 5", 9).unwrap();
    assert!(
        tm_nested.width() <= 9 && tm_nested.text().contains("| +---+ |"),
        "{}",
        tm_nested.text()
    );
    let tm_leaf = mermaid_with_max_width("treemap-beta\n  \"Leaf\": 5", 6).unwrap();
    assert!(tm_leaf.width() <= 6 && !tm_leaf.text().contains('['));

    // Xychart and radar wrap both labels and multi-series values cleanly in order.
    let xy = mermaid_with_max_width(
        "xychart-beta\n  x-axis [VeryLongQuarter]\n  bar [100]\n  line [200]",
        15,
    )
    .unwrap();
    let xyt = xy.text();
    assert!(xy.width() <= 15);
    assert!(
        xyt.find("arter").unwrap() < xyt.find("100").unwrap(),
        "{xyt}"
    );
    assert_tokens_preserved(&xyt, &["VeryL", "ongQu", "arter", "100/200"]);

    let rad = mermaid_with_max_width(
        "radar-beta\n  axis ControlsMaturity, B\n  curve Alpha{80, 50}\n  curve Beta{10, 90}",
        14,
    )
    .unwrap();
    let rt = rad.text();
    assert!(rad.width() <= 14);
    assert!(rt.find("rity").unwrap() < rt.find("A=80").unwrap(), "{rt}");
    assert_tokens_preserved(
        &rt,
        &["Cont", "rols", "Matu", "rity", "A=80,B=10", "A=50,B=90"],
    );

    // Treeview & ishikawa deep nesting where prefix lead >= cap.
    let tv =
        mermaid_with_max_width("treeView-beta\n  \"R\"\n    \"A\"\n      \"DeepLeaf\"", 6).unwrap();
    assert!(tv.width() <= 6);
    assert_tokens_preserved(&tv.text(), &["DeepLeaf"]);
    let ish = mermaid_with_max_width("ishikawa-beta\n  Eff\n    Cat\n      DeepLeaf", 6).unwrap();
    assert!(ish.width() <= 6);
    assert_tokens_preserved(&ish.text(), &["DeepLeaf"]);

    // Sankey exact full == width boundary stays on one line.
    let sk = mermaid_with_max_width("sankey\nA,B,5", 16).unwrap();
    assert!(
        sk.text()
            .lines()
            .any(|l| l.trim_end() == "A (5) --(5)--> B")
    );

    // Railroad exact width boundary (no wrap at 24, wraps at 23) and nested >- / -> markers.
    let rr_src =
        "railroad\nr = sequence(nonterminal('aa'), nonterminal('bb'), nonterminal('cc')) ;";
    let exact = mermaid_with_max_width(rr_src, 24).unwrap();
    assert!(
        exact.text().contains("  o--[aa]--[bb]--[cc]--o"),
        "{}",
        exact.text()
    );
    let wrapped = mermaid_with_max_width(rr_src, 23).unwrap();
    let wt = wrapped.text();
    assert!(
        wt.contains("  o--[aa]--[bb]-->") && wt.contains("  >--[cc]--o"),
        "{wt}"
    );

    let nested = mermaid_with_max_width(
        "railroad\nr = optional(sequence(choice(nonterminal('a'), nonterminal('b')), nonterminal('cc'), nonterminal('dd'), nonterminal('ee'))) ;",
        26,
    )
    .unwrap();
    let nt = nested.text();
    assert!(
        nested.width() <= 26 && nt.contains("->") && nt.contains(">-[cc]--[dd]")
            || nt.contains(">-[dd]--[ee]"),
        "{nt}"
    );

    // Ishikawa spine width boundary (`effect.len() + 6` vs `*`).
    let bug = mermaid_with_max_width("ishikawa-beta\n  Bug", 20).unwrap();
    assert!(
        bug.text().contains("===========> [ Bug ]"),
        "{}",
        bug.text()
    );

    // The bit numbers of a packet at the widths where its rows change.
    let pkt_src = "packet\n  0-15: \"Src\"\n  16-31: \"Dst\"";
    let pkt_full = mermaid_with_max_width(pkt_src, 80).unwrap();
    let full_ruler = pkt_full.text().lines().next().unwrap().to_owned();
    assert!(
        full_ruler.starts_with("+0-") && full_ruler.contains("-31+"),
        "{full_ruler}"
    );

    let pkt_32 = mermaid_with_max_width(pkt_src, 32).unwrap();
    let ruler_32 = pkt_32.text().lines().next().unwrap().to_owned();
    assert!(
        pkt_32.width() <= 32 && ruler_32.contains("30+") && !ruler_32.contains("31"),
        "{ruler_32}"
    );

    let pkt_40 = mermaid_with_max_width(pkt_src, 40).unwrap();
    let ruler_40 = pkt_40.text().lines().next().unwrap().to_owned();
    assert_eq!(pkt_40.width(), 33, "{}", pkt_40.text());
    assert!(ruler_40.contains("31+"), "{ruler_40}");
}
