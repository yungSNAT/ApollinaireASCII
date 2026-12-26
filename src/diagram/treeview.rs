// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid tree view diagrams (`treeView-beta` / `treeView`) drawn with ASCII branch connectors;
//! see [`tree_view`].

use super::decode;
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

pub(super) fn tree_view_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut tree = super::IndentTree::<TreeNode>::default();
    super::parse_kind_lines(
        source,
        "treeView diagram",
        &["treeView-beta", "treeView"],
        true,
        |number, indent, trimmed| {
            let unquoted = trimmed
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(trimmed);
            let label = decode(number, unquoted.trim())?;
            if label.is_empty() {
                return Err(format!("Line {number}: empty treeView label"));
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
    draw(&tree.roots, max_width)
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
