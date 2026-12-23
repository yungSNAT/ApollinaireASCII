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
    assert_eq!(family("quadrantChart\n  title Priority"), Some("quadrant"));
    assert_eq!(family("info showInfo"), Some("info"));
    assert_eq!(family("kanban\n  todo[To do]"), Some("kanban"));
    assert_eq!(family("sankey-beta\na,b,1"), Some("sankey"));
    assert_eq!(family("radar-beta\naxis A"), Some("radar"));
    assert_eq!(
        family("requirementDiagram\nrequirement r {}"),
        Some("requirement")
    );
    assert_eq!(family("ishikawa-beta\n  Event"), Some("ishikawa"));
    assert_eq!(family("venn-beta\n  set A"), Some("venn"));
    assert_eq!(family("cynefin-beta\n  complex"), Some("cynefin"));
    assert_eq!(
        family("wardley-beta\n  component A [0.5, 0.5]"),
        Some("wardley")
    );
    assert_eq!(family("C4Context\n  System(s, \"S\")"), Some("c4"));
    assert_eq!(family("usecase-beta\n  actor A"), Some("usecase"));
    assert_eq!(family("eventmodeling\n  tf 01 ui A"), Some("eventmodeling"));
    assert_eq!(family("swimlane\n  A --> B"), Some("swimlane"));
    assert_eq!(
        family("swimlane-beta LR\n  subgraph A\n  end"),
        Some("swimlane")
    );
    assert_eq!(family("agentflow TB\n  a[\"A\"]"), Some("agentflow"));
    assert_eq!(family("agentflow-beta TB\n  a[\"A\"]"), Some("agentflow"));
    assert_eq!(family("zenuml\n  Alice->Bob: Hi"), Some("zenuml"));
    assert_eq!(family("unknownDiagram\n  Event"), None);
    // Mermaid trims the text first, so front matter may follow blank lines.
    assert_eq!(family("\n  ---\ntitle: x\n---\npie"), Some("pie"));
    assert_eq!(family("graphic"), None);
    assert_eq!(family(""), None);
}

#[test]
fn short_and_beta_headers_identify_the_same_family() {
    for name in [
        "block",
        "xychart",
        "treemap",
        "packet",
        "treeView",
        "sankey",
        "radar",
        "ishikawa",
        "venn",
        "cynefin",
        "wardley",
        "usecase",
        "railroad",
        "swimlane",
        "agentflow",
    ] {
        assert_eq!(family(name), Some(name));
        assert_eq!(family(&format!("{name}-beta")), Some(name));
    }
    assert_eq!(family("architecture"), None);
}

#[test]
fn railroad_dialects_share_one_family() {
    assert_eq!(
        family("railroad-beta\n  a = terminal(\"x\") ;"),
        Some("railroad")
    );
    assert_eq!(
        family("railroad\n  a = terminal(\"x\") ;"),
        Some("railroad")
    );
    assert_eq!(
        family("railroad-ebnf-beta\n  a = \"x\" ;"),
        Some("railroad")
    );
    assert_eq!(
        family("railroad-abnf-beta\n  a = \"x\" ;"),
        Some("railroad")
    );
    assert_eq!(
        family("railroad-peg-beta\n  a <- \"x\" ;"),
        Some("railroad")
    );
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
fn continued_strings_keep_diagram_text_and_source_lines() {
    for eol in ["\n", "\r\n"] {
        let source = format!("'a\\{eol}b';{eol}render(`graph TD\\{eol}\\rA`);{eol}render(`pie`);");
        assert_eq!(
            template_literals(&source),
            [(3, "graph TD\rA".to_owned()), (5, "pie".to_owned())]
        );
    }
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

/// A Mermaid checkout with one fixture under `e2e/diagrams/all` for each family apollinaire
/// draws, bar `skip`.
fn checkout(name: &str, skip: &str) -> crate::shared::TempDir {
    let temp = crate::shared::TempDir::new(name).unwrap();
    let all = temp.0.join("e2e/diagrams/all");
    fs::create_dir_all(&all).unwrap();
    for (first, family) in FAMILIES {
        if *family != skip {
            fs::write(all.join(format!("{first}.mmd")), first).unwrap();
        }
    }
    temp
}

#[test]
fn the_corpus_reads_fixtures_specs_and_pages_and_skips_other_kinds() {
    let temp = checkout("xtask-corpus", "");
    let root = &temp.0;
    let specs = root.join("e2e/rendering/sub");
    let fixtures = root.join("e2e/diagrams/pie/pr");
    let pages = root.join("packages/mermaid/src/docs/syntax");
    for dir in [&specs, &fixtures, &pages] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(fixtures.join("b.mmd"), "pie\n  \"a\" : 1\n").unwrap();
    fs::write(fixtures.join("c.mmd"), "unknownDiagram\n  Event\n").unwrap();
    fs::write(fixtures.join(".gitkeep"), "").unwrap();
    fs::write(
        specs.join("a.spec.js"),
        "t(`journey\n  A: 5`);\nt(`unknownDiagram\nx`);\nt(`x`);\nt(`flowchart TB\\n`);\n",
    )
    .unwrap();
    fs::write(specs.join("b.spec.ts"), "t(`timeline\n  2026 : a`);\n").unwrap();
    fs::write(specs.join("a.js"), "t(`pie\n`);").unwrap();
    fs::write(
        pages.join("p.md"),
        "```mermaid\nmindmap\n  root\n```\n\n```mermaid\nblock\n  a\n```\n\n```mermaid\narchitecture-beta\n  service a[A]\n```\n",
    )
    .unwrap();
    let diagrams = corpus(root).unwrap();
    let missing = corpus(&root.join("absent"));
    let places: Vec<_> = diagrams
        .iter()
        .map(|d| (d.place.as_str(), d.family))
        .filter(|(place, _)| !place.starts_with("e2e/diagrams/all/"))
        .collect();
    assert_eq!(
        places,
        [
            ("e2e/diagrams/pie/pr/b.mmd:1", "pie"),
            ("e2e/rendering/sub/a.spec.js:1", "journey"),
            ("e2e/rendering/sub/b.spec.ts:1", "timeline"),
            ("packages/mermaid/src/docs/syntax/p.md:2", "mindmap"),
            ("packages/mermaid/src/docs/syntax/p.md:7", "block"),
            ("packages/mermaid/src/docs/syntax/p.md:12", "architecture"),
        ]
    );
    assert!(missing.is_err());
}

#[test]
fn the_corpus_fails_naming_a_source_or_family_with_no_diagram() {
    let temp = checkout("xtask-corpus-gap", "mindmap");
    let root = &temp.0;
    let specs = root.join("e2e/rendering");
    let pages = root.join("packages/mermaid/src/docs/syntax");
    for dir in [&specs, &pages] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(specs.join("a.spec.js"), "t(`pie\n  \"a\" : 1`);\n").unwrap();
    fs::write(pages.join("p.md"), "```js\nx\n```\n").unwrap();
    assert_eq!(
        corpus(root),
        Err("packages/mermaid/src/docs/syntax: no diagrams found".into())
    );
    fs::write(pages.join("p.md"), "```mermaid\npie\n```\n").unwrap();
    assert_eq!(corpus(root), Err("no mindmap diagrams found".into()));
    fs::write(
        pages.join("p.md"),
        "```mermaid\nmindmap\n  root\n```\n\n```mermaid\nblock\n  a\n```\n\n```mermaid\narchitecture-beta\n  service a[A]\n```\n",
    )
    .unwrap();
    assert!(corpus(root).is_ok());
}

#[test]
fn the_corpus_fails_naming_a_first_word_with_no_diagram_though_its_family_has_one() {
    // `graph` and `flowchart` draw one family, so a typo in either leaves the family drawn.
    let temp = checkout("xtask-corpus-word", "");
    let root = &temp.0;
    let pages = root.join("packages/mermaid/src/docs/syntax");
    fs::create_dir_all(root.join("e2e/rendering")).unwrap();
    fs::create_dir_all(&pages).unwrap();
    fs::write(
        root.join("e2e/rendering/a.spec.js"),
        "t(`pie\n  \"a\" : 1`);\n",
    )
    .unwrap();
    fs::write(pages.join("p.md"), "```mermaid\npie\n```\n").unwrap();
    fs::remove_file(root.join("e2e/diagrams/all/graph.mmd")).unwrap();
    assert_eq!(corpus(root), Err("no graph diagrams found".into()));
    fs::write(root.join("e2e/diagrams/all/graph.mmd"), "graph TD\n  A-->B").unwrap();
    assert!(corpus(root).is_ok());
}

#[test]
fn a_run_is_ran_refused_with_its_reason_failed_or_hung() {
    let failed = |code, written, out: &str, err: &str| {
        let (outcome, message) = classify(code, false, written, out.as_bytes(), err);
        assert_eq!(outcome, Outcome::Failed);
        message
    };
    assert_eq!(
        classify(Some(0), false, true, b"+--+\n", ""),
        (Outcome::Ran, String::new())
    );
    assert_eq!(
        classify(
            Some(1),
            false,
            true,
            b"",
            "apollinaire: Line 2: no\tsubgraphs\n"
        ),
        (Outcome::Refused, String::new())
    );
    // An input over the size limit is refused before all of it is read.
    assert_eq!(
        classify(Some(1), false, false, b"", "apollinaire: too big\n"),
        (Outcome::Refused, String::new())
    );
    assert_eq!(failed(Some(0), true, " \n", ""), "empty output");
    assert_eq!(
        failed(Some(1), true, "", "apollinaire: \n"),
        "exit 1: apollinaire:"
    );
    assert_eq!(
        failed(Some(1), true, "", "error: boom\n"),
        "exit 1: error: boom"
    );
    assert_eq!(
        failed(Some(0), false, "+--+\n", ""),
        "stopped reading its input"
    );
    // A panic before the input is read keeps its message.
    assert_eq!(
        failed(
            Some(101),
            false,
            "",
            "thread 'x' panicked at src/a.rs:1:2:\nindex out of range\n"
        ),
        "exit 101: thread 'x' panicked at src/a.rs:1:2: index out of range"
    );
    assert_eq!(failed(None, true, "", ""), "a signal:");
    assert_eq!(
        classify(None, true, true, b"+\n", ""),
        (Outcome::Hung, "hang: no result in 10s".into())
    );
}

#[test]
fn a_check_prints_each_failure_as_found_and_stops_after_3_hangs() {
    let diagram = |place: &str| Diagram {
        place: place.into(),
        family: "pie",
        text: place.into(),
    };
    let diagrams: Vec<_> = ["a", "b", "c", "d", "e", "f", "g"]
        .into_iter()
        .map(diagram)
        .collect();
    let outcome = |text: &str| match text {
        "a" => (Outcome::Ran, String::new()),
        "b" => (Outcome::Refused, "no".into()),
        "c" => (Outcome::Failed, "empty output".into()),
        _ => (Outcome::Hung, "hang".into()),
    };
    let (mut out, mut seen) = (Vec::new(), Vec::new());
    let result = check(
        &diagrams,
        |text| {
            seen.push(text.to_owned());
            Ok(outcome(text))
        },
        &mut out,
    );
    assert_eq!(result, Err("stopped after 3 hangs".into()));
    assert_eq!(seen, ["a", "b", "c", "d", "e", "f"]);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "Failed: c (pie): empty output\nFailed: d (pie): hang\n\
         Failed: e (pie): hang\nFailed: f (pie): hang\n"
    );

    let mut out = Vec::new();
    let result = check(&diagrams[..3], |text| Ok(outcome(text)), &mut out);
    assert_eq!(
        result,
        Err("apollinaire failed on the diagrams above".into())
    );
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "Failed: c (pie): empty output\n"
    );

    let mut out = Vec::new();
    assert_eq!(
        check(&diagrams[..2], |text| Ok(outcome(text)), &mut out),
        Ok(())
    );
    assert!(out.is_empty());
    let broken = check(&diagrams, |_| Err("Cannot run x".into()), &mut out);
    assert_eq!(broken, Err("Cannot run x".into()));
}

#[test]
fn a_check_stops_early_after_10_failures() {
    let diagrams: Vec<_> = (0..12)
        .map(|n| Diagram {
            place: n.to_string(),
            family: "pie",
            text: String::new(),
        })
        .collect();
    let (mut out, mut runs) = (Vec::new(), 0);
    let result = check(
        &diagrams,
        |_| {
            runs += 1;
            Ok((Outcome::Failed, "exit 2".into()))
        },
        &mut out,
    );
    assert_eq!(result, Err("stopped early after 10 failures".into()));
    assert_eq!(runs, 10);
    assert_eq!(String::from_utf8(out).unwrap().lines().count(), 10);
}

/// A stand-in for apollinaire in `dir` that runs `body`.
#[cfg(unix)]
fn stub(dir: &Path, body: &str) -> String {
    let path = dir.join("apollinaire");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    fs::set_permissions(&path, mode).unwrap();
    path.to_string_lossy().into_owned()
}

#[cfg(unix)]
#[test]
fn a_run_draws_the_whole_corpus_and_an_error_names_the_checkout() {
    let temp = checkout("xtask-corpus-run", "");
    let root = &temp.0;
    let pages = root.join("packages/mermaid/src/docs/syntax");
    fs::create_dir_all(root.join("e2e/rendering")).unwrap();
    fs::create_dir_all(&pages).unwrap();
    fs::write(root.join("e2e/rendering/a.spec.js"), "t(`pie\n  a`);\n").unwrap();
    fs::write(pages.join("p.md"), "```mermaid\npie\n```\n").unwrap();
    let drawn = stub(root, "cat > /dev/null; echo drawn; echo x >> \"$0.runs\"");
    assert_eq!(run(&drawn, root), Ok(()));
    let runs = fs::read_to_string(root.join("apollinaire.runs")).unwrap();
    assert_eq!(runs.lines().count(), FAMILIES.len() + 2);
    let error = run("absent/apollinaire", root).unwrap_err();
    let head = "Mermaid corpus at unknown: Cannot run absent/apollinaire: ";
    assert!(error.starts_with(head), "{error}");
}

#[cfg(unix)]
#[test]
fn a_diagram_past_the_limit_is_stopped_and_counts_as_a_hang() {
    let temp = crate::shared::TempDir::new("xtask-corpus-hang").unwrap();
    let slow = stub(&temp.0, "exec sleep 60");
    let start = Instant::now();
    let (outcome, _) = draw(&slow, "pie", Duration::from_millis(50)).unwrap();
    assert_eq!(outcome, Outcome::Hung);
    assert!(start.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_checkout_is_named_by_its_commit() {
    let temp = crate::shared::TempDir::new("xtask-corpus-commit").unwrap();
    let git = |args: &str| {
        let git = Command::new("git")
            .arg("-C")
            .arg(&temp.0)
            .args(args.split(' '))
            .status();
        assert!(git.unwrap().success(), "{args}");
    };
    git("init -q");
    assert_eq!(commit(&temp.0), "unknown");
    git(
        "-c user.name=t -c user.email=t@example.com -c commit.gpgsign=false commit -q --allow-empty -m t",
    );
    let head = commit(&temp.0);
    assert!(
        head.len() >= 40 && head.bytes().all(|b| b.is_ascii_hexdigit()),
        "{head}"
    );
}
