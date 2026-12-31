// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid swimlane diagrams (`swimlane-beta` / `swimlane`), which are flowcharts whose subgraphs
//! are the lanes; see [`swimlane`].

use super::flowchart;
use crate::{Frame, Result};

/// Draw a Mermaid swimlane diagram (`swimlane-beta` or `swimlane`) in printable ASCII, with a
/// frame round each lane. It reads what [`flowchart`](super::flowchart()) reads.
///
/// ```
/// use apollinaire_ascii::diagram::swimlane;
/// let chart = swimlane(concat!(
///     "swimlane-beta LR\n  subgraph Customer\n    Browse[Browse]\n  end\n",
///     "  subgraph Store\n    Ship[Ship]\n  end\n  Browse --> Ship",
/// ))?;
/// assert!(chart.text().contains("+- Customer"));
/// assert!(chart.text().contains("+- Store"));
/// # Ok::<(), String>(())
/// ```
pub fn swimlane(source: &str) -> Result<Frame> {
    super::with_literal_link_front_title(source, swimlane_fitted)
}

pub(super) fn swimlane_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    flowchart::fitted(source, max_width, "swimlane diagram")
}
