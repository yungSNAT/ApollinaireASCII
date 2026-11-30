// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Refreshes `web/THIRD_PARTY_NOTICES.txt` from `Cargo.lock`, as `THIRD_PARTY_NOTICES.md`
//! describes: a section for each locked package with a `source`, in the lock's order, then the
//! sections with a `Source:` line. A section already there is kept as written; a new one is
//! built from the package's `license` field and licence files in Cargo's registry, so run
//! `cargo fetch --locked` first.
use crate::shared::fail;
use std::{
    fs,
    path::{Path, PathBuf},
};

const RULE: &str = "============================================================";
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub fn refresh(root: &Path) -> Result<(), String> {
    let path = root.join("web/THIRD_PARTY_NOTICES.txt");
    let lock_path = root.join("Cargo.lock");
    let lock = fs::read_to_string(&lock_path).map_err(fail(&lock_path))?;
    let notices = fs::read_to_string(&path).map_err(fail(&path))?;
    let registry = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".cargo")))
        .ok_or("no CARGO_HOME or home folder")?
        .join("registry/src");
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs()
        / 86_400;
    let refreshed = rebuild(&notices, &locked(&lock), &date(days), |package| {
        section(&package_dir(&registry, package)?, package)
    })?;
    fs::write(&path, refreshed).map_err(fail(&path))
}

/// `name version` of every locked package with a `source`, in the lock's order.
fn locked(lock: &str) -> Vec<String> {
    lock.split("[[package]]")
        .skip(1)
        .filter_map(|block| {
            let field = |key: &str| {
                block.lines().find_map(|line| {
                    line.strip_prefix(key)?
                        .strip_prefix(" = \"")?
                        .strip_suffix('"')
                })
            };
            field("source")?;
            Some(format!("{} {}", field("name")?, field("version")?))
        })
        .collect()
}

/// A `name version` heading, as `tests/notices.rs` reads one.
fn is_package_heading(heading: &str) -> bool {
    heading.split_once(' ').is_some_and(|(name, version)| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            && version.starts_with(|c: char| c.is_ascii_digit())
            && !version.contains(' ')
    })
}

/// The notices with one section for each of `locked`, the date on the second line set to
/// `date`, stale and duplicate package sections dropped and the `Source:` sections kept last.
fn rebuild(
    notices: &str,
    locked: &[String],
    date: &str,
    mut new_section: impl FnMut(&str) -> Result<String, String>,
) -> Result<String, String> {
    let lines: Vec<&str> = notices.lines().collect();
    let starts: Vec<usize> = (0..lines.len())
        .filter(|&at| {
            lines[at] == RULE
                && lines.get(at + 1).is_some_and(|heading| {
                    is_package_heading(heading)
                        || lines.get(at + 2).is_some_and(|l| l.starts_with("Source: "))
                })
        })
        .collect();
    let first = *starts.first().ok_or("the notices hold no section")?;
    let mut packages = Vec::new();
    let mut sources = String::new();
    for (index, &start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(lines.len());
        let text: String = lines[start..end].iter().map(|l| format!("{l}\n")).collect();
        if lines
            .get(start + 2)
            .is_some_and(|l| l.starts_with("Source: "))
        {
            sources.push_str(&text);
        } else {
            packages.push((lines[start + 1], text));
        }
    }
    let mut out = String::new();
    for (at, line) in lines[..first].iter().enumerate() {
        if at == 1 {
            out.push_str(&format!(
                "Locked dependencies checked {date}. Includes native and browser dependencies.\n"
            ));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    for package in locked {
        match packages.iter().find(|(heading, _)| heading == package) {
            Some((_, text)) => out.push_str(text),
            None => out.push_str(&new_section(package)?),
        }
    }
    out.push_str(&sources);
    Ok(out)
}

/// The folder Cargo unpacked `name version` into.
fn package_dir(registry: &Path, package: &str) -> Result<PathBuf, String> {
    let folder = package.replace(' ', "-");
    fs::read_dir(registry)
        .map_err(fail(registry))?
        .filter_map(|index| Some(index.ok()?.path().join(&folder)))
        .find(|dir| dir.is_dir())
        .ok_or_else(|| {
            format!(
                "{package} is not in {}; run cargo fetch --locked",
                registry.display()
            )
        })
}

/// A section for `package`: its `license` field and each file named `LICENSE*`, `COPYING*` or
/// `COPYRIGHT*` in any case, in name order.
fn section(dir: &Path, package: &str) -> Result<String, String> {
    let manifest = dir.join("Cargo.toml");
    let licence = fs::read_to_string(&manifest)
        .map_err(fail(&manifest))?
        .lines()
        .find_map(|line| {
            line.strip_prefix("license = \"")?
                .strip_suffix('"')
                .map(str::to_owned)
        })
        .ok_or_else(|| format!("{package} has no license field; write its section by hand"))?;
    let mut files: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .map_err(fail(dir))?
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let name = path.file_name()?.to_str()?.to_owned();
            let upper = name.to_ascii_uppercase();
            (path.is_file()
                && ["LICENSE", "COPYING", "COPYRIGHT"]
                    .iter()
                    .any(|p| upper.starts_with(p)))
            .then_some((name, path))
        })
        .collect();
    files.sort();
    let mut text = format!("{RULE}\n{package}\nLicence: {licence}\n\n");
    for (name, path) in files {
        let body = fs::read_to_string(&path)
            .map_err(fail(&path))?
            .replace("\r\n", "\n");
        text.push_str(&format!(
            "--- {name} ---\n{}\n\n",
            body.trim_end_matches('\n')
        ));
    }
    text.push('\n');
    Ok(text)
}

/// `days` after 1 January 1970 as '1 December 2026' (the civil-from-days algorithm).
fn date(days: u64) -> String {
    let days = days + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = era * 400 + year_of_era + u64::from(month <= 2);
    format!("{day} {} {year}", MONTHS[month as usize - 1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::TempDir;

    const NOTICES: &str = "Bundle\nLocked dependencies checked 1 May 2026. Includes native and browser dependencies.\n\nTop licence\n\n\
        ============================================================\nalpha 1.0.0\nLicence: MIT\n\n--- LICENSE ---\nkept as written\n\n\n\
        ============================================================\ngone 0.1.0\nLicence: MIT\n\n--- LICENSE ---\nstale\n\n\n\
        ============================================================\nFIGlet fonts\nSource: https://example.com\n\nheader\n";

    #[test]
    fn locked_packages_with_a_source_come_in_the_locks_order() {
        let lock = "[[package]]\nname = \"apollinaire\"\nversion = \"0.4.2\"\n\n\
            [[package]]\nname = \"zeta\"\nversion = \"2.0.0\"\nsource = \"registry+x\"\n\n\
            [[package]]\nname = \"alpha\"\nversion = \"1.0.0\"\nsource = \"registry+x\"\n";
        assert_eq!(locked(lock), ["zeta 2.0.0", "alpha 1.0.0"]);
    }

    #[test]
    fn a_refresh_keeps_known_sections_adds_new_ones_and_drops_stale_ones() {
        let mut asked = Vec::new();
        let locked = ["alpha 1.0.0".to_owned(), "beta 2.0.0".to_owned()];
        let out = rebuild(NOTICES, &locked, "30 November 2026", |package| {
            asked.push(package.to_owned());
            Ok(format!("{RULE}\n{package}\nLicence: new\n\n"))
        })
        .unwrap();
        assert_eq!(asked, ["beta 2.0.0"]);
        assert_eq!(
            out,
            "Bundle\nLocked dependencies checked 30 November 2026. Includes native and browser dependencies.\n\nTop licence\n\n\
            ============================================================\nalpha 1.0.0\nLicence: MIT\n\n--- LICENSE ---\nkept as written\n\n\n\
            ============================================================\nbeta 2.0.0\nLicence: new\n\n\
            ============================================================\nFIGlet fonts\nSource: https://example.com\n\nheader\n"
        );
        // A rule inside a licence's text starts no section; a duplicate section is dropped.
        let inner = NOTICES.replace("kept as written", &format!("{RULE}\nnot a heading"));
        let doubled = format!("{inner}{RULE}\nalpha 1.0.0\nLicence: MIT\n");
        let out = rebuild(&doubled, &locked[..1], "1 May 2026", |_| unreachable!()).unwrap();
        assert_eq!(out.matches("alpha 1.0.0").count(), 1, "{out}");
        assert!(out.contains(&format!("{RULE}\nnot a heading\n")), "{out}");
        assert!(rebuild("no sections", &locked, "", |_| unreachable!()).is_err());
    }

    /// The repository's bundle agrees with its lock (`tests/notices.rs`), so a refresh changes
    /// only the date.
    #[test]
    fn a_refresh_of_the_current_bundle_changes_only_its_date() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let read = |name: &str| {
            fs::read_to_string(root.join(name))
                .unwrap()
                .replace("\r\n", "\n")
        };
        let notices = read("web/THIRD_PARTY_NOTICES.txt");
        let lock = read("Cargo.lock");
        let dated = rebuild(
            &notices,
            &locked(&lock),
            "1 May 2026",
            |p| Err(p.to_owned()),
        )
        .unwrap();
        let (old, new) = (notices.lines(), dated.lines());
        let changed: Vec<_> = old
            .zip(new)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .collect();
        assert_eq!(changed.len(), 1, "{changed:?}");
        assert_eq!(changed[0].0, 1);
        assert_eq!(
            notices.len() - notices.lines().nth(1).unwrap().len(),
            dated.len() - dated.lines().nth(1).unwrap().len()
        );
    }

    #[test]
    fn a_new_section_holds_the_licence_field_and_files_in_name_order() {
        let registry = TempDir::new("xtask-notices").unwrap();
        let dir = registry.0.join("index.crates.io-1").join("beta-2.0.0");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"beta\"\nlicense = \"MIT OR Apache-2.0\"\n",
        )
        .unwrap();
        fs::write(dir.join("LICENSE-MIT"), "mit text\r\n\r\n").unwrap();
        fs::write(dir.join("license-apache"), "apache text\n").unwrap();
        fs::write(dir.join("COPYRIGHT"), "c\n").unwrap();
        fs::write(dir.join("README.md"), "skipped\n").unwrap();
        fs::create_dir(dir.join("LICENSES")).unwrap();
        let found = package_dir(&registry.0, "beta 2.0.0").unwrap();
        assert_eq!(
            section(&found, "beta 2.0.0").unwrap(),
            format!(
                "{RULE}\nbeta 2.0.0\nLicence: MIT OR Apache-2.0\n\n--- COPYRIGHT ---\nc\n\n\
                 --- LICENSE-MIT ---\nmit text\n\n--- license-apache ---\napache text\n\n\n"
            )
        );
        assert!(
            package_dir(&registry.0, "gamma 1.0.0")
                .unwrap_err()
                .contains("cargo fetch")
        );
        fs::write(dir.join("Cargo.toml"), "[package]\nlicense-file = \"L\"\n").unwrap();
        assert!(
            section(&found, "beta 2.0.0")
                .unwrap_err()
                .contains("by hand")
        );
    }

    #[test]
    fn dates_read_as_day_month_year() {
        assert_eq!(date(0), "1 January 1970");
        assert_eq!(date(20_788), "1 December 2026");
        assert_eq!(date(11_016), "29 February 2000");
    }
}
