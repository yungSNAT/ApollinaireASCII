// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Shared JSON-serialised diagram dispatch used by both the native CLI and the WASM CLI.

use crate::diagram::{
    Budget, mermaid, mermaid_best_effort, mermaid_families, mermaid_with_max_width, render_markdown,
};

/// Return the single-line JSON document describing the supported Mermaid diagram families.
#[must_use]
pub fn capabilities_json(version: &str) -> String {
    let families: Vec<_> = mermaid_families()
        .map(|(name, keywords)| serde_json::json!({ "name": name, "keywords": keywords }))
        .collect();
    serde_json::json!({
        "version": version,
        "families": families,
    })
    .to_string()
}

/// Render a Mermaid diagram or Markdown document using the exact library functions shared
/// with the browser WASM build and native CLI, returning a compact JSON envelope.
#[must_use]
pub fn render_diagram_json(
    source: &str,
    max_width: Option<usize>,
    strict_budget: bool,
    best_effort: bool,
    markdown: bool,
) -> String {
    match render_diagram(source, max_width, strict_budget, best_effort, markdown) {
        Ok((output, warnings)) => {
            let warn_json: Vec<_> = warnings
                .into_iter()
                .map(|(line, message)| serde_json::json!({ "line": line, "message": message }))
                .collect();
            serde_json::json!({
                "ok": true,
                "output": output,
                "warnings": warn_json,
            })
            .to_string()
        }
        Err(error) => serde_json::json!({
            "ok": false,
            "error": error,
        })
        .to_string(),
    }
}

fn render_diagram(
    source: &str,
    max_width: Option<usize>,
    strict_budget: bool,
    best_effort: bool,
    markdown: bool,
) -> crate::Result<(String, Vec<(usize, String)>)> {
    let budget = if strict_budget {
        Budget::STRICT
    } else {
        Budget::DEFAULT
    };
    // Some Windows programs write a byte order mark first. Markdown keeps its own.
    let source = match source.strip_prefix('\u{feff}') {
        Some(rest) if !markdown => rest,
        _ => source,
    };
    budget.check(source)?;
    if markdown {
        let content = render_markdown(source, max_width)?;
        return Ok((content, Vec::new()));
    }
    if best_effort {
        let rendered = mermaid_best_effort(source, max_width)?;
        let warnings = rendered
            .warnings
            .into_iter()
            .map(|w| (w.line, w.message))
            .collect();
        return Ok((format!("{}\n", rendered.frame.text()), warnings));
    }
    let frame = match max_width {
        Some(width) => mermaid_with_max_width(source, width)?,
        None => mermaid(source)?,
    };
    Ok((format!("{}\n", frame.text()), Vec::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_json_lists_all_families_and_version() {
        let parsed: serde_json::Value =
            serde_json::from_str(&capabilities_json("0.10.0")).expect("valid capabilities JSON");
        assert_eq!(parsed["version"], "0.10.0");
        assert_eq!(
            parsed["families"].as_array().expect("families array").len(),
            mermaid_families().count()
        );
    }

    #[test]
    fn render_diagram_json_matches_browser_mermaid_output_and_errors() {
        let src = "graph LR\n  A[Start] --> B[End]";
        let browser = mermaid(src).expect("browser mermaid renders");
        let parsed: serde_json::Value =
            serde_json::from_str(&render_diagram_json(src, None, false, false, false))
                .expect("valid JSON");
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["output"], format!("{}\n", browser.text()));
        assert_eq!(parsed["warnings"], serde_json::json!([]));
        assert_eq!(
            render_diagram_json(&format!("\u{feff}{src}"), None, false, false, false),
            render_diagram_json(src, None, false, false, false)
        );
        // The mark is not part of what the budget counts.
        let room = Budget::STRICT.max_bytes - src.len();
        let full = format!("{src}{}", "\n".repeat(room));
        let drawn = render_diagram_json(&full, None, true, false, false);
        assert!(drawn.contains("\"ok\":true"), "{drawn}");
        let marked = render_diagram_json(&format!("\u{feff}{full}"), None, true, false, false);
        assert_eq!(marked, drawn);
        let text = "\u{feff}Text\n";
        assert_eq!(
            render_diagram_json(text, None, false, false, true),
            serde_json::json!({ "ok": true, "output": text, "warnings": [] }).to_string()
        );

        let bad = "notADiagram\n  A --> B";
        let browser_err = mermaid(bad).expect_err("browser mermaid rejects unknown kind");
        let err_json: serde_json::Value =
            serde_json::from_str(&render_diagram_json(bad, None, false, false, false))
                .expect("valid error JSON");
        assert_eq!(err_json["ok"], false);
        assert_eq!(err_json["error"], browser_err);
    }

    #[test]
    fn render_diagram_json_covers_max_width_markdown_best_effort_and_strict_budget() {
        let fitted: serde_json::Value = serde_json::from_str(&render_diagram_json(
            "graph LR\n  A[Alpha] --> B[Beta]",
            Some(20),
            false,
            false,
            false,
        ))
        .expect("fitted JSON");
        assert_eq!(fitted["ok"], true);

        let bad_width: serde_json::Value = serde_json::from_str(&render_diagram_json(
            "graph LR\n  A --> B",
            Some(0),
            false,
            false,
            false,
        ))
        .expect("bad width JSON");
        assert_eq!(bad_width["ok"], false);

        let md: serde_json::Value = serde_json::from_str(&render_diagram_json(
            "# Title\n\n```mermaid\ngraph LR\n  A --> B\n```\n",
            None,
            false,
            false,
            true,
        ))
        .expect("markdown JSON");
        assert_eq!(md["ok"], true);
        assert!(md["output"].as_str().expect("output").contains("```text"));

        let md_err: serde_json::Value = serde_json::from_str(&render_diagram_json(
            "```mermaid\nnotADiagram\n```\n",
            Some(0),
            false,
            false,
            true,
        ))
        .expect("markdown err JSON");
        assert_eq!(md_err["ok"], false);

        let partial = "graph LR\n  A[Start] --> B[Next]\n  B --> C[unterminated";
        let be: serde_json::Value =
            serde_json::from_str(&render_diagram_json(partial, None, false, true, false))
                .expect("best effort JSON");
        assert_eq!(be["ok"], true);
        assert_eq!(be["warnings"].as_array().expect("warnings").len(), 1);
        assert_eq!(be["warnings"][0]["line"], 3);

        let be_err: serde_json::Value = serde_json::from_str(&render_diagram_json(
            "notADiagram\n",
            None,
            false,
            true,
            false,
        ))
        .expect("best effort err JSON");
        assert_eq!(be_err["ok"], false);

        let strict_ok: serde_json::Value = serde_json::from_str(&render_diagram_json(
            "graph LR\n  A --> B",
            None,
            true,
            false,
            false,
        ))
        .expect("strict ok JSON");
        assert_eq!(strict_ok["ok"], true);

        let over_strict = format!("graph LR\n{}", "  A --> B\n".repeat(1100));
        let strict_err: serde_json::Value =
            serde_json::from_str(&render_diagram_json(&over_strict, None, true, false, false))
                .expect("strict err JSON");
        assert_eq!(strict_err["ok"], false);
    }
}
