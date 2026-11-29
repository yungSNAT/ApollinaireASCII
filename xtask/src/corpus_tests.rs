// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_family_is_named_by_the_first_statement_after_front_matter_and_comments() {
    assert_eq!(family("graph TD\n  A-->B"), Some("flowchart"));
    assert_eq!(
        family("\n  %% note\n  gitGraph\n  commit"),
        Some("gitGraph")
    );
    assert_eq!(family("---\ntitle: x\n---\npie title Pets"), Some("pie"));
    assert_eq!(family("stateDiagram-v2\n[*] --> A"), Some("state"));
    assert_eq!(family("timeline\n  title T"), Some("timeline"));
    assert_eq!(family("sankey-beta\na,b,1"), None);
    assert_eq!(family("graphic"), None);
    assert_eq!(family(""), None);
}

#[test]
fn template_literals_skip_strings_comments_and_substitutions() {
    let source = "it('a `b`', () => {\n  // `not this`\n  render(`graph TD\n  A-->B`);\n  \
                  x(`pie ${t}`);\n  y(\"`q`\");\n  z(`a\\`b`);\n  /* it's `not` this */\n  \
                  w(`flowchart TB\\n\\tA\\${x}\\\n`);\n});\n";
    assert_eq!(
        template_literals(source),
        [
            (3, "graph TD\n  A-->B".to_owned()),
            (7, "a`b".to_owned()),
            (9, "flowchart TB\n\tA${x}".to_owned())
        ]
    );
}

#[test]
fn markdown_blocks_take_mermaid_fences_only() {
    let page =
        "# T\n```mermaid-example\npie\n  \"a\" : 1\n```\n```js\nx\n```\n```mermaid\ngantt\n```\n";
    assert_eq!(
        markdown_blocks(page),
        [
            (3, "pie\n  \"a\" : 1\n".to_owned()),
            (10, "gantt\n".to_owned())
        ]
    );
}

#[test]
fn the_corpus_reads_fixtures_specs_and_pages_and_counts_other_kinds() {
    let temp = crate::shared::TempDir::new("xtask-corpus").unwrap();
    let root = &temp.0;
    let specs = root.join("e2e/rendering/sub");
    let fixtures = root.join("e2e/diagrams/pie/pr");
    let pages = root.join("packages/mermaid/src/docs/syntax");
    for dir in [&specs, &fixtures, &pages] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(fixtures.join("b.mmd"), "pie\n  \"a\" : 1\n").unwrap();
    fs::write(fixtures.join("c.mmd"), "sankey-beta\na,b,1\n").unwrap();
    fs::write(fixtures.join(".gitkeep"), "").unwrap();
    fs::write(
        specs.join("a.spec.js"),
        "t(`journey\n  A: 5`);\nt(`sankey-beta\nx`);\nt(`x`);\nt(`flowchart TB\\n`);\n",
    )
    .unwrap();
    fs::write(specs.join("b.spec.ts"), "t(`timeline\n  2026 : a`);\n").unwrap();
    fs::write(specs.join("a.js"), "t(`pie\n`);").unwrap();
    fs::write(pages.join("p.md"), "```mermaid\nmindmap\n  root\n```\n").unwrap();
    let (diagrams, other) = corpus(root).unwrap();
    let missing = corpus(&root.join("absent"));
    let places: Vec<_> = diagrams
        .iter()
        .map(|d| (d.place.as_str(), d.family))
        .collect();
    assert_eq!(
        places,
        [
            ("e2e/diagrams/pie/pr/b.mmd:1", "pie"),
            ("e2e/rendering/sub/a.spec.js:1", "journey"),
            ("e2e/rendering/sub/b.spec.ts:1", "timeline"),
            ("packages/mermaid/src/docs/syntax/p.md:2", "mindmap"),
        ]
    );
    assert_eq!(other, 2);
    assert!(missing.is_err());
}

#[test]
fn a_run_is_drawn_refused_with_its_reason_or_wrong() {
    let wrong = |code, hung, out: &str, err: &str| {
        let (outcome, message) = classify(code, hung, true, out.as_bytes(), err);
        assert_eq!(outcome, Outcome::Wrong);
        message
    };
    assert_eq!(
        classify(Some(0), false, true, b"+--+\n", ""),
        (Outcome::Drawn, String::new())
    );
    assert_eq!(
        classify(
            Some(1),
            false,
            true,
            b"",
            "apollinaire: Line 2: no\tsubgraphs\n"
        ),
        (Outcome::Refused, "Line 2: no subgraphs".into())
    );
    assert_eq!(wrong(Some(0), false, " \n", ""), "empty output");
    assert_eq!(
        wrong(Some(1), false, "", "apollinaire: \n"),
        "exit 1: apollinaire:"
    );
    assert_eq!(
        wrong(Some(1), false, "", "error: boom\n"),
        "exit 1: error: boom"
    );
    assert_eq!(
        classify(Some(0), false, false, b"+--+\n", ""),
        (Outcome::Wrong, "stopped reading its input".into())
    );
    assert_eq!(
        wrong(
            Some(101),
            false,
            "",
            "thread 'x' panicked at src/a.rs:1:2:\nindex out of range\n"
        ),
        "exit 101: thread 'x' panicked at src/a.rs:1:2: index out of range"
    );
    assert_eq!(wrong(None, false, "", ""), "a signal:");
    assert_eq!(wrong(None, true, "+\n", ""), "hang: no result in 10s");
}

#[test]
fn the_summary_counts_each_source_and_family_and_lists_the_wrong_ones() {
    let diagram = |place: &str, family| Diagram {
        place: place.into(),
        family,
        text: String::new(),
    };
    let (docs, test, crash) = (
        diagram("packages/mermaid/src/docs/syntax/pie.md:3", "pie"),
        diagram("e2e/diagrams/pie/a.mmd:1", "pie"),
        diagram("e2e/rendering/timeline.spec.ts:9", "timeline"),
    );
    let rows = [
        (&docs, Outcome::Drawn, String::new()),
        (&test, Outcome::Refused, "Line 1: no".into()),
        (&crash, Outcome::Wrong, "empty output".into()),
    ];
    assert_eq!(
        summary("Head.", &rows),
        "Head.\n\n| Source | Family | Diagrams | Drawn | Refused | Wrong |\n\
         | --- | --- | ---: | ---: | ---: | ---: |\n\
         | docs | pie | 1 | 1 | 0 | 0 |\n\
         | tests | pie | 1 | 0 | 1 | 0 |\n\
         | tests | timeline | 1 | 0 | 0 | 1 |\n\
         | all | all | 3 | 1 | 1 | 1 |\n\
         \nWrong: `e2e/rendering/timeline.spec.ts:9`: empty output\n"
    );
}
