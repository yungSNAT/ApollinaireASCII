// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Ishikawa (fishbone) diagrams (`ishikawa-beta` / `ishikawa`) drawn in printable ASCII;
//! see [`ishikawa`].

use super::decode;
use crate::{Frame, Result};

const MAX_NESTING: usize = 64;
const SPINE_WIDTH: usize = 12;

/// Draw a Mermaid Ishikawa fishbone diagram (`ishikawa-beta` or `ishikawa`) in printable ASCII.
///
/// The first body line names the effect at the head of the spine; subsequent indented lines form
/// cause categories and nested sub-causes alternating above and below the spine.
///
/// ```
/// use apollinaire_ascii::diagram::ishikawa;
/// let chart = ishikawa("ishikawa-beta\n  Blurry Photo\n  Process\n    Out of focus\n  User\n    Shaky hands")?;
/// assert!(chart.text().contains("[ Blurry Photo ]"));
/// assert!(chart.text().contains("[ Process ]"));
/// assert!(chart.text().contains("[ User ]"));
/// # Ok::<(), String>(())
/// ```
pub fn ishikawa(source: &str) -> Result<Frame> {
    super::with_front_title(source, ishikawa_fitted)
}

pub(super) fn ishikawa_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut effect: Option<String> = None;
    let mut tree = super::IndentTree::<CauseNode>::default();
    super::parse_kind_lines(
        source,
        "ishikawa diagram",
        &["ishikawa-beta", "ishikawa"],
        true,
        |number, indent, trimmed| {
            let label = decode(number, trimmed)?;
            if effect.is_none() {
                effect = Some(label);
                return Ok(());
            }
            tree.push(
                indent,
                CauseNode {
                    label,
                    children: Vec::new(),
                },
                number,
                "ishikawa",
                MAX_NESTING,
                |p, c| p.children.push(c),
            )
        },
    )?;
    tree.finish_above(0, |p, c| p.children.push(c));
    let Some(effect_label) = effect else {
        return Err("An ishikawa diagram needs an effect".into());
    };
    draw(&effect_label, &tree.roots, max_width)
}

struct CauseNode {
    label: String,
    children: Vec<CauseNode>,
}

fn push_subcauses(
    children: &[CauseNode],
    prefix: &str,
    slash: char,
    cap: usize,
    out: &mut Vec<String>,
) {
    let last_idx = children.len().saturating_sub(1);
    for (idx, child) in children.iter().enumerate() {
        let lead = format!("{prefix}{slash}-- ");
        let step = if idx == last_idx { "    " } else { "|   " };
        let next = format!("{prefix}{step}");
        if let Some(room) = cap
            .checked_sub(lead.len())
            .and_then(std::num::NonZeroUsize::new)
        {
            for (i, part) in super::graph::wrap_lines(&child.label, room.get())
                .into_iter()
                .enumerate()
            {
                let p = if i == 0 { &lead } else { &next };
                out.push(format!("{p}{part}"));
            }
        } else {
            super::push_wrapped(out, &format!("{lead}{}", child.label), cap);
        }
        push_subcauses(&child.children, &next, slash, cap, out);
    }
}

fn draw(effect: &str, causes: &[CauseNode], max_width: Option<usize>) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 5, "ishikawa diagram")?;
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    for (idx, cause) in causes.iter().enumerate() {
        if idx % 2 == 0 {
            upper.push(cause);
        } else {
            lower.push(cause);
        }
    }
    let mut lines = Vec::new();
    for cause in &upper {
        super::push_wrapped(&mut lines, &format!("[ {} ]", cause.label), cap);
        push_subcauses(&cause.children, "  ", '\\', cap, &mut lines);
    }
    if !upper.is_empty() {
        lines.push("\\".into());
    }
    let spine_w = SPINE_WIDTH
        .min(cap.saturating_sub(effect.chars().count() + 6))
        .max(1);
    super::push_wrapped(
        &mut lines,
        &format!("{}> [ {effect} ]", "=".repeat(spine_w)),
        cap,
    );
    if !lower.is_empty() {
        lines.push("/".into());
    }
    for cause in &lower {
        super::push_wrapped(&mut lines, &format!("[ {} ]", cause.label), cap);
        push_subcauses(&cause.children, "  ", '/', cap, &mut lines);
    }
    super::lines_to_frame(lines, max_width, "ishikawa diagram")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_fishbone_with_upper_lower_and_nested_causes() {
        let src = "\
ishikawa-beta
  %% photo defect analysis
  accTitle: Defect
  accDescr {
    Fishbone causes
  }
  Blurry Photo
  Process
    Out of focus
    Shutter slow
  User
    Shaky hands
  Equipment
    Lens
      Dirty lens
      Damaged lens
    Sensor
      Dead pixel
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        assert!(text.contains("[ Process ]"));
        assert!(text.contains("  \\-- Out of focus"));
        assert!(text.contains("  \\-- Shutter slow"));
        assert!(text.contains("  |   \\-- Dirty lens"));
        assert!(text.contains("  |   \\-- Damaged lens"));
        assert!(text.contains("      \\-- Dead pixel"));
        assert!(text.contains("============> [ Blurry Photo ]"));
        assert!(text.lines().any(|l| l.trim() == "\\"));
        assert!(text.lines().any(|l| l.trim() == "/"));
        assert!(text.contains("[ User ]"));
        assert!(text.contains("  /-- Shaky hands"));
        let process_pos = text.find("[ Process ]").unwrap();
        let spine_pos = text.find("============>").unwrap();
        let user_pos = text.find("[ User ]").unwrap();
        assert!(process_pos < spine_pos && spine_pos < user_pos);
    }

    #[test]
    fn renders_root_only_single_cause_and_max_width() {
        let root_only = ishikawa("ishikawa\n  Problem").unwrap();
        assert_eq!(root_only.text(), "============> [ Problem ]");

        let single = ishikawa("ishikawa-beta\n  Problem\n  Cause A").unwrap();
        let single_text = single.text();
        assert!(single_text.contains("[ Cause A ]"));
        assert!(single_text.lines().any(|l| l.trim() == "\\"));
        assert!(!single_text.lines().any(|l| l.trim() == "/"));

        let fitted = mermaid_with_max_width("ishikawa-beta\n  VeryLongEffectName", 16).unwrap();
        assert!(fitted.width() <= 16);
    }

    #[test]
    fn rejects_invalid_empty_deep_and_oversized_inputs() {
        assert!(ishikawa("flowchart LR\n  A-->B").is_err());
        assert!(ishikawa("ishikawa-beta\n").is_err());
        assert!(ishikawa("ishikawa-beta\n  accDescr {\n  Problem").is_err());

        let mut deep = String::from("ishikawa-beta\n  Root\n");
        for i in 0..70 {
            deep.push_str(&format!("{}L{i}\n", "  ".repeat(i)));
        }
        assert!(ishikawa(&deep).is_err());

        let mut tall = String::from("ishikawa-beta\n  Root\n");
        for i in 0..=crate::MAX_HEIGHT {
            tall.push_str(&format!("  C{i}\n"));
        }
        assert!(ishikawa(&tall).is_err());
    }
}
