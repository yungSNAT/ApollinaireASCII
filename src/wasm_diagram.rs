// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Thin `wasm-bindgen` entry points for the local Node/npm diagram CLI.

use wasm_bindgen::prelude::wasm_bindgen;

use crate::diagram;

/// Render a Mermaid diagram or Markdown document and return a JSON result envelope.
#[wasm_bindgen]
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
#[wasm_bindgen]
pub fn diagram_capabilities() -> String {
    diagram::capabilities_json(env!("CARGO_PKG_VERSION"))
}
