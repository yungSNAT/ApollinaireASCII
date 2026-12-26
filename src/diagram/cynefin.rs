// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Cynefin framework diagrams (`cynefin-beta` / `cynefin`) drawn as a 5-domain ASCII
//! sense-making matrix; see [`cynefin`].

use super::{check_min_width, clean_quoted, graph::wrap_lines, push_wrapped};
use crate::{Frame, Result};

const MAX_ITEMS: usize = 64;
const MAX_TRANSITIONS: usize = 64;

/// Draw a Mermaid Cynefin framework diagram (`cynefin-beta` or `cynefin`) in printable ASCII.
///
/// Renders the 4 main quadrants (`COMPLEX` top-left, `COMPLICATED` top-right, `CHAOTIC`
/// bottom-left, `CLEAR` bottom-right), an optional central `CONFUSION` box and cross-domain
/// transitions (`from --> to : "label"`).
///
/// ```
/// use apollinaire_ascii::diagram::cynefin;
/// let chart = cynefin("cynefin-beta\n  complex\n  \"Probe\"\n  clear\n  \"Act\"")?;
/// assert!(chart.text().contains("COMPLEX"));
/// assert!(chart.text().contains("Probe"));
/// assert!(chart.text().contains("CLEAR"));
/// # Ok::<(), String>(())
/// ```
pub fn cynefin(source: &str) -> Result<Frame> {
    super::with_front_title(source, cynefin_fitted)
}

pub(super) fn cynefin_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut reader = Reader::default();
    super::parse_kind_lines(
        source,
        "cynefin diagram",
        &["cynefin-beta", "cynefin"],
        true,
        |number, _, trimmed| reader.statement(number, trimmed),
    )?;
    if !reader.has_domain && reader.transitions.is_empty() {
        return Err("A cynefin diagram needs at least one domain".into());
    }
    draw(&reader, max_width)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Domain {
    Complex,
    Complicated,
    Chaotic,
    Clear,
    Confusion,
}

impl Domain {
    fn parse(word: &str) -> Option<Self> {
        match word.to_ascii_lowercase().as_str() {
            "complex" => Some(Self::Complex),
            "complicated" => Some(Self::Complicated),
            "chaotic" => Some(Self::Chaotic),
            "clear" => Some(Self::Clear),
            "confusion" => Some(Self::Confusion),
            _ => None,
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Complex => 0,
            Self::Complicated => 1,
            Self::Chaotic => 2,
            Self::Clear => 3,
            Self::Confusion => 4,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Complex => "complex",
            Self::Complicated => "complicated",
            Self::Chaotic => "chaotic",
            Self::Clear => "clear",
            Self::Confusion => "confusion",
        }
    }
}

struct Transition {
    from: Domain,
    to: Domain,
    label: Option<String>,
}

#[derive(Default)]
struct Reader {
    title: Option<String>,
    has_domain: bool,
    current: Option<Domain>,
    items: [Vec<String>; 5],
    transitions: Vec<Transition>,
}

impl Reader {
    fn statement(&mut self, number: usize, stmt: &str) -> Result<()> {
        if let Some(rest) = stmt.strip_prefix("title ") {
            let text = clean_quoted(number, rest)?;
            if text.is_empty() {
                return Err(format!("Line {number}: empty cynefin title"));
            }
            self.title = Some(text);
            return Ok(());
        }
        if let Some(domain) = Domain::parse(stmt) {
            self.has_domain = true;
            self.current = Some(domain);
            return Ok(());
        }
        if !stmt.starts_with(['"', '\''])
            && let Some((lhs, rhs)) = stmt.split_once("-->")
        {
            return self.add_transition(number, lhs.trim(), rhs.trim());
        }
        let Some(domain) = self.current else {
            return Err(format!(
                "Line {number}: `{stmt}` appears before any cynefin domain"
            ));
        };
        let label = clean_quoted(number, stmt)?;
        if label.is_empty() {
            return Err(format!("Line {number}: empty cynefin item"));
        }
        let bucket = &mut self.items[domain.index()];
        if bucket.len() >= MAX_ITEMS {
            return Err(format!(
                "Line {number}: cynefin domain exceeds {MAX_ITEMS} items"
            ));
        }
        bucket.push(label);
        Ok(())
    }

    fn add_transition(&mut self, number: usize, lhs: &str, rhs: &str) -> Result<()> {
        let (target_raw, label_raw) = match rhs.split_once(':') {
            Some((t, l)) => (t.trim(), Some(l.trim())),
            None => (rhs, None),
        };
        let Some(from) = Domain::parse(lhs) else {
            return Err(format!("Line {number}: unknown cynefin domain `{lhs}`"));
        };
        let Some(to) = Domain::parse(target_raw) else {
            return Err(format!(
                "Line {number}: unknown cynefin domain `{target_raw}`"
            ));
        };
        // Mermaid silently drops self-loop transitions.
        if from == to {
            return Ok(());
        }
        if self.transitions.len() >= MAX_TRANSITIONS {
            return Err(format!(
                "Line {number}: cynefin diagram exceeds {MAX_TRANSITIONS} transitions"
            ));
        }
        let label = match label_raw {
            Some(raw) => {
                let text = clean_quoted(number, raw)?;
                if text.is_empty() { None } else { Some(text) }
            }
            None => None,
        };
        self.transitions.push(Transition { from, to, label });
        Ok(())
    }
}

fn push_wrapped_pair(lines: &mut Vec<String>, left: &str, right: &str, col_w: usize) {
    let l_parts = wrap_lines(left, col_w);
    let r_parts = wrap_lines(right, col_w);
    let rows = l_parts.len().max(r_parts.len());
    for i in 0..rows {
        let l = l_parts.get(i).map_or("", String::as_str);
        let r = r_parts.get(i).map_or("", String::as_str);
        lines.push(format!("| {l:<col_w$} | {r:<col_w$} |"));
    }
}

fn push_quadrant_pair(
    lines: &mut Vec<String>,
    left: (&str, &[String]),
    right: (&str, &[String]),
    col_w: usize,
) {
    push_wrapped_pair(lines, left.0, right.0, col_w);
    let rows = left.1.len().max(right.1.len());
    for i in 0..rows {
        let l = left.1.get(i).map(|s| format!("- {s}")).unwrap_or_default();
        let r = right.1.get(i).map(|s| format!("- {s}")).unwrap_or_default();
        push_wrapped_pair(lines, &l, &r, col_w);
    }
}

fn push_transitions(lines: &mut Vec<String>, transitions: &[Transition], cap: usize) {
    if transitions.is_empty() {
        return;
    }
    lines.push(String::new());
    push_wrapped(lines, "Transitions:", cap);
    for tr in transitions {
        let line = match &tr.label {
            Some(label) => format!("- {} --> {}: {label}", tr.from.name(), tr.to.name()),
            None => format!("- {} --> {}", tr.from.name(), tr.to.name()),
        };
        push_wrapped(lines, &line, cap);
    }
}

fn draw(r: &Reader, max_width: Option<usize>) -> Result<Frame> {
    let cap = check_min_width(max_width, 9, "cynefin diagram")?;
    let mut need = 11usize; // "COMPLICATED"
    for list in &r.items {
        for item in list {
            need = need.max(item.chars().count() + 2);
        }
    }
    let col_w = need.min((cap - 7) / 2);
    let bar = "-".repeat(col_w + 2);
    let rule = format!("+{bar}+{bar}+");

    let mut lines = Vec::new();
    if let Some(title) = &r.title {
        push_wrapped(&mut lines, title, cap);
        lines.push(String::new());
    }
    lines.push(rule.clone());
    push_quadrant_pair(
        &mut lines,
        ("COMPLEX", &r.items[Domain::Complex.index()]),
        ("COMPLICATED", &r.items[Domain::Complicated.index()]),
        col_w,
    );
    lines.push(rule.clone());
    let confusion = &r.items[Domain::Confusion.index()];
    if !confusion.is_empty() {
        let full_w = col_w * 2 + 3;
        for part in wrap_lines("CONFUSION", full_w) {
            lines.push(format!("| {part:<full_w$} |"));
        }
        for item in confusion {
            for part in wrap_lines(&format!("- {item}"), full_w) {
                lines.push(format!("| {part:<full_w$} |"));
            }
        }
        lines.push(rule.clone());
    }
    push_quadrant_pair(
        &mut lines,
        ("CHAOTIC", &r.items[Domain::Chaotic.index()]),
        ("CLEAR", &r.items[Domain::Clear.index()]),
        col_w,
    );
    lines.push(rule);
    push_transitions(&mut lines, &r.transitions, cap);
    super::lines_to_frame(lines, max_width, "cynefin diagram")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_all_five_domains_and_transitions() {
        let src = "\
cynefin-beta
  %% incident framework
  accTitle: Incident
  title Incident Response
  complex
    \"Investigate root cause\"
  complicated
    \"Expert analysis\"
  clear
    \"Restart service\"
  chaotic
    \"Page on-call\"
  confusion
    \"Unknown failure\"
  complex --> complicated : \"Pattern found\"
  clear --> chaotic
  chaotic --> confusion : \"\"
  confusion --> clear : \"Classified\"
  complex --> complex : \"Dropped self-loop\"
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(frame.width(), 55);
        assert!(lines[0].starts_with("Incident Response"));
        assert!(lines[2].starts_with("+--------------------------+--------------------------+"));
        assert!(lines[3].contains("| COMPLEX") && lines[3].contains("| COMPLICATED"));
        assert!(
            lines[4].contains("- Investigate root cause") && lines[4].contains("- Expert analysis")
        );
        assert!(lines[6].starts_with("| CONFUSION") && lines[6].ends_with('|'));
        assert!(lines[7].starts_with("| - Unknown failure") && lines[7].ends_with('|'));
        assert!(lines[9].contains("| CHAOTIC") && lines[9].contains("| CLEAR"));
        assert!(lines[10].contains("- Page on-call") && lines[10].contains("- Restart service"));
        assert!(text.contains("- complex --> complicated: Pattern found"));
        assert!(text.contains("- clear --> chaotic"));
        assert!(text.contains("- chaotic --> confusion"));
        assert!(!text.contains("- chaotic --> confusion:"));
        assert!(text.contains("- confusion --> clear: Classified"));
        assert!(!text.contains("Dropped self-loop"));
    }

    #[test]
    fn renders_empty_framework_quoted_arrow_and_respects_max_width() {
        let empty = cynefin("cynefin\n  complex\n  complicated\n  clear\n  chaotic").unwrap();
        let text = empty.text();
        assert_eq!(empty.width(), 29);
        assert!(text.contains("COMPLEX"));
        assert!(text.contains("CLEAR"));
        assert!(!text.contains("CONFUSION"));
        assert!(!text.contains("Transitions:"));

        let quoted_arrow =
            cynefin("cynefin-beta\n  COMPLEX\n  \"Probe --> Sense\"\n  'Act --> Learn'").unwrap();
        let qa = quoted_arrow.text();
        assert!(qa.contains("- Probe --> Sense"));
        assert!(qa.contains("- Act --> Learn"));
        assert!(!qa.contains("CONFUSION"));
        assert!(!qa.contains("Transitions:"));

        let tr_only = cynefin("cynefin-beta\n  complex --> clear").unwrap();
        assert!(tr_only.text().contains("- complex --> clear"));

        let fitted =
            mermaid_with_max_width("cynefin-beta\n  complex\n  \"Long item text\"", 24).unwrap();
        assert_eq!(fitted.width(), 23);
        let ft = fitted.text();
        let intact = ft.lines().all(|l| l.ends_with('+') || l.ends_with('|'));
        assert!(intact);
    }

    #[test]
    fn rejects_invalid_cynefin_statements_and_limits() {
        for bad in [
            "flowchart LR\n  A-->B",
            "cynefin-beta\n",
            "cynefin-beta\n  title \"\"",
            "cynefin-beta\n  \"Orphan\"",
            "cynefin-beta\n  complex\n  \"\"",
            "cynefin-beta\n  bogus --> clear",
            "cynefin-beta\n  complex --> bogus",
        ] {
            assert!(cynefin(bad).is_err(), "{bad:?}");
        }

        let mut exact_items = String::from("cynefin-beta\n  complex\n");
        for i in 0..MAX_ITEMS {
            exact_items.push_str(&format!("  \"I{i}\"\n"));
        }
        assert!(cynefin(&exact_items).is_ok());
        exact_items.push_str("  \"Extra\"\n");
        assert!(cynefin(&exact_items).is_err());

        let mut exact_tr = String::from("cynefin-beta\n  complex\n  clear\n");
        for _ in 0..MAX_TRANSITIONS {
            exact_tr.push_str("  complex --> clear\n");
        }
        assert!(cynefin(&exact_tr).is_ok());
        exact_tr.push_str("  complex --> clear\n");
        assert!(cynefin(&exact_tr).is_err());
    }
}
