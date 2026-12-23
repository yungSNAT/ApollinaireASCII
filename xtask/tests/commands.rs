// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! The commands `suites.rs` does not run, through the binary: packaging failures, the notices
//! refresh, the speed benchmark against stand-in converters and the usage text.
#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

const RULE: &str = "============================================================";

/// Stands in for apollinaire and the 3 programs the benchmark runs beside it: `magick` writes the
/// picture it is asked for, `aic` refuses a PNG and `chafa` writes 2 bytes outside ASCII.
const CONVERTER: &str = r#"#!/usr/bin/env bash
name=$(basename "$0")
case "$name $1" in
  *" --version" | *" -version") printf '%s 9.9\nsecond line\n' "$name" ;;
  "magick "*) printf picture > "${@: -1}" ;;
  "aic "*.png) printf '%s: no PNG support\nsecond line\n' "$name" >&2; exit 1 ;;
  "chafa "*) printf '\xc3\xa9\n' ;;
  *) echo art ;;
esac
"#;

/// A folder of executable files, with an empty temporary folder, removed when dropped.
struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        // nosemgrep: rust.lang.security.temp-dir.temp-dir -- a test fixture folder; no security decision rests on it
        let root = std::env::temp_dir().join(format!("xtask-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("tmp")).unwrap();
        let fixture = Self(root);
        for (file, text) in files {
            fixture.write(file, text);
        }
        fixture
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }

    /// Run xtask here with the fixture's `bin` first on PATH; return its exit code, stdout and
    /// stderr. No command may leave anything in the temporary folder.
    fn xtask(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let path = std::env::var("PATH").unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(args)
            .current_dir(&self.0)
            .env("PATH", format!("{}:{path}", self.0.join("bin").display()))
            .env("TMPDIR", self.0.join("tmp"))
            .env("CARGO_HOME", self.0.join("cargo"))
            .output()
            .unwrap();
        let left = fs::read_dir(self.0.join("tmp")).unwrap().count();
        assert_eq!(left, 0, "{args:?} left a temporary folder");
        (
            out.status.code(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn an_unknown_command_prints_the_usage_and_fails() {
    let fixture = Fixture::new("usage", &[]);
    for args in [&[][..], &["deb"], &["unknown"]] {
        let (code, stdout, stderr) = fixture.xtask(args);
        assert_eq!((code, stdout.as_str()), (Some(1), ""), "{args:?}");
        assert!(stderr.starts_with("Usage:\n  xtask deb "), "{stderr}");
    }
}

#[test]
fn a_missing_input_is_named() {
    let fixture = Fixture::new("missing", &[]);
    for (args, what) in [
        (
            ["manifests", "v0.5.0", "SUMS.txt", "out"].as_slice(),
            "Cannot read SUMS.txt",
        ),
        (
            &["mermaid-corpus", "bin/apo", "mermaid"],
            "mermaid/e2e/diagrams",
        ),
    ] {
        let (code, _, stderr) = fixture.xtask(args);
        let error = format!("{what}: No such file or directory (os error 2)\n");
        assert_eq!((code, stderr), (Some(1), error));
    }
}

#[test]
fn a_package_that_cannot_be_staged_names_what_failed() {
    let fixture = Fixture::new(
        "staging",
        &[
            ("release/apollinaire", ""),
            ("release/man/apollinaire.1", ""),
            ("bin/gzip", "#!/bin/sh\nexit 3\n"),
        ],
    );
    for (args, error) in [
        (
            ["deb", "release", "0.5.0", "amd64", "out.deb"],
            "\"gzip\" failed: exit status: 3\n",
        ),
        (
            ["rpm", "absent", "0.5.0", "x86_64", "out.rpm"],
            "absent/apollinaire: No such file or directory (os error 2)\n",
        ),
    ] {
        let (code, _, stderr) = fixture.xtask(&args);
        assert_eq!((code, stderr.as_str()), (Some(1), error));
        assert!(!fixture.0.join(args[4]).exists());
    }
}

#[test]
fn a_notices_refresh_needs_every_locked_crate_then_rewrites_the_bundle() {
    let bundle = "web/THIRD_PARTY_NOTICES.txt";
    let checked = "Bundle\nLocked dependencies checked ";
    let before = format!("{checked}1 May 2026.\n\n{RULE}\ngone 0.1.0\nLicence: MIT\n\nstale\n");
    let lock = "[[package]]\nname = \"beta\"\nversion = \"2.0.0\"\nsource = \"registry\"\n";
    let fixture = Fixture::new(
        "refresh",
        &[
            ("Cargo.lock", lock),
            (bundle, &before),
            ("cargo/registry/src/index/other-1.0.0/Cargo.toml", ""),
        ],
    );
    let (code, _, stderr) = fixture.xtask(&["notices"]);
    assert_eq!(code, Some(1));
    assert!(stderr.starts_with("beta 2.0.0 is not in "), "{stderr}");
    assert_eq!(fixture.read(bundle), before);

    let folder = "cargo/registry/src/index/beta-2.0.0";
    fixture.write(&format!("{folder}/Cargo.toml"), "license = \"MIT\"\n");
    fixture.write(&format!("{folder}/LICENSE"), "mit text\n");
    let done = (Some(0), String::new(), String::new());
    assert_eq!(fixture.xtask(&["notices"]), done);
    let after = fixture.read(bundle);
    let (date, sections) = after
        .strip_prefix(checked)
        .and_then(|rest| rest.split_once('.'))
        .unwrap();
    assert_ne!(date, "1 May 2026");
    assert_eq!(
        sections,
        format!(
            " Includes native and browser dependencies.\n\n\
             {RULE}\nbeta 2.0.0\nLicence: MIT\n\n--- LICENSE ---\nmit text\n\n\n"
        )
    );
}

/// What the benchmark prints with the stand-ins, each time shown as `N ms`.
fn expected_speeds() -> String {
    let mut lines = String::from(
        "apo 9.9\nsecond line\naic 9.9\nsecond line\nchafa 9.9\nmagick 9.9\n\
         big.jpg: 7 bytes\nhd.png: 7 bytes\nbig.png: 7 bytes\n",
    );
    for picture in ["big.jpg", "hd.png", "big.png"] {
        for (name, outside) in [
            ("apollinaire", 0),
            ("apollinaire-dither", 0),
            ("ascii-image-converter", 0),
            ("chafa", 2),
        ] {
            let name = format!("{name} {picture}");
            lines += &if name.starts_with("ascii") && picture.ends_with("png") {
                format!("{name}: refused: aic: no PNG support\n")
            } else {
                format!("{name}: {outside} bytes outside printable ASCII\n{name}: N ms\n")
            };
        }
    }
    lines
}

#[test]
fn the_speed_benchmark_times_each_converter_on_each_picture() {
    let programs = ["bin/apo", "bin/aic", "bin/chafa", "bin/magick"];
    let mut files = programs.map(|program| (program, CONVERTER)).to_vec();
    files.push(("work/kept", ""));
    let fixture = Fixture::new("speed", &files);
    for work in [&[][..], &["work"]] {
        let args = [&["speed", "bin/apo", "bin/aic", "bin/chafa"], work].concat();
        let (code, stdout, stderr) = fixture.xtask(&args);
        assert_eq!((code, stderr.as_str()), (Some(0), ""));
        let untimed: String = stdout
            .lines()
            .map(|line| match line.strip_suffix(" ms") {
                Some(timed) => {
                    let (name, time) = timed.rsplit_once(' ').unwrap();
                    assert!(time.parse::<u32>().is_ok(), "{line}");
                    format!("{name} N ms\n")
                }
                None => format!("{line}\n"),
            })
            .collect();
        assert_eq!(untimed, expected_speeds());
        // Only a named work folder keeps the pictures.
        assert_eq!(fixture.0.join("work/big.png").exists(), !work.is_empty());
    }
}
