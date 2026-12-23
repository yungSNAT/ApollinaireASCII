// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! The editors and code-exports suites run the same commands, in the same folders, with the same
//! variables, as the shell scripts they replaced. The golden traces were recorded from
//! editors/test.sh and tests/code_exports/run.sh against the stub below.
#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};

/// Stands in for every tool the suites run.
const STUB: &str = r#"#!/usr/bin/env bash
# Stands in for a tool the suites run: appends its name, folder, arguments and the variables the
# suites set to $TRACE, with the fake repository's path and temporary names left out.
name=$(basename "$0")
here=${PWD#"$ROOT"}
line="$name [${here:-/}] $* APOLLINAIRE=${APOLLINAIRE-unset} DOTNET_NOLOGO=${DOTNET_NOLOGO-unset} DOTNET_CLI_TELEMETRY_OPTOUT=${DOTNET_CLI_TELEMETRY_OPTOUT-unset}"
printf '%s\n' "$line" | sed -E "s#$ROOT/##g; s#tmp/[^]/ ]+#tmp/X#g" >> "$TRACE"
case "$name $1" in
  "nvim --version" | "emacs --version") printf '%s 9.9\nsecond line\n' "$name" ;;
  "nvim --headless") if [ -n "${STUB_STDERR:-}" ]; then echo "nvim says $STUB_STDERR" >&2; exit 3; fi ;;
  "gofmt -l") if [ -n "${STUB_GOFMT:-}" ]; then echo main.go; fi ;;
  "apollinaire import") : > "${@: -1}" ;;
  "apollinaire claude-hook")
    if [ "$2" = "${STUB_SILENT_HOOK-unset}" ]; then
      :
    elif [ "$2" = "--markdown" ]; then
      printf '```text\n```\n'
    else
      printf '{"hookSpecificOutput":{"hookEventName":"PostToolUse","additionalContext":"ok"}}\n'
    fi
    ;;
esac
if [ "$(wc -l < "$TRACE")" -eq "${STUB_FAIL_AT:-0}" ]; then exit 9; fi
"#;

const TOOLS: [&str; 10] = [
    "nvim", "emacs", "npm", "node", "python3", "ruby", "dotnet", "bun", "go", "gofmt",
];

/// A repository with the files the suites read, stubs for their tools and a temporary folder.
fn fake_root(name: &str) -> PathBuf {
    // nosemgrep: rust.lang.security.temp-dir.temp-dir -- a test fixture folder; no security decision rests on it
    let root = std::env::temp_dir().join(format!("xtask-suites-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for dir in [
        "editors/emacs",
        "editors/nvim",
        "tests/code_exports/go",
        "tests/code_exports/out",
        "bin",
        "stubs",
        "tmp",
    ] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    for file in [
        "editors/emacs/apollinaire.el",
        "editors/emacs/apollinaire-tests.el",
        "editors/emacs/README.md",
        "editors/nvim/test.lua",
        "tests/code_exports/once.json",
        "tests/code_exports/loop.json",
        "tests/code_exports/out/stale.js",
    ] {
        fs::write(root.join(file), "").unwrap();
    }
    for stub in [root.join("stubs/stub"), root.join("bin/apollinaire")] {
        fs::write(&stub, STUB).unwrap();
        fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    }
    for tool in TOOLS {
        symlink("stub", root.join("stubs").join(tool)).unwrap();
    }
    root
}

/// Run an xtask suite in a fake repository; return its exit code, stdout, stderr and trace.
fn suite(
    name: &str,
    command: &str,
    extra: &[(&str, &str)],
) -> (Option<i32>, String, String, String) {
    let root = fake_root(name);
    let trace = root.join("trace.txt");
    let path = format!(
        "{}:{}",
        root.join("stubs").display(),
        std::env::var("PATH").unwrap()
    );
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args([command, "bin/apollinaire"])
        .current_dir(&root)
        .env("PATH", path)
        .env("ROOT", &root)
        .env("TMPDIR", root.join("tmp"))
        .env("TRACE", &trace)
        .env("STUB_GOFMT", "")
        .envs(extra.iter().copied())
        .env_remove("APOLLINAIRE")
        .env_remove("DOTNET_NOLOGO")
        .env_remove("DOTNET_CLI_TELEMETRY_OPTOUT")
        .output()
        .unwrap();
    let traced = fs::read_to_string(&trace).unwrap_or_default();
    assert!(
        !out.status.success() || !root.join("tests/code_exports/go/main.go").exists(),
        "main.go left"
    );
    fs::remove_dir_all(&root).unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
        traced,
    )
}

fn golden(name: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden/suites")
            .join(name),
    )
    .unwrap()
}

#[test]
fn editors_runs_what_the_shell_script_ran() {
    let (code, stdout, _, trace) = suite("editors", "editors", &[]);
    assert_eq!(code, Some(0));
    assert_eq!(
        stdout,
        "nvim 9.9
emacs 9.9
"
    );
    assert_eq!(trace, golden("editors.trace"));
}

#[test]
fn code_exports_runs_what_the_shell_script_ran() {
    let (code, stdout, _, trace) = suite("code-exports", "code-exports", &[]);
    assert_eq!(code, Some(0));
    assert_eq!(stdout, "");
    assert_eq!(trace, golden("code-exports.trace"));
}

#[test]
fn code_exports_stops_at_an_unformatted_go_export() {
    let (code, stdout, _, trace) = suite("gofmt", "code-exports", &[("STUB_GOFMT", "1")]);
    assert_eq!(code, Some(1));
    assert_eq!(stdout, "");
    assert_eq!(trace, golden("code-exports-gofmt.trace"));
}

#[test]
fn a_missing_binary_runs_nothing() {
    let root = fake_root("missing");
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["editors", "bin/absent"])
        .current_dir(&root)
        .output()
        .unwrap();
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "bin/absent: no such file
"
    );
}

#[test]
fn a_failing_tool_s_stderr_reaches_the_terminal() {
    let (code, _, stderr, _) = suite("stderr", "editors", &[("STUB_STDERR", "Lumbridge")]);
    assert_eq!(code, Some(1));
    assert!(stderr.contains("nvim says Lumbridge\n"), "{stderr}");
    let last = stderr.lines().last().unwrap_or_default();
    assert!(
        last.starts_with("nvim ") && last.ends_with(" failed: exit status: 3"),
        "{stderr}"
    );
}

/// Every tool but `gofmt -l`, whose listing alone counts, ends its suite when it fails.
#[test]
fn each_suite_stops_at_the_first_tool_that_fails() {
    for command in ["editors", "code-exports"] {
        let trace = golden(&format!("{command}.trace"));
        let tools: Vec<_> = trace.split_inclusive('\n').collect();
        for (index, tool) in tools.iter().enumerate() {
            if tool.starts_with("gofmt ") {
                continue;
            }
            let step = (index + 1).to_string();
            let name = format!("{command}-{step}");
            let (code, _, stderr, ran) = suite(&name, command, &[("STUB_FAIL_AT", &step)]);
            assert_eq!(code, Some(1), "{tool}");
            assert_eq!(ran, tools[..=index].concat());
            assert!(stderr.ends_with(" failed: exit status: 9\n"), "{stderr}");
        }
    }
}

#[test]
fn editors_fails_when_the_claude_hook_writes_no_drawing() {
    for (name, silent, error) in [
        (
            "markdown",
            "--markdown",
            "claude-hook --markdown did not emit a text block: \n",
        ),
        (
            "event",
            "",
            "claude-hook PostToolUse did not emit expected JSON: \n",
        ),
    ] {
        let (code, _, stderr, _) = suite(name, "editors", &[("STUB_SILENT_HOOK", silent)]);
        assert_eq!(code, Some(1));
        assert_eq!(stderr, error);
    }
}
