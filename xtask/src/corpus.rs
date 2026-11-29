// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! `mermaid-corpus`: draw every diagram of a family apollinaire draws in a Mermaid checkout's
//! own examples with `apollinaire diagram -`, and report per source and family how many it drew,
//! refused with a reason, or got wrong (a panic or other crash, no result within the hang limit,
//! empty output or a refusal with no reason). The sources are the examples on Mermaid's syntax
//! pages (`packages/mermaid/src/docs/syntax`) and its rendering tests (the `.mmd` fixtures under
//! `e2e/diagrams` and the diagrams in the `e2e/rendering` specs). The checkout is read, not
//! copied: CI clones Mermaid (MIT) at a pinned release, and the report names its commit.
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// First words of the families apollinaire draws, with the family each names.
const FAMILIES: &[(&str, &str)] = &[
    ("flowchart", "flowchart"),
    ("graph", "flowchart"),
    ("sequenceDiagram", "sequence"),
    ("stateDiagram-v2", "state"),
    ("stateDiagram", "state"),
    ("classDiagram", "class"),
    ("erDiagram", "er"),
    ("gantt", "gantt"),
    ("pie", "pie"),
    ("gitGraph", "gitGraph"),
    ("timeline", "timeline"),
    ("journey", "journey"),
    ("mindmap", "mindmap"),
];

/// How long one diagram may take before it counts as a hang.
const HANG: Duration = Duration::from_secs(10);

/// One diagram from the corpus: where it is and its text.
#[derive(Debug, PartialEq)]
pub struct Diagram {
    pub place: String,
    pub family: &'static str,
    pub text: String,
}

/// What apollinaire did with one diagram.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Drawn,
    Refused,
    Wrong,
}

/// The family a diagram's first statement names, after front matter, blank lines and `%%`
/// comments and directives, or `None` for one apollinaire does not draw.
pub fn family(text: &str) -> Option<&'static str> {
    let mut in_front_matter = false;
    for (index, line) in text.lines().map(str::trim).enumerate() {
        if index == 0 && line == "---" {
            in_front_matter = true;
            continue;
        }
        if in_front_matter {
            in_front_matter = line != "---";
            continue;
        }
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        let word = line
            .split(|c: char| c.is_whitespace() || c == ':' || c == ';')
            .next()
            .unwrap_or_default();
        return FAMILIES
            .iter()
            .find(|(first, _)| *first == word)
            .map(|&(_, family)| family);
    }
    None
}

/// Each JavaScript template literal in `source` with no `${...}` substitution, outside comments,
/// with the line it starts on. Escapes are read as JavaScript reads them: `\n`, `\t` and `\r` as
/// those characters, a backslash before a line end as nothing, and any other escaped character
/// as itself (so `\${` is text, not a substitution).
pub fn template_literals(source: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut chars = source.chars().peekable();
    let (mut line, mut quote) = (1, None::<char>);
    while let Some(c) = chars.next() {
        if c == '\n' {
            line += 1;
        }
        match (quote, c) {
            (None, '/') if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        line += 1;
                        break;
                    }
                }
            }
            (None, '/') if chars.peek() == Some(&'*') => {
                let mut last = ' ';
                for c in chars.by_ref() {
                    line += usize::from(c == '\n');
                    if (last, c) == ('*', '/') {
                        break;
                    }
                    last = c;
                }
            }
            (None, '\'' | '"') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (Some(_), '\\') => {
                chars.next();
            }
            (None, '`') => {
                let (start, mut text, mut substituted) = (line, String::new(), false);
                while let Some(c) = chars.next() {
                    match c {
                        '`' => break,
                        '\\' => match chars.next() {
                            Some('n') => text.push('\n'),
                            Some('t') => text.push('\t'),
                            Some('r') => text.push('\r'),
                            Some('\n') => line += 1,
                            escaped => text.extend(escaped),
                        },
                        '$' if chars.peek() == Some(&'{') => {
                            substituted = true;
                            text.push(c);
                        }
                        _ => {
                            if c == '\n' {
                                line += 1;
                            }
                            text.push(c);
                        }
                    }
                }
                if !substituted {
                    found.push((start, text));
                }
            }
            _ => {}
        }
    }
    found
}

/// Each fenced `mermaid` or `mermaid-example` block in a Markdown page, with its first line.
pub fn markdown_blocks(page: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut open: Option<(usize, String)> = None;
    for (index, line) in page.lines().enumerate() {
        let trimmed = line.trim();
        match open.as_mut() {
            Some(_) if trimmed == "```" => found.extend(open.take()),
            Some((_, text)) => {
                text.push_str(line);
                text.push('\n');
            }
            None if trimmed == "```mermaid" || trimmed == "```mermaid-example" => {
                open = Some((index + 2, String::new()));
            }
            None => {}
        }
    }
    found
}

fn files(dir: &Path, keep: &dyn Fn(&str) -> bool, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.is_dir() {
            files(&path, keep, out)?;
        } else if keep(&path.to_string_lossy()) {
            out.push(path);
        }
    }
    Ok(())
}

/// The corpus in a Mermaid checkout, in path order: diagrams of the families apollinaire draws,
/// and the count of diagrams of other kinds.
pub fn corpus(mermaid: &Path) -> Result<(Vec<Diagram>, usize), String> {
    let sources: [(&str, &[&str]); 3] = [
        ("e2e/diagrams", &[".mmd"]),
        ("e2e/rendering", &[".spec.js", ".spec.ts"]),
        ("packages/mermaid/src/docs/syntax", &[".md"]),
    ];
    let (mut diagrams, mut other) = (Vec::new(), 0);
    for (kind, (dir, endings)) in sources.into_iter().enumerate() {
        let mut paths = Vec::new();
        let keep = |path: &str| endings.iter().any(|ending| path.ends_with(ending));
        files(&mermaid.join(dir), &keep, &mut paths)?;
        paths.sort();
        for path in &paths {
            let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let blocks = match kind {
                0 => vec![(1, text)],
                // A template of one statement is a piece of a diagram the spec builds.
                1 => template_literals(&text)
                    .into_iter()
                    .filter(|(_, text)| {
                        text.lines()
                            .filter(|l| !l.trim().is_empty())
                            .nth(1)
                            .is_some()
                    })
                    .collect(),
                _ => markdown_blocks(&text),
            };
            let name = path.strip_prefix(mermaid).unwrap_or(path).to_string_lossy();
            for (line, text) in blocks {
                match family(&text) {
                    Some(family) => diagrams.push(Diagram {
                        place: format!("{}:{line}", name.replace('\\', "/")),
                        family,
                        text,
                    }),
                    None if text.contains('\n') => other += 1,
                    None => {}
                }
            }
        }
    }
    Ok((diagrams, other))
}

/// Sort one run of `apollinaire diagram -` by its exit code (`None` for a signal), whether it
/// ran past the hang limit, whether it took all its input, and what it wrote. A refusal is exit 1
/// with `apollinaire: <reason>` as stderr's first line; a crash keeps 2 lines, which for a panic
/// are the place and the message.
pub fn classify(
    code: Option<i32>,
    hung: bool,
    written: bool,
    stdout: &[u8],
    stderr: &str,
) -> (Outcome, String) {
    let mut lines = stderr.lines().map(|line| line.replace('\t', " "));
    let first = lines.next().unwrap_or_default();
    let reason = first.strip_prefix("apollinaire: ").map_or("", str::trim);
    match code {
        _ if hung => (Outcome::Wrong, format!("hang: no result in {HANG:?}")),
        _ if !written => (Outcome::Wrong, "stopped reading its input".into()),
        Some(0) if stdout.iter().any(|b| !b.is_ascii_whitespace()) => {
            (Outcome::Drawn, String::new())
        }
        Some(0) => (Outcome::Wrong, "empty output".into()),
        Some(1) if !reason.is_empty() => (Outcome::Refused, reason.to_owned()),
        _ => {
            let exit = code.map_or("a signal".into(), |code| format!("exit {code}"));
            let second = lines.next().unwrap_or_default();
            let message = format!("{exit}: {first} {second}");
            (Outcome::Wrong, message.trim_end().to_owned())
        }
    }
}

fn read_all(pipe: Option<impl Read + Send + 'static>) -> JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    })
}

/// What `apollinaire diagram -` did with one diagram, stopping it at the hang limit.
fn draw(apollinaire: &str, text: &str) -> Result<(Outcome, String), String> {
    let mut child = Command::new(apollinaire)
        .args(["diagram", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Cannot run {apollinaire}: {error}"))?;
    let (mut stdin, input) = (child.stdin.take(), text.to_owned());
    let writer = thread::spawn(move || {
        stdin
            .as_mut()
            .is_some_and(|stdin| stdin.write_all(input.as_bytes()).is_ok())
    });
    let (stdout, stderr) = (read_all(child.stdout.take()), read_all(child.stderr.take()));
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            // One that finished between the last poll and now, past the limit, still hung.
            break (start.elapsed() <= HANG).then_some(status);
        }
        if start.elapsed() > HANG {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        thread::sleep(Duration::from_millis(5));
    };
    let written = writer.join().unwrap_or(false);
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    Ok(classify(
        status.and_then(|status| status.code()),
        status.is_none(),
        written,
        &stdout,
        &String::from_utf8_lossy(&stderr),
    ))
}

fn commit(mermaid: &Path) -> String {
    Command::new("git")
        .arg("-C")
        .arg(mermaid)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_else(|| "unknown".into())
}

/// `docs` for an example on a syntax page, `tests` for a rendering test's diagram.
fn source(place: &str) -> &'static str {
    if place.starts_with("packages/") {
        "docs"
    } else {
        "tests"
    }
}

/// The Markdown summary: one row per source and family with a total row, then each diagram
/// apollinaire got wrong.
pub fn summary(head: &str, rows: &[(&Diagram, Outcome, String)]) -> String {
    let mut totals: BTreeMap<(&str, &str), [usize; 3]> = BTreeMap::new();
    for (diagram, outcome, _) in rows {
        let slot = *outcome as usize;
        totals
            .entry((source(&diagram.place), diagram.family))
            .or_default()[slot] += 1;
        totals.entry(("all", "all")).or_default()[slot] += 1;
    }
    let mut out = format!(
        "{head}\n\n| Source | Family | Diagrams | Drawn | Refused | Wrong |\n\
         | --- | --- | ---: | ---: | ---: | ---: |\n"
    );
    let all = totals.remove(&("all", "all")).unwrap_or_default();
    for ((source, family), [drawn, refused, wrong]) in
        totals.into_iter().chain([(("all", "all"), all)])
    {
        let total = drawn + refused + wrong;
        out.push_str(&format!(
            "| {source} | {family} | {total} | {drawn} | {refused} | {wrong} |\n"
        ));
    }
    for (diagram, _, message) in rows
        .iter()
        .filter(|(_, outcome, _)| *outcome == Outcome::Wrong)
    {
        out.push_str(&format!("\nWrong: `{}`: {message}\n", diagram.place));
    }
    out
}

/// Draw the corpus, write the per-diagram report and print the summary; fails if apollinaire
/// got any diagram wrong.
pub fn run(apollinaire: &str, mermaid: &Path, report: &Path) -> Result<(), String> {
    let (diagrams, other) = corpus(mermaid)?;
    let head = format!(
        "Mermaid corpus at {}: {} diagrams of drawn families, {other} of other kinds skipped.",
        commit(mermaid),
        diagrams.len()
    );
    let mut rows = Vec::new();
    for diagram in &diagrams {
        let (outcome, message) = draw(apollinaire, &diagram.text)?;
        rows.push((diagram, outcome, message));
    }
    let mut tsv = format!("# {head}\nplace\tfamily\toutcome\tmessage\n");
    for (diagram, outcome, message) in &rows {
        let outcome = format!("{outcome:?}").to_lowercase();
        tsv.push_str(&format!(
            "{}\t{}\t{outcome}\t{message}\n",
            diagram.place, diagram.family
        ));
    }
    fs::write(report, tsv).map_err(|error| format!("{}: {error}", report.display()))?;
    print!("{}", summary(&head, &rows));
    match rows
        .iter()
        .filter(|(_, outcome, _)| *outcome == Outcome::Wrong)
        .count()
    {
        0 => Ok(()),
        wrong => Err(format!(
            "apollinaire got {wrong} diagrams wrong; see {}",
            report.display()
        )),
    }
}

#[cfg(test)]
mod tests {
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
        let page = "# T\n```mermaid-example\npie\n  \"a\" : 1\n```\n```js\nx\n```\n```mermaid\ngantt\n```\n";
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
}
