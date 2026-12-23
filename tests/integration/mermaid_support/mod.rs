// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Golden-fixture and frame checks shared by the Mermaid tests.
// Each test file uses only some of these.
#![allow(dead_code, unused_imports)]

use apollinaire_ascii::{
    Frame,
    diagram::{mermaid, mermaid_with_max_width},
};
use std::{fs, path::Path};

/// Each `tests/fixtures/<folder>/*.mmd` drawn matches the `.txt` beside it. A
/// `%% max-width: N` first line draws it within N columns. `BLESS=1` rewrites
/// the expected files.
pub fn golden(folder: &str, count: usize, default_width: Option<usize>) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(folder);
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
        if let Some(limit) = width.or(default_width) {
            assert!(frame.width() <= limit, "{}:\n{drawn}", path.display());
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
    assert_eq!(checked, count);
}

pub fn assert_ascii(frame: &Frame) {
    assert!(
        frame.cells().iter().all(|b| (32..=126).contains(b)),
        "non-ASCII cell in frame:\n{}",
        frame.text()
    );
    assert!(
        frame
            .text()
            .bytes()
            .all(|b| b == b'\n' || (32..=126).contains(&b))
    );
}

/// The drawing's rows without the right padding.
pub fn rows(frame: Frame) -> Vec<String> {
    frame
        .text()
        .lines()
        .map(|line| line.trim_end().to_owned())
        .collect()
}
