// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid info diagrams (`info`) drawn as a framed ASCII summary box; see [`info`].

use crate::{Frame, Result};

/// Draw a Mermaid `info` diagram in printable ASCII.
///
/// Accepts `info` with an optional `showInfo` statement, rendering a framed box with the crate
/// version and, when `showInfo` is present, the number of supported Mermaid diagram families.
///
/// ```
/// use apollinaire_ascii::diagram::info;
/// let box_frame = info("info\n  showInfo")?;
/// assert!(box_frame.text().contains("ApollinaireASCII"));
/// assert!(box_frame.text().contains("Mermaid families:"));
/// # Ok::<(), String>(())
/// ```
pub fn info(source: &str) -> Result<Frame> {
    super::with_front_title(source, info_fitted)
}

pub(super) fn info_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut show_info = false;
    super::parse_kind_lines(
        source,
        "info diagram",
        &["info"],
        false,
        |number, _indent, trimmed| {
            if trimmed.eq_ignore_ascii_case("showInfo") {
                show_info = true;
                return Ok(());
            }
            Err(format!(
                "Line {number}: unexpected info statement `{trimmed}`"
            ))
        },
    )?;
    let cap = super::check_min_width(max_width, 5, "info diagram")?;
    let mut rows = vec![format!("ApollinaireASCII v{}", env!("CARGO_PKG_VERSION"))];
    if show_info {
        rows.push(format!("Mermaid families: {}", super::FAMILIES.len()));
    }
    let inner = rows.iter().map(String::len).max().unwrap_or(1).min(cap - 4);
    let border = format!("+{}+", "-".repeat(inner + 2));
    let mut lines = vec![border.clone()];
    for row in rows {
        for part in super::graph::wrap_lines(&row, inner) {
            lines.push(format!("| {part:<inner$} |"));
        }
    }
    lines.push(border);
    super::lines_to_frame(lines, max_width, "info diagram")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_info_with_and_without_show_info() {
        let plain = mermaid("info\n").unwrap();
        let title = format!("ApollinaireASCII v{}", env!("CARGO_PKG_VERSION"));
        let border = format!("+{}+", "-".repeat(title.len() + 2));
        assert_eq!(plain.text(), format!("{border}\n| {title} |\n{border}"));

        let detailed = info("info\n  %% version check\n  showInfo\n").unwrap();
        let fam = format!("Mermaid families: {}", super::super::FAMILIES.len());
        let w = title.len().max(fam.len());
        let b = format!("+{}+", "-".repeat(w + 2));
        assert_eq!(
            detailed.text(),
            format!("{b}\n| {title:<w$} |\n| {fam:<w$} |\n{b}")
        );
    }

    #[test]
    fn respects_max_width_and_rejects_unknown_statements() {
        let fitted = mermaid_with_max_width("info\n  showInfo", 12).unwrap();
        assert_eq!(fitted.width(), 12);
        assert!(info("flowchart LR\n  A-->B").is_err());
        assert!(info("info\n  unknownDirective").is_err());
    }
}
