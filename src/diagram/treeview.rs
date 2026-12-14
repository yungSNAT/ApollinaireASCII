// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid tree view diagrams (`treeView-beta` / `treeView`) drawn with ASCII branch connectors;
//! see [`tree_view`].

use super::decode;
use crate::{Frame, MAX_INPUT_BYTES, Result};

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
    tree_view_fitted(source, None)
}

pub(super) fn tree_view_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The treeView diagram exceeds the 16 MiB input limit".into());
    }
    let mut reader = Reader::default();
    super::mermaid_lines(source, |number, line| reader.line(number, line))?;
    if !reader.started {
        return Err("A treeView diagram starts with treeView-beta or treeView".into());
    }
    if reader.in_block {
        return Err(format!(
            "The accDescr block opened on line {} is not closed",
            reader.block_line
        ));
    }
    reader.finish_above(0);
    if reader.roots.is_empty() {
        return Err("A treeView diagram needs at least one item".into());
    }
    draw(&reader.roots, max_width)
}

struct TreeNode {
    label: String,
    children: Vec<TreeNode>,
}

#[derive(Default)]
struct Reader {
    started: bool,
    in_block: bool,
    block_line: usize,
    stack: Vec<(usize, TreeNode)>,
    roots: Vec<TreeNode>,
}

impl Reader {
    fn finish_above(&mut self, indent: usize) {
        while let Some(&(top_indent, _)) = self.stack.last() {
            if top_indent < indent {
                break;
            }
            let (_, node) = self.stack.pop().expect("checked non-empty");
            if let Some((_, parent)) = self.stack.last_mut() {
                parent.children.push(node);
            } else {
                self.roots.push(node);
            }
        }
    }

    fn line(&mut self, number: usize, raw: &str) -> Result<()> {
        let expanded = raw.replace('\t', "  ");
        let trimmed = expanded.trim();
        if super::handle_block_or_acc(trimmed, number, &mut self.in_block, &mut self.block_line) {
            return Ok(());
        }
        if !self.started {
            let head = trimmed.split("%%").next().unwrap_or("").trim();
            if matches!(head, "treeView-beta" | "treeView") {
                self.started = true;
                return Ok(());
            }
            return Err(format!("Line {number}: expected treeView-beta or treeView"));
        }
        let indent = expanded.len() - expanded.trim_start().len();
        let unquoted = trimmed
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(trimmed);
        let label = decode(number, unquoted.trim())?;
        if label.is_empty() {
            return Err(format!("Line {number}: empty treeView label"));
        }
        self.finish_above(indent);
        if self.stack.len() >= MAX_NESTING {
            return Err(format!(
                "Line {number}: treeView nesting exceeds {MAX_NESTING} levels"
            ));
        }
        self.stack.push((
            indent,
            TreeNode {
                label,
                children: Vec::new(),
            },
        ));
        Ok(())
    }
}

fn render_children(children: &[TreeNode], prefix: &str, out: &mut Vec<String>) {
    let last_idx = children.len().saturating_sub(1);
    for (idx, child) in children.iter().enumerate() {
        let is_last = idx == last_idx;
        let branch = if is_last { "`-- " } else { "|-- " };
        out.push(format!("{prefix}{branch}{}", child.label));
        let next_prefix = format!("{prefix}{}", if is_last { "    " } else { "|   " });
        render_children(&child.children, &next_prefix, out);
    }
}

fn draw(roots: &[TreeNode], max_width: Option<usize>) -> Result<Frame> {
    let mut lines = Vec::new();
    for root in roots {
        lines.push(root.label.clone());
        render_children(&root.children, "", &mut lines);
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
    }
}
