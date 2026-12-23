// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! `mermaid-corpus`: run `apollinaire diagram -` on every diagram of a family apollinaire draws
//! in a Mermaid checkout's own examples, and fail if any run fails: a panic or other crash, no
//! result within the hang limit, empty output, a refusal with no reason or input left unread.
//! Each failure is printed as it is found; nothing else is counted or printed. The sources are
//! the examples on Mermaid's syntax pages (`packages/mermaid/src/docs/syntax`) and its rendering
//! tests (the `.mmd` fixtures under `e2e/diagrams` and the diagrams in the `e2e/rendering`
//! specs). The checkout is read, not copied: CI clones Mermaid (MIT) at a pinned release.
use std::{
    fs,
    io::{self, Read, Write},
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
    ("block-beta", "block"),
    ("block", "block"),
    ("architecture-beta", "architecture"),
    ("quadrantChart", "quadrant"),
    ("xychart-beta", "xychart"),
    ("xychart", "xychart"),
    ("kanban", "kanban"),
    ("treemap-beta", "treemap"),
    ("treemap", "treemap"),
    ("packet-beta", "packet"),
    ("packet", "packet"),
    ("treeView-beta", "treeView"),
    ("sankey-beta", "sankey"),
    ("info", "info"),
    ("radar-beta", "radar"),
    ("requirementDiagram", "requirement"),
    ("ishikawa-beta", "ishikawa"),
    ("venn-beta", "venn"),
    ("cynefin-beta", "cynefin"),
    ("wardley-beta", "wardley"),
    ("C4Context", "c4"),
    ("C4Container", "c4"),
    ("C4Component", "c4"),
    ("C4Dynamic", "c4"),
    ("C4Deployment", "c4"),
    ("usecase-beta", "usecase"),
    ("eventmodeling", "eventmodeling"),
    ("swimlane-beta", "swimlane"),
    ("agentflow", "agentflow"),
    ("agentflow-beta", "agentflow"),
    ("railroad-beta", "railroad"),
    ("railroad-ebnf-beta", "railroad"),
    ("railroad-abnf-beta", "railroad"),
    ("railroad-peg-beta", "railroad"),
    ("zenuml", "zenuml"),
];

/// How long one diagram may take before it counts as a hang.
const HANG: Duration = Duration::from_secs(10);

/// Hangs that end the run early, so a regression that hangs many diagrams fails in under a
/// minute instead of running to the job's time limit.
const MAX_HANGS: usize = 3;

/// Failures of any kind that end the run early, so a regression that fails every diagram does
/// not list the whole corpus.
const MAX_FAILURES: usize = 10;

/// One diagram from the corpus: where it is and its text.
#[derive(Debug, PartialEq)]
pub struct Diagram {
    pub place: String,
    pub family: &'static str,
    pub text: String,
}

/// What one run of apollinaire did with one diagram.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Ran,
    Refused,
    Failed,
    Hung,
}

/// The family a diagram's first statement names, after front matter, blank lines and `%%`
/// comments and directives, or `None` for one apollinaire does not draw.
pub fn family(text: &str) -> Option<&'static str> {
    // Local aliases count when present. Only require headers used in the pinned corpus.
    let word = match first_word(text)? {
        "treeView" => "treeView-beta",
        "sankey" => "sankey-beta",
        "radar" => "radar-beta",
        "ishikawa" => "ishikawa-beta",
        "venn" => "venn-beta",
        "cynefin" => "cynefin-beta",
        "wardley" => "wardley-beta",
        "usecase" => "usecase-beta",
        "railroad" => "railroad-beta",
        "swimlane" => "swimlane-beta",
        word => word,
    };
    FAMILIES
        .iter()
        .find(|(first, _)| *first == word)
        .map(|&(_, family)| family)
}

/// The first word of a diagram's first statement, after front matter, blank lines and `%%`
/// comments and directives. Leading blank lines go first, as Mermaid trims the text before it
/// looks for front matter.
fn first_word(text: &str) -> Option<&str> {
    let mut lines = text
        .lines()
        .map(str::trim)
        .skip_while(|line| line.is_empty())
        .peekable();
    if lines.next_if_eq(&"---").is_some() {
        lines.by_ref().find(|&line| line == "---");
    }
    for line in lines {
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        return line
            .split(|c: char| c.is_whitespace() || c == ':' || c == ';')
            .next();
    }
    None
}

/// Each JavaScript template literal in `source` with no `${...}` substitution, outside comments,
/// with the line it starts on. `\n`, `\t` and `\r` become those characters, a backslash before
/// a line end is dropped, and other escapes lose their backslash (so `\${` is text, not a
/// substitution).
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
                line += usize::from(chars.next() == Some('\n'));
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
                            Some('\r') if chars.next_if_eq(&'\n').is_some() => line += 1,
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

/// The diagrams of the families apollinaire draws in a Mermaid checkout, in path order. Fails,
/// naming it, on a source or family with no diagram, so a check that tests nothing cannot pass.
pub fn corpus(mermaid: &Path) -> Result<Vec<Diagram>, String> {
    let sources: [(&str, &[&str]); 3] = [
        ("e2e/diagrams", &[".mmd"]),
        ("e2e/rendering", &[".spec.js", ".spec.ts"]),
        ("packages/mermaid/src/docs/syntax", &[".md"]),
    ];
    let mut diagrams = Vec::new();
    for (kind, (dir, endings)) in sources.into_iter().enumerate() {
        let before = diagrams.len();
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
                if let Some(family) = family(&text) {
                    diagrams.push(Diagram {
                        place: format!("{}:{line}", name.replace('\\', "/")),
                        family,
                        text,
                    });
                }
            }
        }
        if diagrams.len() == before {
            return Err(format!("{dir}: no diagrams found"));
        }
    }
    let missing = FAMILIES
        .iter()
        .map(|&(_, family)| family)
        .find(|&family| !diagrams.iter().any(|d| d.family == family));
    if let Some(family) = missing {
        return Err(format!("no {family} diagrams found"));
    }
    // A family with 2 first words survives a typo in one of them, so each is checked.
    let unseen = FAMILIES
        .iter()
        .map(|&(first, _)| first)
        .find(|&first| !diagrams.iter().any(|d| first_word(&d.text) == Some(first)));
    match unseen {
        Some(first) => Err(format!("no {first} diagrams found")),
        None => Ok(diagrams),
    }
}

/// Sort one run of `apollinaire diagram -` by its exit code (`None` for a signal), whether it
/// ran past the hang limit, whether it took all its input, and what it wrote. A refusal is exit 1
/// with `apollinaire: <reason>` as stderr's first line, read or not (an input over the size
/// limit is refused unread); a crash keeps 2 lines, which for a panic are the place and the
/// message.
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
        _ if hung => (Outcome::Hung, format!("hang: no result in {HANG:?}")),
        Some(1) if !reason.is_empty() => (Outcome::Refused, String::new()),
        Some(0) if !written => (Outcome::Failed, "stopped reading its input".into()),
        Some(0) if stdout.iter().any(|b| !b.is_ascii_whitespace()) => (Outcome::Ran, String::new()),
        Some(0) => (Outcome::Failed, "empty output".into()),
        _ => {
            let exit = code.map_or("a signal".into(), |code| format!("exit {code}"));
            let second = lines.next().unwrap_or_default();
            let message = format!("{exit}: {first} {second}");
            (Outcome::Failed, message.trim_end().to_owned())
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

/// What `apollinaire diagram -` did with one diagram, stopping it after `limit`.
fn draw(apollinaire: &str, text: &str, limit: Duration) -> Result<(Outcome, String), String> {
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
            break (start.elapsed() <= limit).then_some(status);
        }
        if start.elapsed() > limit {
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

/// Run `draw` on each diagram, writing each failure to `out` as it is found, and stop after
/// `MAX_HANGS` hangs or `MAX_FAILURES` failures; fails if any run failed or hung.
pub fn check(
    diagrams: &[Diagram],
    mut draw: impl FnMut(&str) -> Result<(Outcome, String), String>,
    out: &mut impl Write,
) -> Result<(), String> {
    let (mut failed, mut hangs) = (0, 0);
    for diagram in diagrams {
        let (outcome, message) = draw(&diagram.text)?;
        if matches!(outcome, Outcome::Ran | Outcome::Refused) {
            continue;
        }
        failed += 1;
        hangs += usize::from(outcome == Outcome::Hung);
        writeln!(
            out,
            "Failed: {} ({}): {message}",
            diagram.place, diagram.family
        )
        .and_then(|()| out.flush())
        .map_err(|error| error.to_string())?;
        if hangs == MAX_HANGS {
            return Err(format!("stopped after {MAX_HANGS} hangs"));
        }
        if failed == MAX_FAILURES {
            return Err(format!("stopped early after {MAX_FAILURES} failures"));
        }
    }
    match failed {
        0 => Ok(()),
        _ => Err("apollinaire failed on the diagrams above".into()),
    }
}

/// Run apollinaire on the corpus and print only whether it passed and each diagram it failed on.
pub fn run(apollinaire: &str, mermaid: &Path) -> Result<(), String> {
    let diagrams = corpus(mermaid)?;
    let head = format!("Mermaid corpus at {}", commit(mermaid));
    let draw = |text: &str| draw(apollinaire, text, HANG);
    check(&diagrams, draw, &mut io::stdout()).map_err(|error| format!("{head}: {error}"))?;
    println!("{head}: passed");
    Ok(())
}

#[cfg(test)]
#[path = "corpus_tests.rs"]
mod tests;
