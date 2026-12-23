// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use crate::cli_support;

use apollinaire_ascii::diagram::{Budget, architecture, block};
use cli_support::cli_stdin;
use std::{fs, path::Path};

/// The command's error output for `source`.
fn refused(args: &[&str], source: &str) -> String {
    let output = cli_stdin(args, source.as_bytes());
    assert_eq!(output.status.code(), Some(1));
    String::from_utf8(output.stderr).unwrap()
}

/// A header, then `count` numbered statements, then a control byte every parser refuses.
fn statements(header: &str, statement: &str, count: usize) -> String {
    let mut source = header.to_owned();
    for n in 0..count {
        source += &format!("\n  {statement}{n}");
    }
    source + "\n\u{1}"
}

#[test]
fn text_over_the_byte_budget_is_refused_unparsed() {
    // A control byte on line 1 is the first thing a parser refuses; the size is refused first,
    // with or without --best-effort, which refuses text over the budget rather than trimming it.
    let over = "\u{1}".repeat(Budget::STRICT.max_bytes + 1);
    let error = "The diagram is 65537 bytes, over the budget of 65536 bytes";
    assert_eq!(Budget::STRICT.check(&over).unwrap_err(), error);
    for args in [
        &["diagram", "--budget", "strict", "-"][..],
        &["diagram", "--budget", "strict", "--best-effort", "-"],
    ] {
        assert_eq!(refused(args, &over), format!("apollinaire: {error}\n"));
    }
    assert!(refused(&["diagram", "--budget", "strict", "-"], "\u{1}").contains("0x01"));
    // Each limit is the most the budget takes.
    let small = Budget {
        max_bytes: 9,
        max_statements: 2,
    };
    assert!(small.check("a\r%%\r\n\n b").is_ok());
    assert_eq!(
        small.check("a\n\nb\n%% cd").unwrap_err(),
        "The diagram is 10 bytes, over the budget of 9 bytes"
    );
    assert_eq!(
        small.check("a\nb\nc").unwrap_err(),
        "Line 3: statement 3 is over the budget of 2 statements"
    );
}

#[test]
fn block_and_architecture_stop_at_the_statement_budget() {
    // Reading on would reach the control byte on the line after the last statement.
    let error = "apollinaire: Line 1025: statement 1025 is over the budget of 1024 statements\n";
    for source in [
        statements("block-beta", "b", 1024),
        statements("architecture-beta", "service s", 1024),
    ] {
        assert_eq!(
            refused(&["diagram", "--budget", "strict", "-"], &source),
            error
        );
    }
    // The block parser reads one line at a time and stops at its own limit on blocks; the
    // architecture parser copies and sorts its lines, so it counts them first.
    assert_eq!(
        block(&statements("block-beta", "b", 2048)).unwrap_err(),
        "Line 1026: a block diagram has at most 1024 blocks"
    );
    assert_eq!(
        architecture(&statements("architecture-beta", "service s", 65_536)).unwrap_err(),
        "Line 65537: statement 65537 is over the budget of 65536 statements"
    );
}

#[test]
fn every_fixture_renders_unchanged_under_the_default_budget() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for guide in ["README.md", "docs/CLI.md"] {
        let text = fs::read_to_string(root.join(guide)).unwrap();
        Budget::DEFAULT.check(&text).unwrap();
    }
    let mut checked = 0;
    for folder in fs::read_dir(root.join("tests/fixtures")).unwrap() {
        let folder = folder.unwrap().path();
        if !folder.is_dir() {
            continue;
        }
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
                .map(str::trim);
            let mut args = vec!["diagram", "--budget", "default"];
            if let Some(width) = width {
                args.extend(["--max-width", width]);
            }
            args.push("-");
            let output = cli_stdin(&args, source.as_bytes());
            let golden = fs::read_to_string(path.with_extension("txt"))
                .unwrap()
                .replace("\r\n", "\n");
            assert_eq!(
                String::from_utf8(output.stdout).unwrap(),
                golden,
                "{}",
                path.display()
            );
            checked += 1;
        }
    }
    assert!(checked > 0);
}
