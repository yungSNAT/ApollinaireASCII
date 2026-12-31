// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use super::*;
use crate::diagram::graph::MAX_LINKS;
use crate::diagram::{mermaid, mermaid_with_max_width};

#[test]
fn renders_agentflow_containers_global_connectors_and_edges() {
    let src = "\
agentflow TB
  classDef hi fill:#fff;
  gather --> github
  connector\tgithub[\"GitHub API\"]
  github@{ protocol: \"http\", endpoint: \"https://api.github.com\" }
  global
corpus[\"Shared corpus\"]@{ shape : refdoc }
  end
  flow\treviewer[\"Review Agent\"]
gather[/\"Gather changes\"/]
analyse[\"Analyse diff\"]@{ shape: task, label: \"Plan, act\" }
ok[\"Clean?\"]@{ shape: decision }
gather --> analyse --> ok
analyse -.- corpus
  end
  flow archive[\"Archive\"]
store[\"Store\"]
  end
  archive@{ view: \"collapsed\" }
  ok -- yes --> archive
  ok --x archive
  ok -->|retry| ok
";
    let text = mermaid(src).unwrap().text();
    for needle in [
        "<<connector>>",
        "GitHub API",
        "<<refdoc>>",
        "Shared corpus",
        "<<task>>",
        "Plan, act",
        "<<decision>>",
        "[Review Agent]",
        "<<flow>>",
        "[collapsed]",
        "yes",
        "retry",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }
}

#[test]
fn renders_agentflow_multiline_nested_meta_fan_out_and_bare_flow() {
    let src = "\
agentflow TB
  flow bare_flow@{
model: \"v2\"
  }
lint[\"run_linter\"]
lint@{ nested: { a: 1 },
  sub: { b: 2 },
  returns: \"Report\",
  shape: tool
}
a[\"A\"]
b[\"B\"]
lint --> a & b
  end
";
    let text = mermaid(src).unwrap().text();
    assert!(text.contains("[bare_flow]"));
    assert!(text.contains("<<tool>>"));
    assert!(text.contains("run_linter"));
    assert!(text.contains('A'));
    assert!(text.contains('B'));
}

#[test]
fn supports_agentflow_beta_empty_meta_direction_and_max_width() {
    let src = "\
agentflow-beta LR
  direction TD
  flow f[\"Flow\"]@{ model: \"v1\" }
a[\"A\"]@{}
b[\"B\"]@{ label: \"B2\" }
a --> b
  end
";
    let td = mermaid(src).unwrap();
    let lr = mermaid(&src.replace("direction TD", "direction LR")).unwrap();
    assert!(lr.width() > td.width());
    let text = td.text();
    assert!(text.contains("B2"));
    assert!(text.contains("[Flow]"));
    assert!(!text.contains("[collapsed]"));
    assert!(!text.contains("<<flow>>"));
    let narrow = mermaid_with_max_width(src, 28).unwrap();
    assert!(narrow.width() <= 28);
}

#[test]
fn keeps_failure_links_and_flow_membership_on_forward_references() {
    let text =
        agentflow("agentflow\nA --> B\nflow f[Review]\nA[Inspect]\nend\nB --x A\nA --x|invalid| C")
            .unwrap()
            .text();
    assert!(text.contains("[Review]") && text.contains("Inspect"));
    assert_eq!(text.matches("failure").count(), 2);
    assert!(text.contains("failure (invalid)"));
    let invalid = "agentflow\nA@{\nshape: task\n} --> B";
    assert!(agentflow(invalid).unwrap_err().contains("after metadata"));
}

#[test]
fn declarations_choose_the_flow_even_after_a_cross_flow_link() {
    let link = "flow f[First]\nA --> B\nend";
    for declaration in [
        "B[Run]",
        "B",
        "B[Run] --> C",
        "B@{ label: \"Run\", shape: task } --> C",
        "B@{ shape: task } --> C",
        "C --> B@{\nlabel: \"Run\"\n}",
    ] {
        let owner = format!("flow g[Second]\n{declaration}\nend");
        for (a, b) in [(link, owner.as_str()), (owner.as_str(), link)] {
            let text = agentflow(&format!("agentflow\n{a}\n{b}")).unwrap().text();
            assert_eq!(text.matches("[First]").count(), 1, "{text}");
            assert!(text.contains("[Second]"), "{text}");
        }
    }
    let input = "agentflow\nflow f\nA\nend@{\nshape: tool\n}";
    assert!(agentflow(input).unwrap_err().contains("metadata needs"));
}

#[test]
fn flow_names_follow_metadata_even_when_the_label_changes_after_declaration() {
    for input in [
        "flow f@{ label: \"Review\" }\nA\nend",
        "flow f@{\nlabel: \"Review\"\n}\nA\nend",
        "flow f[Old]\nA\nend\nf@{ label: \"Review\" }",
    ] {
        let text = agentflow(&format!("agentflow\n{input}")).unwrap().text();
        assert!(text.contains("<<flow>>") && text.contains("[Review]"));
        assert_eq!(text.matches("Review").count(), 2);
    }
}

#[test]
fn keeps_globals_outside_flows_and_resolves_forward_flow_labels() {
    let global = "global\nG[Shared]\nend";
    let local = "flow f[Review]\nA -.- G\nG\nend";
    for (first, second) in [(global, local), (local, global)] {
        let text = agentflow(&format!("agentflow\n{first}\n{second}"))
            .unwrap()
            .text();
        assert_eq!(text.matches("[Review]").count(), 1);
        assert!(text.contains("Shared"));
    }
    let flow = "flow f[Review]\nB\nend";
    let link = "A --> f";
    for (first, second) in [(link, flow), (flow, link)] {
        let input = format!("agentflow\n{first}\n{second}\nf@{{ view: collapsed }}");
        let text = agentflow(&input).unwrap().text();
        assert!(text.contains("<<flow>>") && text.contains("[collapsed]"));
        assert_eq!(text.matches("Review").count(), 1);
    }
}

#[test]
fn distinguishes_quoted_markers_from_metadata_and_checks_braces() {
    let flow = agentflow("agentflow\nflow review[Review<br>Orders]\nA\nend").unwrap();
    assert!(flow.text().contains("[Review Orders]"));
    let name = "x".repeat(crate::MAX_WIDTH + 1);
    assert!(
        agentflow(&format!("agentflow\nflow x[{name}]\nB\nend"))
            .unwrap_err()
            .contains("boundary label")
    );
    let text = agentflow("agentflow\nA[\"x@{text\"] --> B").unwrap().text();
    assert!(text.contains("x@{text"));
    let (expr, body) = split_inline_meta(1, r#"A["x@{text"]@{ label: "new" }"#).unwrap();
    assert_eq!(expr, r#"A["x@{text"]"#);
    assert_eq!(body, Some(r#" label: "new" "#));
    let chain = r#"agentflow
A@{ shape: task, extra: { x: "}" } } --> B@{ label: "Run" }"#;
    let text = agentflow(chain).unwrap().text();
    assert!(text.contains("<<task>>") && text.contains("Run"));
    for bad in [
        "A@{ label: 1 }}",
        "A@{\n label: 1 }}",
        "A@{ label: 1 } { label: 2 }",
        "A@{ label: 1 } --> B@{ label: 2",
    ] {
        assert!(agentflow(&format!("agentflow\n{bad}")).is_err());
    }
}

#[test]
fn rejects_invalid_agentflow_inputs_and_limits() {
    assert_eq!(meta_value("label: , shape: box", "label"), None);
    for bad in [
        "flowchart LR\n  A-->B",
        "agentflow\n",
        "agentflow\n  end",
        "agentflow\n  flow Open[\"Open\"]\n    a[\"A\"]",
        "agentflow\n  a[\"A\"]@{\n    shape: tool",
        "agentflow\n  bad node id",
        "agentflow\n  a[\"A\"]@{ label: \"#x3B;\" }",
    ] {
        assert!(agentflow(bad).is_err(), "{bad:?}");
    }
    let mut many = String::from("agentflow\n");
    for i in 0..=MAX_NODES {
        many.push_str(&format!("  N{i}[\"N{i}\"]\n"));
    }
    assert!(agentflow(&many).unwrap_err().contains("nodes"));

    let mut links = String::from("agentflow\n  A\n  B\n");
    for _ in 0..=MAX_LINKS {
        links.push_str("  A --> B\n");
    }
    assert!(agentflow(&links).unwrap_err().contains("links"));
}

#[test]
fn agentflow_markdown_strings_lose_their_marks_and_keep_unquoted_backticks() {
    let src = concat!(
        "agentflow TB\n",
        "  flow f[\"`**Flow** *name*`\"]\n",
        "    a[\"`**bold** and *italic*`\"]\n",
        "    b[\"`- one\\n  - two\\n- three`\"]\n",
        "    c[\"`\\*lit\\* \\#35; <b>hi</b> \\<b>y`\"]\n",
        "    d@{ label: \"`**meta** *lbl*`\" }\n",
        "    e@{ label: '`*single*`' }\n",
        "    u[`*notmd*`]\n",
        "    a -->|\"`**pipe**`\"| b -- \"`_inline_`\" --> c\n",
        "  end\n",
    );
    let text = agentflow(src).unwrap().text();
    for expected in [
        "[Flow name]",
        "| bold and italic |",
        "|    * one    |",
        "|    - two    |",
        "|   * three   |",
        "*lit* &#35; hi <b>y",
        "|  meta lbl   |",
        "|   single    |",
        "|  `*notmd*`  |",
        "pipe",
        "inline",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
    }
    assert!(!text.contains("**bold**"), "{text}");
    assert!(!text.contains("`**"), "{text}");
    for bad in [
        "agentflow\n  a[\"` `\"]",
        "agentflow\n  a[\"`x `y` z`\"]",
        "agentflow\n  a[\"`[txt](url)`\"]",
    ] {
        assert!(agentflow(bad).is_err(), "{bad:?}");
    }
}
