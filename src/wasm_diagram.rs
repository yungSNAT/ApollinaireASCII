// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Thin `wasm-bindgen` entry points for the local Node/npm diagram CLI.

#[cfg(all(target_arch = "wasm32", feature = "wasm-cli"))]
use wasm_bindgen::prelude::wasm_bindgen;

use crate::diagram;

/// Render a Mermaid diagram or Markdown document and return a JSON result envelope.
#[cfg_attr(all(target_arch = "wasm32", feature = "wasm-cli"), wasm_bindgen)]
pub fn render_diagram(
    source: &str,
    max_width: Option<usize>,
    strict_budget: bool,
    best_effort: bool,
    markdown: bool,
) -> String {
    diagram::render_diagram_json(source, max_width, strict_budget, best_effort, markdown)
}

/// Return the JSON document listing supported Mermaid diagram families and version.
#[cfg_attr(all(target_arch = "wasm32", feature = "wasm-cli"), wasm_bindgen)]
pub fn diagram_capabilities() -> String {
    diagram::capabilities_json(env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_entry_points_delegate_to_diagram_cli_api() {
        let rendered = render_diagram("graph LR\n  A --> B\n", Some(40), false, false, false);
        assert_eq!(
            rendered,
            diagram::render_diagram_json("graph LR\n  A --> B\n", Some(40), false, false, false)
        );
        assert_eq!(
            diagram_capabilities(),
            diagram::capabilities_json(env!("CARGO_PKG_VERSION"))
        );
    }
}
