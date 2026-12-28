// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Sankey flow diagrams (`sankey-beta` / `sankey`) drawn as staged ASCII flow rows;
//! see [`sankey`].

use std::collections::{BTreeMap, VecDeque};

use super::decode_span;
use crate::{Frame, Result};

const DEFAULT_WIDTH: usize = 80;
const MAX_BAR_WIDTH: usize = 16;

/// Draw a Mermaid Sankey diagram (`sankey-beta` or `sankey`) in printable ASCII.
///
/// Body lines follow Mermaid's 3-column CSV format (`source,target,value`), with optional quoted
/// fields and `""` escaped quotes. Nodes are ordered into topological flow stages and each link
/// is rendered with its flow value and a proportional ASCII bar.
///
/// ```
/// use apollinaire_ascii::diagram::sankey;
/// let chart = sankey("sankey-beta\nSolar,Grid,60\nWind,Grid,40\nGrid,Homes,100")?;
/// assert!(chart.text().contains("Solar"));
/// assert!(chart.text().contains("Grid"));
/// assert!(chart.text().contains("Homes"));
/// # Ok::<(), String>(())
/// ```
pub fn sankey(source: &str) -> Result<Frame> {
    super::with_front_title(source, sankey_fitted)
}

pub(super) fn sankey_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    super::characters::named_by_text();
    let mut links = Vec::new();
    super::parse_kind_lines(
        source,
        "sankey diagram",
        &["sankey-beta", "sankey"],
        true,
        |number, _indent, trimmed| {
            let [(raw_src, src_span), (raw_dst, dst_span), (raw_val, _)] =
                parse_csv_row(number, trimmed)?;
            let src = decode_span(number, raw_src.trim(), src_span)?;
            let dst = decode_span(number, raw_dst.trim(), dst_span)?;
            if src.is_empty() || dst.is_empty() {
                return Err(format!("Line {number}: sankey node name cannot be empty"));
            }
            if src == dst {
                return Err(format!("Line {number}: sankey self-loop on `{src}`"));
            }
            let value = parse_value(number, raw_val.trim())?;
            links.push(Link { src, dst, value });
            Ok(())
        },
    )?;
    if links.is_empty() {
        return Err("A sankey diagram needs at least one flow link".into());
    }
    draw(&links, max_width)
}

struct Link {
    src: String,
    dst: String,
    value: f64,
}

fn parse_csv_row(number: usize, line: &str) -> Result<[(String, &str); 3]> {
    let mut fields = Vec::new();
    let mut chars = line.char_indices().peekable();
    loop {
        if let Some(&(open, '"')) = chars.peek() {
            chars.next();
            let mut end = open;
            let mut field = String::new();
            let mut closed = false;
            while let Some((at, ch)) = chars.next() {
                if ch == '"' {
                    if chars.peek().is_some_and(|&(_, next)| next == '"') {
                        chars.next();
                        field.push('"');
                    } else {
                        end = at;
                        closed = true;
                        break;
                    }
                } else {
                    field.push(ch);
                }
            }
            if !closed {
                return Err(format!("Line {number}: unclosed quote in sankey row"));
            }
            fields.push((field, &line[open..end]));
            match chars.next() {
                None => break,
                Some((_, ',')) => continue,
                Some(_) => {
                    return Err(format!(
                        "Line {number}: expected `,` after quoted sankey field"
                    ));
                }
            }
        } else {
            let start = chars.peek().map_or(line.len(), |&(at, _)| at);
            let mut end = line.len();
            let mut field = String::new();
            let mut more = false;
            for (at, ch) in chars.by_ref() {
                if ch == ',' {
                    end = at;
                    more = true;
                    break;
                }
                if ch == '"' {
                    return Err(format!(
                        "Line {number}: unexpected `\"` in unquoted sankey field"
                    ));
                }
                field.push(ch);
            }
            fields.push((field, line[start..end].trim()));
            if !more {
                break;
            }
        }
    }
    fields
        .try_into()
        .map_err(|_| format!("Line {number}: expected `source,target,value`"))
}

fn parse_value(number: usize, raw: &str) -> Result<f64> {
    let v: f64 = raw
        .parse()
        .map_err(|_| format!("Line {number}: invalid sankey value `{raw}`"))?;
    if !v.is_finite() || v <= 0.0 {
        return Err(format!(
            "Line {number}: sankey value must be a finite positive number"
        ));
    }
    Ok(v)
}

fn format_num(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").unwrap_or(&s).to_owned()
}

fn compute_stages<'a>(links: &'a [Link]) -> Result<(Vec<String>, Vec<usize>, Vec<f64>)> {
    let mut names = Vec::new();
    let mut index: BTreeMap<&'a str, usize> = BTreeMap::new();
    let mut register = |name: &'a str| -> usize {
        if let Some(&id) = index.get(name) {
            id
        } else {
            let id = names.len();
            names.push(name.to_owned());
            index.insert(name, id);
            id
        }
    };
    let mut edges = Vec::new();
    for link in links {
        let u = register(&link.src);
        let v = register(&link.dst);
        edges.push((u, v, link.value));
    }
    let n = names.len();
    let mut in_deg = vec![0usize; n];
    let mut adj = vec![Vec::new(); n];
    let mut in_sum = vec![0.0f64; n];
    let mut out_sum = vec![0.0f64; n];
    for &(u, v, val) in &edges {
        in_deg[v] += 1;
        adj[u].push(v);
        out_sum[u] += val;
        in_sum[v] += val;
    }
    let totals: Vec<f64> = in_sum
        .into_iter()
        .zip(out_sum)
        .map(|(a, b)| a.max(b))
        .collect();
    if totals.iter().any(|t| !t.is_finite()) {
        return Err("The sankey values overflow finite precision".into());
    }
    let mut stages = vec![0usize; n];
    let mut queue: VecDeque<usize> = (0..n).filter(|&i| in_deg[i] == 0).collect();
    let mut visited = 0usize;
    while let Some(u) = queue.pop_front() {
        visited += 1;
        for &v in &adj[u] {
            stages[v] = stages[v].max(stages[u] + 1);
            in_deg[v] -= 1;
            if in_deg[v] == 0 {
                queue.push_back(v);
            }
        }
    }
    if visited != n {
        return Err("The sankey diagram contains a cycle".into());
    }
    Ok((names, stages, totals))
}

struct StageData {
    names: Vec<String>,
    stages: Vec<usize>,
    totals: Vec<f64>,
}

struct SankeyLayout<'a> {
    node_id: BTreeMap<&'a str, usize>,
    by_stage: Vec<Vec<&'a Link>>,
    src_labels: Vec<String>,
    fmt: LinkFmt,
}

fn prepare_sankey_layout<'a>(
    links: &'a [Link],
    data: &'a StageData,
    width: usize,
) -> SankeyLayout<'a> {
    let node_id: BTreeMap<&str, usize> = data
        .names
        .iter()
        .enumerate()
        .map(|(i, name)| (name.as_str(), i))
        .collect();
    let max_val = links.iter().map(|l| l.value).fold(0.0f64, f64::max);
    let max_stage = data.stages.iter().copied().max().unwrap_or(0);
    let mut by_stage: Vec<Vec<&Link>> = vec![Vec::new(); max_stage];
    for link in links {
        by_stage[data.stages[node_id[link.src.as_str()]]].push(link);
    }
    let src_labels: Vec<String> = data
        .names
        .iter()
        .zip(&data.totals)
        .map(|(name, &total)| format!("{name} ({})", format_num(total)))
        .collect();
    let src_col = links
        .iter()
        .map(|l| src_labels[node_id[l.src.as_str()]].len())
        .max()
        .unwrap_or(1)
        .min(width / 3);
    let val_col = links
        .iter()
        .map(|l| format_num(l.value).len())
        .max()
        .unwrap_or(1);
    let bar_w = width
        .saturating_sub(src_col + val_col + 22)
        .min(MAX_BAR_WIDTH);
    let fmt = LinkFmt {
        max_val,
        src_col,
        val_col,
        bar_w,
        width,
    };
    SankeyLayout {
        node_id,
        by_stage,
        src_labels,
        fmt,
    }
}

fn draw(links: &[Link], max_width: Option<usize>) -> Result<Frame> {
    let cap = super::check_min_width(max_width, 12, "sankey diagram")?;
    let (names, stages, totals) = compute_stages(links)?;
    let data = StageData {
        names,
        stages,
        totals,
    };
    let width = max_width.map_or(DEFAULT_WIDTH, |_| cap);
    let layout = prepare_sankey_layout(links, &data, width);
    let mut lines = Vec::new();
    for (stage, stage_links) in layout.by_stage.into_iter().enumerate() {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        super::push_wrapped(
            &mut lines,
            &format!("[Stage {} -> {}]", stage + 1, stage + 2),
            width,
        );
        for link in stage_links {
            let label = &layout.src_labels[layout.node_id[link.src.as_str()]];
            push_sankey_link(&mut lines, label, link, layout.fmt);
        }
    }
    super::lines_to_frame(lines, max_width, "sankey diagram")
}

#[derive(Clone, Copy)]
struct LinkFmt {
    max_val: f64,
    src_col: usize,
    val_col: usize,
    bar_w: usize,
    width: usize,
}

fn push_sankey_link(lines: &mut Vec<String>, label: &str, link: &Link, fmt: LinkFmt) {
    let src_parts = super::graph::wrap_lines(label, fmt.src_col);
    for part in &src_parts[..src_parts.len() - 1] {
        lines.push(part.clone());
    }
    let last_src = &src_parts[src_parts.len() - 1];
    let val_str = format_num(link.value);
    let flow = if fmt.bar_w >= 4 {
        let filled = ((link.value / fmt.max_val) * fmt.bar_w as f64)
            .round()
            .clamp(1.0, fmt.bar_w as f64) as usize;
        format!(
            "==[{}{} {val_str:>w$}]==>",
            "#".repeat(filled),
            ".".repeat(fmt.bar_w - filled),
            w = fmt.val_col,
        )
    } else {
        format!("--({val_str})-->")
    };
    let full = format!("{last_src:<w$} {flow} {}", link.dst, w = fmt.src_col);
    if full.chars().count() <= fmt.width {
        lines.push(full);
    } else {
        let prefix = format!("{last_src:<w$} {flow}", w = fmt.src_col);
        super::push_wrapped(lines, &prefix, fmt.width);
        let room = fmt.width - 2;
        for part in super::graph::wrap_lines(&link.dst, room) {
            lines.push(format!("  {part}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_sankey_with_stages_quotes_comments_and_front_matter() {
        let src = "\
---
config:
  sankey:
    showValues: false
---
sankey

%% energy split
Solar,\"Grid, \"\"North\"\"\",\"60\"
Wind,\"Grid, \"\"North\"\"\",40.5
\"Grid, \"\"North\"\"\",Homes,80
\"Grid, \"\"North\"\"\",Losses,20.5
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        let rows: Vec<&str> = text.lines().map(str::trim_end).collect();
        assert_eq!(rows[0], "[Stage 1 -> 2]", "{text}");
        assert_eq!(rows[3], "", "{text}");
        assert_eq!(rows[4], "[Stage 2 -> 3]", "{text}");
        for expected in [
            "Solar (60)",
            "Wind (40.5)",
            "Grid, \"North\" (100.5)",
            "==[################   80]==> Homes",
            "==[############....   60]==> Grid, \"North\"",
            "==[########........ 40.5]==> Grid, \"North\"",
            "==[####............ 20.5]==> Losses",
        ] {
            assert!(text.contains(expected), "{text}");
        }

        // Verify in-degree > out-degree total, float-sum rounding and tab expansion.
        let imbalanced =
            sankey("sankey\nSrc\tA,Mid,0.7\nSrcB,Mid,0.1\nSrcC,Mid,0.2\nMid,Sink,0.3").unwrap();
        let text = imbalanced.text();
        assert!(text.contains("Src  A (0.7)"), "{text}");
        assert!(text.contains("Mid (1)"), "{text}");
    }

    #[test]
    fn fits_within_narrow_max_width_and_supports_beta_keyword() {
        let src = "sankey-beta\nAlpha,Beta,10\nBeta,Gamma,10";
        let wide_text = sankey(src).unwrap().text();
        for expected in [
            "==[################ 10]==> Beta",
            "==[################ 10]==> Gamma",
        ] {
            assert!(wide_text.contains(expected), "{wide_text}");
        }
        let exact_text = mermaid_with_max_width("sankey-beta\nAlpha,Beta,10", 38)
            .unwrap()
            .text();
        assert!(exact_text.contains("==[#### 10]==> Beta"), "{exact_text}");
        let wrapped = mermaid_with_max_width("sankey\nVeryLongSourceName,Dst,10", 36).unwrap();
        let wrapped_text = wrapped.text();
        assert!(wrapped.width() <= 36);
        assert!(wrapped_text.contains("VeryLongSour"), "{wrapped_text}");
        assert!(wrapped_text.contains("ceName (10)"), "{wrapped_text}");
        assert!(wrapped_text.contains("--(10)--> Dst"), "{wrapped_text}");
        let narrow = mermaid_with_max_width(src, 24).unwrap();
        let narrow_text = narrow.text();
        assert!(narrow.width() <= 24);
        assert!(narrow_text.contains("--(10)-->"), "{narrow_text}");

        let long_dst =
            mermaid_with_max_width("sankey\nSource,DestinationLabelLongEnough,10", 20).unwrap();
        let ld_text = long_dst.text();
        assert!(long_dst.width() <= 20);
        assert!(ld_text.contains("  DestinationLabelLo"), "{ld_text}");
        assert!(ld_text.contains("  ngEnough"), "{ld_text}");
    }

    #[test]
    fn rejects_invalid_cyclic_or_overflowing_sankey_inputs() {
        for bad in [
            "flowchart LR\n  A-->B",
            "sankey-beta\n",
            "sankey\nA,B",
            "sankey\nA,B,1,extra",
            "sankey\n\"Unclosed,B,1",
            "sankey\n\"A\"x,B,1",
            "sankey\nSolar, \"Grid\", 60",
            "sankey\nA\"B,C,1",
            "sankey\n,B,1",
            "sankey\nA,,1",
            "sankey\nA,A,5",
            "sankey\nA,B,0",
            "sankey\nA,B,-2",
            "sankey\nA,B,NaN",
            "sankey\nA,B,nope",
            "sankey\nA,B,1\nB,A,1",
            "sankey\nA,B,1e308\nC,B,1e308",
        ] {
            assert!(sankey(bad).is_err(), "expected error for {bad:?}");
        }
    }
}
