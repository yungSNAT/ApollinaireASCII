// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid tree view diagrams (`treeView-beta` / `treeView`) drawn with ASCII branch connectors;
//! see [`tree_view`].

use std::borrow::Cow;

use super::{decode, decode_name};
use crate::{Frame, Result};

const MAX_NESTING: usize = 64;

/// Draw a Mermaid tree view (`treeView-beta` or `treeView`) in printable ASCII.
///
/// Indented lines form a hierarchy rendered with `|-- `, `` `-- ``, and `|   ` connectors.
///
/// ```
/// use apollinaire_ascii::diagram::tree_view;
/// let tv = tree_view("treeView-beta\n  \"src\"\n    \"lib.rs\"\n    \"main.rs\"")?;
/// assert!(tv.text().contains("src"));
/// assert!(tv.text().contains("|-- lib.rs"));
/// assert!(tv.text().contains("`-- main.rs"));
/// # Ok::<(), String>(())
/// ```
pub fn tree_view(source: &str) -> Result<Frame> {
    super::with_front_title(source, tree_view_fitted)
}

/// `source` with the lines of a tree view that are drawn with box characters, as `tree` prints
/// them, indented instead. As in Mermaid, the column of a branch gives its depth.
pub(super) fn unboxed(source: &str) -> Cow<'_, str> {
    const DASHES: [char; 2] = ['\u{2500}', '\u{2501}'];
    const UPRIGHTS: [char; 2] = ['\u{2502}', '\u{2503}'];
    const BRANCHES: [char; 4] = ['\u{251c}', '\u{2514}', '\u{2523}', '\u{2517}'];
    if !source.contains(BRANCHES) {
        return Cow::Borrowed(source);
    }
    // The header is the first line after any front matter, code fence and comments.
    let mut front = false;
    let header = source.split_inclusive('\n').position(|line| {
        let line = line.trim();
        front ^= line == "---";
        !(front
            || line.is_empty()
            || ["---", "%%", "```"]
                .iter()
                .any(|mark| line.starts_with(mark)))
    });
    let mut lines = source.split_inclusive('\n');
    let heading: String = lines.by_ref().take(header.unwrap_or(0) + 1).collect();
    let last = heading.lines().last().unwrap_or_default().trim();
    if !matches!(last, "treeView" | "treeView-beta") {
        return Cow::Borrowed(source);
    }
    // Only blanks and uprights stand before a branch; anywhere else it is part of a name.
    let branch = |line: &str| {
        let at = line.find(BRANCHES)?;
        let before = |c: char| c.is_whitespace() || UPRIGHTS.contains(&c);
        line[..at].chars().all(before).then_some(at)
    };
    let column = |line: &str| {
        Some(
            line[..branch(line)?]
                .chars()
                .map(|c| if c == '\t' { 4 } else { 1 })
                .sum::<usize>(),
        )
    };
    let body: Vec<&str> = lines.collect();
    let width = body
        .iter()
        .filter_map(|line| column(line))
        .find(|&at| at > 0);
    let width = width.unwrap_or(4);
    let mut out = heading;
    for line in body {
        let name = branch(line).map(|at| {
            line[at..]
                .trim_start_matches(BRANCHES)
                .trim_start_matches(DASHES)
        });
        match (column(line), name) {
            (Some(at), Some(name)) if !name.trim().is_empty() => {
                out.push_str(&"    ".repeat((at + width / 2) / width + 1));
                out.push_str(name.trim_start_matches([' ', '\t', '\u{a0}']));
            }
            // A line of uprights alone spaces the tree out.
            (None, _)
                if line.contains(UPRIGHTS) && line.replace(UPRIGHTS, "").trim().is_empty() =>
            {
                out.push('\n');
            }
            _ => out.push_str(line),
        }
    }
    Cow::Owned(out)
}

pub(super) fn tree_view_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut tree = super::IndentTree::<TreeNode>::default();
    let (mut title, mut started) = (None, false);
    super::parse_kind_lines(
        source,
        "treeView diagram",
        &["treeView-beta", "treeView"],
        true,
        |number, indent, trimmed| {
            if let (false, Some(text)) = (started, trimmed.strip_prefix("title ")) {
                title = Some(decode(number, text.trim())?);
                return Ok(());
            }
            started = true;
            let (name, description) = annotated(number, trimmed)?;
            // Mermaid draws tags as text here.
            let mut label = decode_name(number, name.trim())?;
            if label.is_empty() {
                return Err(format!("Line {number}: empty treeView label"));
            }
            if !description.is_empty() {
                label.push_str("  ");
                label.push_str(&decode_name(number, description)?);
            }
            tree.push(
                indent,
                TreeNode {
                    label,
                    children: Vec::new(),
                },
                number,
                "treeView",
                MAX_NESTING,
                |p, c| p.children.push(c),
            )
        },
    )?;
    tree.finish_above(0, |p, c| p.children.push(c));
    if tree.roots.is_empty() {
        return Err("A treeView diagram needs at least one item".into());
    }
    super::prepend_title(
        draw(&tree.roots, max_width)?,
        title.as_deref(),
        max_width,
        "treeView",
    )
}

/// A node's name and the description after its `##`. A `:::class` and an `icon()` set only how it
/// looks.
fn annotated(number: usize, text: &str) -> Result<(&str, &str)> {
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''));
    let quoted = quote.and_then(|quote| text[1..].split_once(quote));
    let (name, mut rest) = quoted.unwrap_or_else(|| {
        let marked = |&(at, _): &(usize, char)| {
            let after = text[at..].trim_start();
            [":::", "icon(", "##"]
                .iter()
                .any(|mark| after.starts_with(mark))
        };
        // The first of each run of blanks, so that a long run is read once.
        let mut blank = false;
        let mut blanks = text.char_indices().filter(|(_, c)| {
            let first = !blank && c.is_whitespace();
            blank = c.is_whitespace();
            first
        });
        text.split_at(blanks.find(marked).map_or(text.len(), |(at, _)| at))
    });
    loop {
        rest = rest.trim_start();
        if let Some(description) = rest.strip_prefix("##") {
            return Ok((name, description.trim()));
        }
        if rest.is_empty() || rest.starts_with("%%") {
            return Ok((name, ""));
        }
        let after = if let Some(class) = rest.strip_prefix(":::") {
            let class = class.trim_start();
            let word = |c: char| c.is_ascii_alphanumeric() || "_-".contains(c);
            Some(class.trim_start_matches(word)).filter(|after| after.len() < class.len())
        } else {
            let icon = rest
                .strip_prefix("icon(")
                .and_then(|icon| icon.split_once(')'));
            icon.map(|(_, after)| after)
        };
        rest = after.ok_or_else(|| format!("Line {number}: '{rest}' follows the node's name"))?;
    }
}

struct TreeNode {
    label: String,
    children: Vec<TreeNode>,
}

fn render_children(children: &[TreeNode], prefix: &str, cap: usize, out: &mut Vec<String>) {
    let last_idx = children.len().saturating_sub(1);
    for (idx, child) in children.iter().enumerate() {
        let is_last = idx == last_idx;
        let branch = if is_last { "`-- " } else { "|-- " };
        let lead = format!("{prefix}{branch}");
        let next_prefix = format!("{prefix}{}", if is_last { "    " } else { "|   " });
        if let Some(room) = cap
            .checked_sub(lead.len())
            .and_then(std::num::NonZeroUsize::new)
        {
            for (line_idx, part) in super::graph::wrap_lines(&child.label, room.get())
                .into_iter()
                .enumerate()
            {
                let p = if line_idx == 0 { &lead } else { &next_prefix };
                out.push(format!("{p}{part}"));
            }
        } else {
            super::push_wrapped(out, &format!("{lead}{}", child.label), cap);
        }
        render_children(&child.children, &next_prefix, cap, out);
    }
}

fn draw(roots: &[TreeNode], max_width: Option<usize>) -> Result<Frame> {
    let cap = max_width.unwrap_or(crate::MAX_WIDTH).min(crate::MAX_WIDTH);
    let mut lines = Vec::new();
    for root in roots {
        super::push_wrapped(&mut lines, &root.label, cap);
        render_children(&root.children, "", cap, &mut lines);
    }
    super::lines_to_frame(lines, max_width, "treeView diagram")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_nested_tree_view() {
        let src = "\
treeView-beta
  %% project layout
  accTitle: Files
  accDescr {
    Source tree
  }
  \"project\"
    \"src\"
      \"lib.rs\"
      \"main.rs\"
    \"Cargo.toml\"
";
        let frame = mermaid(src).unwrap();
        assert_eq!(
            frame.text(),
            "project       \n|-- src       \n|   |-- lib.rs\n|   `-- main.rs\n`-- Cargo.toml"
                .lines()
                .map(|l| format!("{:<15}", l.trim_end()))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    #[test]
    fn respects_max_width() {
        let src = "treeView\n  Root\n    VeryLongChildFileName.rs";
        let frame = mermaid_with_max_width(src, 12).unwrap();
        assert!(frame.width() <= 12);
    }

    #[test]
    fn preserves_multi_root_order_and_rejects_deep_or_invalid_inputs() {
        let multi = tree_view("treeView-beta\n  A\n  B\n  C").unwrap();
        let text = multi.text();
        assert!(text.find('A').unwrap() < text.find('B').unwrap());
        assert!(text.find('B').unwrap() < text.find('C').unwrap());

        assert!(tree_view("flowchart LR\n  A-->B").is_err());
        assert!(tree_view("treeView-beta\n").is_err());
        assert!(tree_view("treeView-beta\n  \"\"").is_err());
        assert!(tree_view("treeView-beta\n  accDescr {\n  \"A\"").is_err());
        let mut deep = String::from("treeView-beta\n");
        for i in 0..70 {
            deep.push_str(&format!("{}\"L{i}\"\n", "  ".repeat(i)));
        }
        assert!(tree_view(&deep).is_err());
        let mut tall = String::from("treeView-beta\n");
        for i in 0..=crate::MAX_HEIGHT {
            tall.push_str(&format!("  \"R{i}\"\n"));
        }
        assert!(tree_view(&tall).is_err());
    }
}
