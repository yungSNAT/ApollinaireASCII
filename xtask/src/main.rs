// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Release packaging, the conversion speed benchmark, the test suites run outside Cargo and the
//! Mermaid corpus check.
//! Run from the repository with `cargo run --locked --manifest-path xtask/Cargo.toml -- <command>`.
use std::{path::Path, process::ExitCode};

mod corpus;
mod deb;
mod manifests;
mod notices;
mod rpm;
mod shared;
mod speed;
mod suites;

const USAGE: &str = "Usage:
  xtask deb <release folder> <version> <amd64|arm64> <output .deb>
  xtask rpm <release folder> <version> <x86_64|aarch64> <output .rpm>
  xtask manifests <tag> <SHA256SUMS.txt> <output folder>
  xtask notices
  xtask speed <apollinaire> <ascii-image-converter> <chafa> [work folder]
  xtask editors <apollinaire>
  xtask code-exports <apollinaire>
  xtask mermaid-corpus <apollinaire> <mermaid checkout>";

fn main() -> ExitCode {
    // nosemgrep: rust.lang.security.args.args -- a maintainer tool's subcommand and paths; no access decision rests on them
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["deb", src, version, arch, out] => {
            deb::build(Path::new(src), version, arch, Path::new(out))
        }
        ["rpm", src, version, arch, out] => {
            rpm::build(Path::new(src), version, arch, Path::new(out))
        }
        ["manifests", tag, sums, out] => manifests::write(tag, Path::new(sums), Path::new(out)),
        ["notices"] => notices::refresh(Path::new(".")),
        ["speed", apo, aic, chafa] => speed::run(apo, aic, chafa, None),
        ["speed", apo, aic, chafa, work] => speed::run(apo, aic, chafa, Some(Path::new(work))),
        ["editors", apo] => suites::editors(apo),
        ["code-exports", apo] => suites::code_exports(apo),
        ["mermaid-corpus", apo, mermaid] => corpus::run(apo, Path::new(mermaid)),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
